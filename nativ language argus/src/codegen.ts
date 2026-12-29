// ARGUS seed compiler — direct x86-64 machine code generation.
//
// No assembler and no linker are involved: the instructions are emitted as
// bytes here, and the ELF container is written by hand in elf.ts.
//
// Strategy: every named value lives in an 8-byte stack slot below rbp, per
// function. Each statement loads its operands into rax/rcx, computes, stores
// the result. Checked arithmetic branches to a shared overflow stub.
//
// Regions are real functions with their own frame and an internal ARGUS ABI:
//   * arguments are pushed right-aligned on the stack, parameter i at
//     [rbp + 16 + 8*i];
//   * the single result port is returned in rax;
//   * r15 is reserved for the entry anchor and is never touched by a region;
//   * rsp is kept 16-byte aligned at every call site.
// reenter is a jump back to the region's prologue, not a call: the frame is
// reused, so loops cannot grow the stack. Region calls are acyclic (checked
// statically), so call depth is bounded by the program's structure.
//
// Two output profiles:
//   "linux" — !exit issues the Linux exit syscall (60); the result becomes the
//             process exit status. Overflow exits with 70.
//   "raw"   — freestanding: no syscall anywhere, no libc. The image is flat
//             code starting at offset 0; the program returns its result in rax
//             and `ret`s to the loader. Overflow returns 70 in rax after
//             unwinding to the entry frame.

import type { CheckResult, MemTarget, RegBase } from "./checker";
import { LocatedError } from "./diagnostics";
import type {
  Arm,
  ForkStmt,
  Operand,
  Port,
  Program,
  RegOperand,
  RegWidth,
  RegionDef,
  RegisterDef,
  Stmt,
  Type,
} from "./parser";
import { isIntType, isSigned, maxOf, minOf, widthOf, type IntType } from "./types";

// Checked-arithmetic failure codes. Each is a runtime error, reported as a
// distinct exit status (Linux profile) or a distinct value in rax (raw
// profile). None of them traps, faults or crashes the process.
const ERR_OVERFLOW = 70; // add!/sub!/mul!/div!/shl out of range for the type
const ERR_DIVZERO = 71; // div! by zero
const ERR_SHIFT = 72; // shift count >= the type's width
const ERR_CONVERT = 73; // trunc! value does not fit the target type
const ERR_BOUNDS = 74; // the access is outside [0, length) of a window or a buffer
const EXIT_SYSCALL = 60;
const INT64_MIN = -(1n << 63n);

export type Profile = "linux" | "raw";

export interface CodegenResult {
  code: Uint8Array;
  /** Entry offset inside `code` (always 0). */
  entry: number;
}

function align16(n: number): number {
  return (n + 15) & ~15;
}

/** Bytes in one element of a window, a buffer or a register. */
function memWidthBytes(w: RegWidth): number {
  return Number(w.slice(1)) / 8;
}

/** log2 of the element width: the shift that turns an index into a byte offset. */
function memShiftOf(w: RegWidth): number {
  return w === "u8" ? 0 : w === "u16" ? 1 : w === "u32" ? 2 : 3;
}

/**
 * The largest index for which `(i+1)*WIDTH` still fits in u64, i.e.
 * `2^64/WIDTH - 2`. Beyond it `i*WIDTH` or `i*WIDTH + WIDTH` would wrap, so the
 * access is refused with 70 (overflow), never with 74 and never performed.
 */
function maxIndexFor(w: RegWidth): bigint {
  return (1n << BigInt(64 - memShiftOf(w))) - 2n;
}

class Emitter {
  readonly code: number[] = [];
  private readonly labels = new Map<string, number>();
  private readonly fixups: { pos: number; label: string }[] = [];

  u8(b: number): void {
    this.code.push(b & 0xff);
  }

  bytes(...bs: number[]): void {
    for (const b of bs) this.u8(b);
  }

  u32(v: number): void {
    const x = v >>> 0;
    this.bytes(x & 0xff, (x >>> 8) & 0xff, (x >>> 16) & 0xff, (x >>> 24) & 0xff);
  }

  u64(v: bigint): void {
    let x = BigInt.asUintN(64, v);
    for (let i = 0; i < 8; i += 1) {
      this.u8(Number(x & 0xffn));
      x >>= 8n;
    }
  }

  label(name: string): void {
    this.labels.set(name, this.code.length);
  }

  private rel32(opcode: number[], label: string): void {
    for (const b of opcode) this.u8(b);
    this.fixups.push({ pos: this.code.length, label });
    this.u32(0);
  }

  /** jcc rel32 with the given second opcode byte (0x82 = jb, 0x84 = je, 0x87 = ja). */
  jcc(opcode: number, label: string): void {
    this.rel32([0x0f, opcode], label);
  }

  jmp(label: string): void {
    this.rel32([0xe9], label);
  }

  call(label: string): void {
    this.rel32([0xe8], label);
  }

  finish(): Uint8Array {
    for (const f of this.fixups) {
      const target = this.labels.get(f.label);
      if (target === undefined) throw new Error(`internal: undefined label ${f.label}`);
      const disp = target - (f.pos + 4);
      const x = disp >>> 0;
      this.code[f.pos] = x & 0xff;
      this.code[f.pos + 1] = (x >>> 8) & 0xff;
      this.code[f.pos + 2] = (x >>> 16) & 0xff;
      this.code[f.pos + 3] = (x >>> 24) & 0xff;
    }
    return Uint8Array.from(this.code);
  }
}

interface Fn {
  /** name -> slot number; slot n lives at [rbp - 8n]. */
  slots: Map<string, number>;
  params: Port[];
  /** reenter target: the label just after the prologue. */
  bodyLabel: string | null;
  /** First scratch slot (arguments staged by reenter). */
  scratchBase: number;
}

function collectNames(stmts: Stmt[], into: string[] = []): string[] {
  for (const s of stmts) {
    if (s.kind === "node") into.push(s.target);
    else if (s.kind === "bind") into.push(s.target);
    else if (s.kind === "call") into.push(...s.targets);
    else if (s.kind === "fork") for (const a of s.arms) collectNames(a.body, into);
  }
  return into;
}

function hasReenter(stmts: Stmt[]): boolean {
  for (const s of stmts) {
    if (s.kind === "reenter") return true;
    if (s.kind === "fork" && s.arms.some((a) => hasReenter(a.body))) return true;
  }
  return false;
}

function allocSlots(names: string[], firstSlot = 1): Map<string, number> {
  const map = new Map<string, number>();
  for (const n of names) if (!map.has(n)) map.set(n, map.size + firstSlot);
  return map;
}

/**
 * The slot name of an entry port. An entry port is a handle, not a value, so
 * it can never collide with a value name from the source.
 */
function portSlotName(name: string): string {
  return `$port:${name}`;
}

export function generateX86_64(
  prog: Program,
  checked: CheckResult,
  profile: Profile = "linux",
): CodegenResult {
  const e = new Emitter();
  let labelCounter = 0;
  const fresh = (prefix: string): string => `${prefix}#${labelCounter++}`;

  const loadMem = (reg: "rax" | "rcx", disp: number): void => {
    const isRax = reg === "rax";
    if (disp >= -128 && disp <= 127) {
      e.bytes(0x48, 0x8b, isRax ? 0x45 : 0x4d, disp & 0xff); // mov r64, [rbp+disp8]
    } else {
      e.bytes(0x48, 0x8b, isRax ? 0x85 : 0x8d); // mov r64, [rbp+disp32]
      e.u32(disp >>> 0);
    }
  };

  const storeRaxMem = (disp: number): void => {
    if (disp >= -128 && disp <= 127) {
      e.bytes(0x48, 0x89, 0x45, disp & 0xff); // mov [rbp+disp8], rax
    } else {
      e.bytes(0x48, 0x89, 0x85); // mov [rbp+disp32], rax
      e.u32(disp >>> 0);
    }
  };

  const slotDisp = (fn: Fn, name: string, at: { line: number; col: number }): number => {
    const slot = fn.slots.get(name);
    if (slot === undefined) {
      // The checker accepts a program only when every use has a binding on the
      // path that reaches it, so this is a compiler bug — but it is reported
      // where the use is, as a normal diagnostic, not as a panic at 1:1.
      throw new LocatedError(at.line, at.col, `value '${name}' is not bound on the path that reaches this use`);
    }
    return -slot * 8;
  };

  // The type of an operand is the one the checker resolved at this very use,
  // on the path that reaches it — never a per-name guess. This is what picks
  // the overflow test, so it has to be the binding the value really has.
  const typeOf = (o: Operand): Type =>
    o.kind === "literal" ? o.type : (checked.operandTypes.get(o) ?? "unknown");

  const load = (fn: Fn, reg: "rax" | "rcx", op: Operand): void => {
    const isRax = reg === "rax";
    if (op.kind === "literal") {
      e.bytes(0x48, isRax ? 0xb8 : 0xb9); // mov r64, imm64
      e.u64(op.value);
      return;
    }
    if (op.kind !== "ref") {
      throw new LocatedError(op.line, op.col, "internal: a device register is not a value");
    }
    loadMem(reg, slotDisp(fn, op.name, op));
  };

  // --- device accesses (variants A and B) ----------------------------------
  // A device block binds an address (`at`) or receives it as a handle, and a
  // register map (`offset`, `width`); the register's meaning never depends on
  // the address. An access is exactly one load or store instruction at
  // base + offset, emitted in program order — no fusion, no elimination, no
  // motion across another access. That is the volatility rule, and the re-read
  // test guards it.
  //
  // Stage B: the base is the handle that arrived in rdi. The entry prologue
  // stores it in a stack slot of the entry frame (values live in slots), and
  // any region reaches that slot through r15, the entry anchor, which regions
  // never touch.
  // --- entry frame ---------------------------------------------------------
  // Entry port slots come first: the handle the loader left in rdi is stored
  // in the port's own slot by the prologue, so values still live in slots.
  //
  // Slot 1 of the entry frame is [rbp - 8], which is exactly where the
  // prologue's `push r15` saved the loader's r15. Slot 1 is therefore reserved
  // and entry slots start at slot 2: otherwise an entry port would land on the
  // saved r15, and the raw epilogue's `pop r15` would hand the device handle
  // back to the loader instead of the loader's own r15.
  const ENTRY_FIRST_SLOT = 2;
  const entrySlots = new Map<string, number>();
  let nextEntrySlot = ENTRY_FIRST_SLOT;
  for (const p of prog.ports) {
    const n = portSlotName(p.name);
    if (!entrySlots.has(n)) entrySlots.set(n, nextEntrySlot++);
  }
  // The loader contract (stage C): rdi is the entry port's handle (or a
  // window's base), rsi the window's length. With an entry port the slots are
  // fixed — slot 2 is rdi, slot 3 is rsi, reserved whether or not this
  // program has a window — and the first buffer starts at slot 4, in the
  // program's own entry frame (stage 4: a module's buffer lives there too).
  const windowLenSlot = prog.ports.length > 0 ? nextEntrySlot++ : null;
  // Buffers occupy a block of slots in the entry frame, zeroed by the prologue.
  const bufferSlots = new Map<string, { slot: number; qwords: number; bytes: number }>();
  for (const b of prog.buffers) {
    const bytes = Number(b.count) * memWidthBytes(b.width);
    const qwords = Math.max(1, Math.ceil(bytes / 8));
    bufferSlots.set(b.name, { slot: nextEntrySlot, qwords, bytes });
    nextEntrySlot += qwords;
  }
  for (const n of collectNames(prog.body)) {
    if (!entrySlots.has(n)) entrySlots.set(n, nextEntrySlot++);
  }
  // Slot 1 lives above the anchor (it IS the saved r15), so the frame below
  // r15 only has to cover slots 2..entryMaxSlot: 8 * (entryMaxSlot - 1) bytes.
  const entryMaxSlot = nextEntrySlot - 1;
  const entryFrameBase = align16((entryMaxSlot - 1) * 8);
  // Body rsp is kept ≡ 8 (mod 16) in both profiles so call sites align.
  const entryFrame = profile === "linux" ? entryFrameBase + 8 : entryFrameBase;

  const entryFn: Fn = {
    slots: entrySlots,
    params: [],
    bodyLabel: null,
    scratchBase: entryMaxSlot,
  };

  const entryPortSlots = new Map<string, number>();
  for (const p of prog.ports) {
    const slot = entrySlots.get(portSlotName(p.name));
    if (slot === undefined) throw new Error(`internal: entry port '${p.name}' has no slot`);
    entryPortSlots.set(p.name, slot);
  }
  /** Slot of the window's base: the entry port that carries rdi. */
  const windowBaseSlot =
    checked.windowPort !== null ? (entryPortSlots.get(checked.windowPort.name) ?? null) : null;

  const regTarget = (o: RegOperand): { base: RegBase; reg: RegisterDef } => {
    const t = checked.regBases.get(o);
    if (!t) {
      throw new LocatedError(o.line, o.col, `internal: device register '${o.device}.${o.register}' was not checked`);
    }
    return { base: t.base, reg: t.reg };
  };

  /** rax or rcx <- entry slot n of the entry frame: mov r, [r15 + disp]. */
  const loadEntrySlot = (reg: "rax" | "rcx", slot: number): void => {
    // rbp = r15 + 8 at the entry, so slot n (at [rbp - 8n]) is [r15 + 8 - 8n].
    const disp = 8 - slot * 8;
    if (disp >= -128 && disp <= 127) {
      e.bytes(0x49, 0x8b, reg === "rax" ? 0x47 : 0x4f, disp & 0xff); // mov r, [r15+disp8]
    } else {
      e.bytes(0x49, 0x8b, reg === "rax" ? 0x87 : 0x8f); // mov r, [r15+disp32]
      e.u32(disp >>> 0);
    }
  };

  /** rax or rcx <- the handle slot of entry port `port`. */
  const loadHandle = (reg: "rax" | "rcx", port: string): void => {
    const slot = entryPortSlots.get(port);
    if (slot === undefined) throw new Error(`internal: no entry port named '${port}'`);
    loadEntrySlot(reg, slot);
  };

  /** lea rax/rcx/rdi, [r15 + disp]: the address of an entry-frame slot. */
  const leaEntry = (reg: "rax" | "rcx" | "rdi", disp: number): void => {
    const regBits = reg === "rax" ? 0 : reg === "rcx" ? 1 : 7;
    // rm = 111 with REX.B is r15 (rm = 101 would be r13).
    if (disp >= -128 && disp <= 127) {
      e.bytes(0x49, 0x8d, 0x40 | (regBits << 3) | 0x07, disp & 0xff); // lea r, [r15+disp8]
    } else {
      e.bytes(0x49, 0x8d, 0x80 | (regBits << 3) | 0x07); // lea r, [r15+disp32]
      e.u32(disp >>> 0);
    }
  };

  /** rax holds an address: load one element of `width`, zero extended. */
  const emitLoadWidth = (width: RegWidth): void => {
    switch (width) {
      case "u8":
        e.bytes(0x0f, 0xb6, 0x00); // movzx eax, byte [rax]
        break;
      case "u16":
        e.bytes(0x0f, 0xb7, 0x00); // movzx eax, word [rax]
        break;
      case "u32":
        e.bytes(0x8b, 0x00); // mov eax, [rax]  (zero-extends to rax)
        break;
      case "u64":
        e.bytes(0x48, 0x8b, 0x00); // mov rax, [rax]
        break;
    }
  };

  /** rcx holds an address, rax a value: store one element of `width`. */
  const emitStoreWidth = (width: RegWidth): void => {
    switch (width) {
      case "u8":
        e.bytes(0x88, 0x01); // mov [rcx], al
        break;
      case "u16":
        e.bytes(0x66, 0x89, 0x01); // mov [rcx], ax
        break;
      case "u32":
        e.bytes(0x89, 0x01); // mov [rcx], eax
        break;
      case "u64":
        e.bytes(0x48, 0x89, 0x01); // mov [rcx], rax
        break;
    }
  };

  /**
   * Stage C, variant 1: compute the address of element `index` of a window or
   * a buffer into rax, with the bounds check in front of it.
   *
   * The window's length is the loader's (rsi, kept in its entry slot); the
   * buffer's is COUNT*WIDTH, a constant here. The check is:
   *   - the offset arithmetic is checked: i > 2^64/WIDTH - 2 means i*WIDTH or
   *     i*WIDTH + WIDTH would wrap, so the access is refused with 70;
   *   - end = (i+1)*WIDTH is compared, unsigned, with the length: end > len
   *     is 74, and the jump happens before any byte is read or written;
   *   - address = base + (end - WIDTH).
   * Three instructions carry the bounds check itself (load the length, compare,
   * jump to the 74 stub) — no access to the memory being checked. A constant
   * index into a buffer was checked at compile time and costs no check at all.
   */
  const emitMemAddress = (
    fn: Fn,
    target: MemTarget,
    index: Operand,
    indexConst: bigint | null,
  ): void => {
    const width = target.width;
    const bytes = memWidthBytes(width);
    const shift = memShiftOf(width);
    const buf = target.kind === "buffer" ? bufferSlots.get(target.name) : undefined;
    if (target.kind === "buffer" && !buf) {
      throw new Error(`internal: buffer '${target.name}' has no slot in the entry frame`);
    }
    const bufBaseDisp = buf ? 8 - 8 * (buf.slot + buf.qwords - 1) : 0;

    if (target.kind === "buffer" && indexConst !== null) {
      // Constant index, checked against COUNT when the program was checked:
      // the address is a fixed offset in the entry frame, with no run-time check.
      leaEntry("rax", bufBaseDisp + Number(indexConst) * bytes);
      return;
    }

    load(fn, "rax", index);
    movRcxImm(maxIndexFor(width));
    cmpRaxRcx();
    e.jcc(0x87, "err:overflow"); // ja: (i+1)*WIDTH does not fit in u64 -> 70
    e.bytes(0x48, 0x83, 0xc0, 0x01); // add rax, 1
    if (shift > 0) e.bytes(0x48, 0xc1, 0xe0, shift); // shl rax, shift: end = (i+1)*WIDTH

    if (target.kind === "window") {
      if (windowLenSlot === null) throw new Error("internal: window length has no entry slot");
      loadEntrySlot("rcx", windowLenSlot); // mov rcx, [r15+lenDisp]: the length
    } else {
      movRcxImm(target.bytes!); // the buffer's static length COUNT*WIDTH
    }
    cmpRaxRcx();
    e.jcc(0x87, "err:bounds"); // ja: end > length -> 74, before the access
    e.bytes(0x48, 0x83, 0xe8, bytes); // sub rax, WIDTH: offset = i*WIDTH

    if (target.kind === "window") {
      if (windowBaseSlot === null) throw new Error("internal: window base has no entry slot");
      loadEntrySlot("rcx", windowBaseSlot); // the base the loader left in rdi
    } else {
      leaEntry("rcx", bufBaseDisp); // the buffer's base in the entry frame
    }
    e.bytes(0x48, 0x01, 0xc8); // add rax, rcx: address = base + offset
  };

  /** Add the register's offset to the base held in rax (read) or rcx (write). */
  const addOffset = (reg: "rax" | "rcx", off: bigint): void => {
    if (off === 0n) return;
    if (off <= 0x7fffffffn) {
      if (reg === "rax") {
        e.bytes(0x48, 0x05); // add rax, imm32
        e.u32(Number(off));
      } else {
        e.bytes(0x48, 0x81, 0xc1); // add rcx, imm32
        e.u32(Number(off));
      }
      return;
    }
    // An offset beyond 2 GiB: build it in a scratch register, then add.
    if (reg === "rax") {
      e.bytes(0x48, 0xb9); // mov rcx, imm64
      e.u64(off);
      e.bytes(0x48, 0x01, 0xc8); // add rax, rcx
    } else {
      e.bytes(0x48, 0xba); // mov rdx, imm64
      e.u64(off);
      e.bytes(0x48, 0x01, 0xd1); // add rcx, rdx
    }
  };

  /** One volatile read: address into rax, then a single load, zero-extended. */
  const emitRead = (o: RegOperand): void => {
    const { base, reg } = regTarget(o);
    if (base.kind === "address") {
      e.bytes(0x48, 0xb8); // mov rax, imm64 (the absolute address)
      e.u64(base.addr + reg.offset);
    } else {
      loadHandle("rax", base.port);
      addOffset("rax", reg.offset);
    }
    switch (reg.width) {
      case "u8":
        e.bytes(0x0f, 0xb6, 0x00); // movzx eax, byte [rax]
        break;
      case "u16":
        e.bytes(0x0f, 0xb7, 0x00); // movzx eax, word [rax]
        break;
      case "u32":
        e.bytes(0x8b, 0x00); // mov eax, [rax]  (zero-extends to rax)
        break;
      case "u64":
        e.bytes(0x48, 0x8b, 0x00); // mov rax, [rax]
        break;
    }
  };

  /** One volatile write: address into rcx, value into rax, then a single store. */
  const emitWrite = (fn: Fn, target: RegOperand, value: Operand): void => {
    const { base, reg } = regTarget(target);
    if (base.kind === "address") {
      e.bytes(0x48, 0xb9); // mov rcx, imm64 (the absolute address)
      e.u64(base.addr + reg.offset);
    } else {
      loadHandle("rcx", base.port);
      addOffset("rcx", reg.offset);
    }
    load(fn, "rax", value);
    switch (reg.width) {
      case "u8":
        e.bytes(0x88, 0x01); // mov [rcx], al
        break;
      case "u16":
        e.bytes(0x66, 0x89, 0x01); // mov [rcx], ax
        break;
      case "u32":
        e.bytes(0x89, 0x01); // mov [rcx], eax
        break;
      case "u64":
        e.bytes(0x48, 0x89, 0x01); // mov [rcx], rax
        break;
    }
  };

  const storeRax = (fn: Fn, name: string, at: { line: number; col: number }): void => {
    storeRaxMem(slotDisp(fn, name, at));
  };

  const emitStmts = (fn: Fn, stmts: Stmt[]): void => {
    for (const s of stmts) emitStmt(fn, s);
  };

  const emitStmt = (fn: Fn, s: Stmt): void => {
    switch (s.kind) {
      case "node": {
        emitNode(fn, s);
        break;
      }
      case "bind": {
        load(fn, "rax", s.operand);
        storeRax(fn, s.target, s);
        break;
      }
      case "call": {
        emitCall(fn, s);
        break;
      }
      case "reenter": {
        emitReenter(fn, s);
        break;
      }
      case "fork": {
        emitFork(fn, s);
        break;
      }
      case "write": {
        const mem = checked.memAccesses.get(s);
        if (mem) {
          const index = s.operands[1];
          const value = s.operands[2];
          if (!index || !value) {
            throw new LocatedError(s.line, s.col, "internal: write without an index and a value");
          }
          emitMemAddress(fn, mem.target, index, mem.indexConst);
          e.bytes(0x48, 0x89, 0xc1); // mov rcx, rax: the checked address
          load(fn, "rax", value);
          emitStoreWidth(mem.target.width);
          break;
        }
        const target = s.operands[0];
        const value = s.operands[1];
        if (!target || target.kind !== "reg" || !value) {
          throw new LocatedError(s.line, s.col, "internal: write without a register and a value");
        }
        emitWrite(fn, target, value);
        break;
      }
    }
  };

  // --- instruction helpers -------------------------------------------------

  const movRcxImm = (v: bigint): void => {
    e.bytes(0x48, 0xb9); // mov rcx, imm64
    e.u64(v);
  };
  const cmpRaxRcx = (): void => {
    e.bytes(0x48, 0x39, 0xc8); // cmp rax, rcx
  };

  /**
   * rax holds a value of type t; jump to `err` unless it fits that type.
   * Unsigned values are zero extended and signed ones sign extended, so the
   * 64-bit comparisons below are exact at every width, and no result can be
   * silently truncated. `signedSource` says how rax is to be read: a signed
   * value below zero does not fit an unsigned target even when the target is
   * u64, where every bit pattern would otherwise be acceptable.
   */
  const rangeCheck = (t: IntType, err: string, signedSource = isSigned(t)): void => {
    if (signedSource) {
      if (maxOf(t) < (1n << 63n) - 1n) {
        movRcxImm(maxOf(t));
        cmpRaxRcx();
        e.jcc(0x8f, err); // jg
      }
      if (minOf(t) > -(1n << 63n)) {
        movRcxImm(minOf(t));
        cmpRaxRcx();
        e.jcc(0x8c, err); // jl
      }
      return;
    }
    if (maxOf(t) < (1n << 64n) - 1n) {
      movRcxImm(maxOf(t));
      cmpRaxRcx();
      e.jcc(0x87, err); // ja
    }
  };

  /** rcx holds a shift count; it must be < the type's width. */
  const shiftCountCheck = (t: IntType): void => {
    e.bytes(0x48, 0x81, 0xf9); // cmp rcx, imm32
    e.u32(widthOf(t));
    e.jcc(0x83, "err:shift"); // jae
  };

  const emitNode = (fn: Fn, node: Extract<Stmt, { kind: "node" }>): void => {
    const a = node.operands[0]!;
    const b = node.operands[1];

    const intTypeOf = (o: Operand): IntType => {
      const t = typeOf(o);
      if (!isIntType(t)) throw new Error(`internal: ${node.op} operand is ${t}, not an integer`);
      return t;
    };

    switch (node.op) {
      case "bind": {
        load(fn, "rax", a);
        break;
      }

      case "add!": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        e.bytes(0x48, 0x01, 0xc8); // add rax, rcx
        if (widthOf(t) === 64) {
          e.jcc(isSigned(t) ? 0x80 : 0x82, "err:overflow"); // jo (signed) / jc (unsigned)
        } else {
          rangeCheck(t, "err:overflow");
        }
        break;
      }

      case "sub!": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        e.bytes(0x48, 0x29, 0xc8); // sub rax, rcx
        if (widthOf(t) === 64) {
          e.jcc(isSigned(t) ? 0x80 : 0x82, "err:overflow"); // jo / jc
        } else {
          // A negative difference wraps to a huge value, so the unsigned
          // range check catches underflow as well as overflow.
          rangeCheck(t, "err:overflow");
        }
        break;
      }

      case "mul!": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        if (isSigned(t)) {
          e.bytes(0x48, 0xf7, 0xe9); // imul rcx -> rdx:rax
          if (widthOf(t) === 64) {
            // Exact iff rdx is the sign extension of rax.
            e.bytes(0x48, 0x89, 0xc1); // mov rcx, rax
            e.bytes(0x48, 0xc1, 0xf9, 0x3f); // sar rcx, 63
            e.bytes(0x48, 0x39, 0xca); // cmp rdx, rcx
            e.jcc(0x85, "err:overflow"); // jne
          } else {
            // A product of two <=32-bit values is exact in rax; range checks it.
            rangeCheck(t, "err:overflow");
          }
        } else {
          e.bytes(0x48, 0xf7, 0xe1); // mul rcx -> rdx:rax
          e.bytes(0x48, 0x85, 0xd2); // test rdx, rdx
          e.jcc(0x85, "err:overflow"); // jne: high half non-zero
          rangeCheck(t, "err:overflow");
        }
        break;
      }

      case "div!": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        e.bytes(0x48, 0x85, 0xc9); // test rcx, rcx
        e.jcc(0x84, "err:divzero"); // je: division by zero is an error, never a trap
        if (isSigned(t)) {
          if (widthOf(t) === 64) {
            // The one quotient that does not fit: INT64_MIN / -1. Guard it so
            // the CPU never raises #DE. rdx holds the constants: rcx is the
            // divisor and must survive the test.
            const skip = fresh("divguard");
            e.bytes(0x48, 0xba); // mov rdx, -1
            e.u64(-1n);
            e.bytes(0x48, 0x39, 0xd1); // cmp rcx, rdx
            e.jcc(0x85, skip); // jne: divisor is not -1
            e.bytes(0x48, 0xba); // mov rdx, INT64_MIN
            e.u64(INT64_MIN);
            e.bytes(0x48, 0x39, 0xd0); // cmp rax, rdx
            e.jcc(0x84, "err:overflow"); // je: INT64_MIN / -1
            e.label(skip);
          }
          e.bytes(0x48, 0x99); // cqo
          e.bytes(0x48, 0xf7, 0xf9); // idiv rcx
          rangeCheck(t, "err:overflow"); // catches -128/-1 at 8 bits, etc.
        } else {
          e.bytes(0x31, 0xd2); // xor edx, edx
          e.bytes(0x48, 0xf7, 0xf1); // div rcx
          rangeCheck(t, "err:overflow");
        }
        break;
      }

      case "and": {
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        e.bytes(0x48, 0x21, 0xc8); // and rax, rcx
        break;
      }

      case "or": {
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        e.bytes(0x48, 0x09, 0xc8); // or rax, rcx
        break;
      }

      case "xor": {
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        e.bytes(0x48, 0x31, 0xc8); // xor rax, rcx
        break;
      }

      case "shl": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        shiftCountCheck(t);
        if (widthOf(t) < 64) {
          e.bytes(0x48, 0xd3, 0xe0); // shl rax, cl
          rangeCheck(t, "err:overflow");
        } else {
          // No bits may leave the 64-bit value: shift back and compare.
          e.bytes(0x48, 0x89, 0xc2); // mov rdx, rax  (the original)
          e.bytes(0x48, 0xd3, 0xe0); // shl rax, cl
          e.bytes(0x48, 0xd3, isSigned(t) ? 0xf8 : 0xe8); // sar/shr rax, cl
          e.bytes(0x48, 0x39, 0xd0); // cmp rax, rdx
          e.jcc(0x85, "err:overflow"); // jne
          e.bytes(0x48, 0xd3, 0xe0); // shl rax, cl (restore the result)
        }
        break;
      }

      case "shr": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        shiftCountCheck(t);
        e.bytes(0x48, 0xd3, isSigned(t) ? 0xf8 : 0xe8); // sar (signed) / shr (unsigned) rax, cl
        break;
      }

      case "eq": {
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        cmpRaxRcx();
        e.bytes(0x0f, 0x94, 0xc0); // sete al
        e.bytes(0x48, 0x0f, 0xb6, 0xc0); // movzx rax, al
        break;
      }

      case "lt":
      case "le":
      case "gt":
      case "ge": {
        const t = intTypeOf(a);
        load(fn, "rax", a);
        load(fn, "rcx", b!);
        cmpRaxRcx();
        const signed = isSigned(t);
        const setcc =
          node.op === "lt" ? (signed ? 0x9c : 0x92)
          : node.op === "le" ? (signed ? 0x9e : 0x96)
          : node.op === "gt" ? (signed ? 0x9f : 0x97)
          : signed ? 0x9d : 0x93;
        e.bytes(0x0f, setcc, 0xc0); // setl/setb al, ...
        e.bytes(0x48, 0x0f, 0xb6, 0xc0); // movzx rax, al
        break;
      }

      case "zext":
      case "sext": {
        // The slot already holds the widened value: unsigned values are zero
        // extended and signed ones sign extended, so widening is a no-op.
        load(fn, "rax", a);
        break;
      }

      case "trunc!": {
        const dst = node.targetType;
        if (dst === undefined) throw new Error("internal: trunc! without a target type");
        load(fn, "rax", a);
        rangeCheck(dst, "err:convert", isSigned(intTypeOf(a)));
        break;
      }

      case "status": {
        // bool true (1) -> 0, bool false (0) -> 1.
        load(fn, "rax", a);
        e.bytes(0x83, 0xf0, 0x01); // xor eax, 1
        break;
      }

      case "read": {
        const mem = checked.memAccesses.get(node);
        if (mem) {
          emitMemAddress(fn, mem.target, b!, mem.indexConst);
          emitLoadWidth(mem.target.width);
          break;
        }
        if (a.kind !== "reg") {
          throw new LocatedError(node.line, node.col, "internal: read without a device register");
        }
        emitRead(a);
        break;
      }

      case "length": {
        const mem = checked.memAccesses.get(node);
        if (!mem) {
          throw new LocatedError(node.line, node.col, "internal: length without a window or a buffer");
        }
        if (mem.target.kind === "window") {
          if (windowLenSlot === null) throw new Error("internal: window length has no entry slot");
          loadEntrySlot("rax", windowLenSlot); // the length the loader left in rsi
        } else {
          e.bytes(0x48, 0xb8); // mov rax, imm64: COUNT*WIDTH, a constant
          e.u64(mem.target.bytes!);
        }
        break;
      }

      default:
        throw new Error(`internal: unhandled operation '${node.op}'`);
    }

    storeRax(fn, node.target, node);
  };

  const emitCall = (fn: Fn, s: Extract<Stmt, { kind: "call" }>): void => {
    const n = s.operands.length;
    const pad = n % 2 === 0 ? 8 : 0;
    if (pad > 0) e.bytes(0x48, 0x83, 0xec, 0x08); // sub rsp, 8
    // Pushed last argument first, so parameter i lands at [rbp + 16 + 8*i].
    for (let i = n - 1; i >= 0; i -= 1) {
      load(fn, "rax", s.operands[i]!);
      e.u8(0x50); // push rax
    }
    e.call(`region:${s.region}`);
    e.bytes(0x48, 0x81, 0xc4); // add rsp, imm32
    e.u32(8 * n + pad);
    if (s.targets.length === 1) storeRax(fn, s.targets[0]!, s);
  };

  const emitReenter = (fn: Fn, s: Extract<Stmt, { kind: "reenter" }>): void => {
    if (fn.bodyLabel === null) throw new Error("internal: reenter outside a region");
    // Stage every argument in scratch slots first: an argument may read a
    // parameter that a later argument would otherwise overwrite.
    s.operands.forEach((op, i) => {
      load(fn, "rax", op);
      storeRaxMem(-(fn.scratchBase + 1 + i) * 8);
    });
    fn.params.forEach((p, i) => {
      loadMem("rax", -(fn.scratchBase + 1 + i) * 8);
      storeRax(fn, p.name, p);
    });
    e.jmp(fn.bodyLabel);
  };

  const emitFork = (fn: Fn, s: ForkStmt): void => {
    load(fn, "rax", s.operand);
    e.bytes(0x48, 0x85, 0xc0); // test rax, rax
    const falseLabel = fresh("arm");
    const afterLabel = fresh("join");
    e.jcc(0x84, falseLabel); // je: false goes to the second arm
    emitStmts(fn, s.arms[0]!.body);
    e.jmp(afterLabel);
    e.label(falseLabel);
    emitStmts(fn, s.arms[1]!.body);
    e.label(afterLabel);
  };

  // --- entry (the graph body) ---------------------------------------------
  e.label("entry");
  e.u8(0x55); // push rbp
  e.bytes(0x48, 0x89, 0xe5); // mov rbp, rsp
  e.bytes(0x41, 0x57); // push r15
  e.bytes(0x49, 0x89, 0xe7); // mov r15, rsp  (entry anchor, used by the overflow stub)
  if (entryFrame > 0) {
    e.bytes(0x48, 0x81, 0xec); // sub rsp, imm32
    e.u32(entryFrame);
  }
  // The loader passes the device handle (or a window's base) in rdi: the
  // prologue moves it into the entry port's slot. A window also gets its
  // length in rsi, stored in the slot right after the port's — entry slots 2
  // and 3, the stage C loader contract. `[[start]]` with no ports ignores
  // rdi and rsi, as before.
  const storeRegToEntrySlot = (reg: "rdi" | "rsi", slot: number): void => {
    const disp = -slot * 8;
    if (disp >= -128 && disp <= 127) {
      e.bytes(0x48, 0x89, reg === "rdi" ? 0x7d : 0x75, disp & 0xff); // mov [rbp+disp8], rdi/rsi
    } else {
      e.bytes(0x48, 0x89, reg === "rdi" ? 0xbd : 0xb5); // mov [rbp+disp32], rdi/rsi
      e.u32(disp >>> 0);
    }
  };
  for (const p of prog.ports) {
    storeRegToEntrySlot("rdi", entryPortSlots.get(p.name)!);
  }
  if (checked.windowPort !== null && windowLenSlot !== null) storeRegToEntrySlot("rsi", windowLenSlot);

  // A buffer starts at zero: the prologue zeroes its block of the entry frame,
  // so no byte of a buffer is ever uninitialised. rdi and rsi are already in
  // their slots, so the block is reached through r15.
  for (const info of bufferSlots.values()) {
    leaEntry("rdi", 8 - 8 * (info.slot + info.qwords - 1));
    e.bytes(0x31, 0xc0); // xor eax, eax
    e.bytes(0x48, 0xc7, 0xc1); // mov rcx, imm32
    e.u32(info.qwords);
    e.bytes(0xf3, 0x48, 0xab); // rep stosq
  }

  emitStmts(entryFn, prog.body);

  // !exit
  load(entryFn, "rax", prog.exit.operand);
  if (profile === "linux") {
    e.bytes(0x89, 0xc7); // mov edi, eax  (kernel takes the low 8 bits)
    e.bytes(0xb8); // mov eax, 60
    e.u32(EXIT_SYSCALL);
    e.bytes(0x0f, 0x05); // syscall
  } else {
    // Raw profile: the result stays in rax and control returns to the loader.
    e.bytes(0x4c, 0x89, 0xfc); // mov rsp, r15
    e.bytes(0x41, 0x5f); // pop r15
    e.u8(0x5d); // pop rbp
    e.u8(0xc3); // ret
  }

  // --- regions -------------------------------------------------------------
  for (const def of prog.regions) {
    emitRegion(def);
  }

  function emitRegion(def: RegionDef): void {
    const info = checked.regions.get(def.name);
    if (!info) throw new Error(`internal: region '${def.name}' was not checked`);

    const names = [...def.params.map((p) => p.name), ...collectNames(def.body)];
    const slots = allocSlots(names);
    const scratch = hasReenter(def.body) ? def.params.length : 0;
    const frame = align16((slots.size + scratch) * 8) + 8;
    const fn: Fn = {
      slots,
      params: def.params,
      bodyLabel: `body:${def.name}`,
      scratchBase: slots.size,
    };

    e.label(`region:${def.name}`);
    e.u8(0x55); // push rbp
    e.bytes(0x48, 0x89, 0xe5); // mov rbp, rsp
    e.bytes(0x48, 0x81, 0xec); // sub rsp, imm32
    e.u32(frame);
    def.params.forEach((p, i) => {
      loadMem("rax", 16 + 8 * i); // argument i pushed by the caller
      storeRax(fn, p.name, p);
    });

    e.label(`body:${def.name}`);
    emitStmts(fn, def.body);

    // Fall-through return: the result port, or nothing for a 0-result region.
    // A region that never returns (every path reenters) has no fall-through
    // return to emit: the code above never reaches this point.
    if (info.returns && def.results.length === 1) {
      const rp = def.results[0]!;
      load(fn, "rax", { kind: "ref", name: rp.name, line: rp.line, col: rp.col });
    }
    e.u8(0xc9); // leave
    e.u8(0xc3); // ret
  }

  // --- checked-arithmetic failure stubs -----------------------------------
  // One stub per runtime error. Each leaves the process (or, in the raw
  // profile, unwinds to the entry frame) with a distinct code, so an error is
  // reported rather than turning into a fault, a trap or a wrong answer.
  const errorStub = (label: string, code: number): void => {
    e.label(label);
    if (profile === "linux") {
      e.bytes(0xbf); // mov edi, code
      e.u32(code);
      e.bytes(0xb8); // mov eax, 60
      e.u32(EXIT_SYSCALL);
      e.bytes(0x0f, 0x05); // syscall
    } else {
      // Unwind to the entry frame (r15) and return the code in rax.
      e.bytes(0xb8); // mov eax, code
      e.u32(code);
      e.bytes(0x4c, 0x89, 0xfc); // mov rsp, r15
      e.bytes(0x41, 0x5f); // pop r15
      e.u8(0x5d); // pop rbp
      e.u8(0xc3); // ret
    }
  };

  errorStub("err:overflow", ERR_OVERFLOW);
  errorStub("err:divzero", ERR_DIVZERO);
  errorStub("err:shift", ERR_SHIFT);
  errorStub("err:convert", ERR_CONVERT);
  errorStub("err:bounds", ERR_BOUNDS);

  return { code: e.finish(), entry: 0 };
}
