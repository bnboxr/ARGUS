// ARGUS seed compiler — static checks: names, types, ports, effects, control.
//
// Every value is immutable, has one type and one unique name in its region,
// and may only be referenced by an earlier statement on the same path.
//
// Variant A rules enforced here:
//   * a region's parameters are its input ports, its result port(s) its output;
//   * a call must pass one value per parameter, of the declared type, and may
//     only require effects the caller declares;
//   * a fork takes a bool and opens exactly two arms; every arm that falls
//     through must bind the same names with the same types (the junction);
//   * reenter targets the enclosing region, matches its parameters, and is the
//     last operation of its arm (tail position, checked by the parser);
//   * region calls must be acyclic — loops are reenter, never recursion, so no
//     input can exhaust the stack through calls;
//   * every path that reaches the end of a region binds its result ports.
//
// All errors are collected so a single run reports everything it can.

import { CompileError, type Diag } from "./diagnostics";
import {
  INT_TYPES,
  MAX_U64,
  deviceNameOf,
  isIntType,
  isSigned,
  widthOf,
  type DeviceType,
} from "./types";
import type {
  BufferDef,
  DeviceDef,
  ForkStmt,
  NodeStmt,
  Operand,
  Port,
  Program,
  RegOperand,
  RegWidth,
  RegionDef,
  RegisterDef,
  Stmt,
  Type,
  WindowDef,
  WriteStmt,
} from "./parser";

const INTEGRAL: Type[] = [...INT_TYPES];

function isIntegral(t: Type): boolean {
  return INTEGRAL.includes(t);
}

/**
 * The largest buffer a program may declare, in bytes. A buffer lives in the
 * entry frame (zeroed by the prologue, lifetime = the whole call), so its size
 * is bounded here rather than by the loader's stack.
 */
export const MAX_BUFFER_BYTES = 65536n;

export interface RegionCheck {
  def: RegionDef;
  /** False when every path reenters, i.e. the region never returns. */
  returns: boolean;
}

/**
 * Where the address of a register access comes from: the stage A `at` clause
 * named in source, or the handle of an entry port (stage B).
 */
export type RegBase =
  | { kind: "address"; addr: bigint }
  | { kind: "handle"; port: string };

/** A checked register access: which device and register, and its base. */
export interface RegTarget {
  base: RegBase;
  device: string;
  reg: RegisterDef;
}

/**
 * What a memory access names (stage C, variant 1): a window whose length is the
 * loader's, or a buffer whose length is COUNT*WIDTH.
 */
export interface MemTarget {
  kind: "window" | "buffer";
  name: string;
  width: RegWidth;
  readOnly: boolean;
  /** Static byte length for a buffer; null for a window (length at run time). */
  bytes: bigint | null;
}

/** A checked `read`, `write` or `length` on a window or a buffer. */
export interface MemAccess {
  target: MemTarget;
  /** The index when it is a literal (checked statically for a buffer); null when computed. */
  indexConst: bigint | null;
}

export interface CheckResult {
  regions: Map<string, RegionCheck>;
  /** Every device register access, with where its base address comes from. */
  regBases: Map<RegOperand, RegTarget>;
  /**
   * The type of every operand at the point where it is used, resolved on the
   * path that actually reaches that use. This — not a per-name map — is what
   * code generation reads: a name may be bound with different types on
   * different paths (an arm that reenters versus one that falls through), and
   * only the binding that reaches the use may decide the overflow test.
   */
  operandTypes: Map<Operand, Type>;
  /** Every checked access to a window or a buffer, keyed by its statement. */
  memAccesses: Map<NodeStmt | WriteStmt, MemAccess>;
  /** The entry port that carries the window's base (rdi) and length (rsi). */
  windowPort: Port | null;
}

interface Ctx {
  regionName: string | null;
  effects: Set<string>;
}

/** Does this statement list reach the end of its block? */
function fallsThrough(stmts: Stmt[]): boolean {
  for (const s of stmts) {
    if (s.kind === "reenter") return false;
    if (s.kind === "fork" && !s.arms.some((a) => fallsThrough(a.body))) return false;
  }
  return true;
}

export function check(prog: Program, file: string): CheckResult {
  const diags: Diag[] = [];
  const err = (line: number, col: number, message: string) => {
    diags.push({ line, col, message });
  };

  // --- device table: binding clause + register map -------------------------
  // The register map's meaning (offset, width, mode) never depends on the
  // address clause. Geometry is checked against `span`; the address is used
  // only when generating an access, never to decide what a register is.
  const devices = new Map<string, DeviceDef>();
  const registerMaps = new Map<string, Map<string, RegisterDef>>();
  const widthBytes = (w: RegWidth): bigint => BigInt(Number(w.slice(1)) / 8);

  for (const dev of prog.devices) {
    if (devices.has(dev.name)) {
      err(dev.line, dev.col, `duplicate device '${dev.name}'`);
      continue;
    }
    devices.set(dev.name, dev);
    const map = new Map<string, RegisterDef>();
    registerMaps.set(dev.name, map);

    if (dev.span === 0n) {
      err(dev.line, dev.col, `device '${dev.name}' has span 0 — a device spans at least one byte`);
    }
    if (dev.address !== null && dev.address + dev.span > MAX_U64) {
      err(dev.line, dev.col, `device '${dev.name}': address + span exceeds u64`);
    }

    for (const reg of dev.registers) {
      if (map.has(reg.name)) {
        err(reg.line, reg.col, `duplicate register '${reg.name}' in device '${dev.name}'`);
        continue;
      }
      map.set(reg.name, reg);
      const bytes = widthBytes(reg.width);
      if (reg.offset % bytes !== 0n) {
        err(
          reg.line,
          reg.col,
          `register '${dev.name}.${reg.name}' offset ${reg.offset} is not aligned to its width ${reg.width} (offset must be a multiple of ${bytes})`,
        );
      }
      if (reg.offset + bytes > dev.span) {
        err(
          reg.line,
          reg.col,
          `register '${dev.name}.${reg.name}' (offset ${reg.offset}, ${reg.width}) ends at ${reg.offset + bytes}, beyond device '${dev.name}' span ${dev.span}`,
        );
      }
    }

    // Registers may not overlap: each byte of the span belongs to at most one.
    for (let i = 0; i < dev.registers.length; i += 1) {
      const a = dev.registers[i]!;
      const aEnd = a.offset + widthBytes(a.width);
      for (let j = i + 1; j < dev.registers.length; j += 1) {
        const b = dev.registers[j]!;
        if (a.name === b.name) continue;
        const bEnd = b.offset + widthBytes(b.width);
        if (a.offset < bEnd && b.offset < aEnd) {
          err(
            b.line,
            b.col,
            `register '${dev.name}.${b.name}' (offset ${b.offset}, ${b.width}) overlaps register '${dev.name}.${a.name}' (offset ${a.offset}, ${a.width})`,
          );
        }
      }
    }
  }

  // --- windows and buffers (stage C, variant 1) ----------------------------
  // A window's length comes from the loader (rsi), so it is never a static
  // number; a buffer's length is COUNT*WIDTH, known here. A device, a window
  // and a buffer share one namespace, so a name says which one is meant.
  const windows = new Map<string, WindowDef>();
  const buffers = new Map<string, BufferDef>();

  for (const w of prog.windows) {
    if (windows.size >= 1) {
      err(
        w.line,
        w.col,
        "more than one [[window]] — the loader passes one base in rdi and one length in rsi, so a program has at most one window",
      );
      continue;
    }
    if (devices.has(w.name) || buffers.has(w.name)) {
      err(w.line, w.col, `duplicate name '${w.name}' — a device, a window and a buffer share one namespace`);
      continue;
    }
    windows.set(w.name, w);
  }

  for (const b of prog.buffers) {
    if (devices.has(b.name) || windows.has(b.name) || buffers.has(b.name)) {
      err(b.line, b.col, `duplicate name '${b.name}' — a device, a window and a buffer share one namespace`);
      continue;
    }
    if (b.count === 0n) {
      err(b.line, b.col, `buffer '${b.name}' has COUNT 0 — a buffer holds at least one element`);
      continue;
    }
    const bytes = b.count * widthBytes(b.width);
    if (bytes > MAX_BUFFER_BYTES) {
      err(
        b.line,
        b.col,
        `buffer '${b.name}' is ${bytes} bytes — a buffer is at most ${MAX_BUFFER_BYTES} bytes in this stage`,
      );
      continue;
    }
    buffers.set(b.name, b);
  }

  // --- entry ports: the device handle or the window the loader passes -------
  // A `[[device]]` block without `at` is a nominal type, and the only value of
  // that type is the entry port that carries the handle. There is no integer
  // that converts to it, so a program that has no port of the type cannot name
  // a register of that device at all. A `[[window]]` is bound the same way:
  // the port names the window, and the loader passes its base in rdi and its
  // length in rsi.
  const entryPorts = new Map<string, Port>();
  let windowPort: Port | null = null;
  prog.ports.forEach((p, idx) => {
    if (idx > 0) {
      err(
        p.line,
        p.col,
        `the entry has ${prog.ports.length} ports — the loader passes one device handle in rdi, so at most one entry port is supported`,
      );
      return;
    }
    const name = deviceNameOf(p.type as DeviceType);
    if (windows.has(name)) {
      windowPort = p;
      return;
    }
    if (!devices.has(name)) {
      const names = [...devices.keys(), ...windows.keys()];
      err(
        p.line,
        p.col,
        `entry port '${p.name}' has type '${name}' — an entry port takes a device type declared with [[device]]` +
          (names.length > 0 ? `: ${names.join(", ")}` : " (no device is declared)") +
          ", or a window declared with [[window]]",
      );
      return;
    }
    entryPorts.set(p.name, p);
  });

  // A window the loader never binds has no base and no length, and the source
  // has no other way to reach one: that is an error at the declaration.
  for (const w of windows.values()) {
    if (windowPort === null || deviceNameOf(windowPort.type as DeviceType) !== w.name) {
      err(
        w.line,
        w.col,
        `window '${w.name}' is never bound to the loader — declare [[start (h : ${w.name})]] so the base arrives in rdi and the length in rsi`,
      );
    }
  }

  // --- region table --------------------------------------------------------
  const regions = new Map<string, RegionCheck>();
  for (const def of prog.regions) {
    if (regions.has(def.name)) {
      err(def.line, def.col, `duplicate region '${def.name}'`);
      continue;
    }
    const seen = new Set<string>();
    for (const p of [...def.params, ...def.results]) {
      if (seen.has(p.name)) {
        err(p.line, p.col, `duplicate port name '${p.name}' in region '${def.name}'`);
      }
      seen.add(p.name);
    }
    if (def.results.length !== 1) {
      err(
        def.line,
        def.col,
        def.results.length === 0
          ? `region '${def.name}' declares no result port — a region returns exactly one result in this seed`
          : `region '${def.name}' declares ${def.results.length} result ports — a region returns exactly one in this seed`,
      );
    }
    regions.set(def.name, { def, returns: fallsThrough(def.body) });
  }

  // --- recursion: region calls must be acyclic -----------------------------
  type Edge = { from: string; to: string; line: number; col: number };
  const edges: Edge[] = [];
  const collectCalls = (stmts: Stmt[], from: string) => {
    for (const s of stmts) {
      if (s.kind === "call") edges.push({ from, to: s.region, line: s.line, col: s.col });
      if (s.kind === "fork") for (const a of s.arms) collectCalls(a.body, from);
    }
  };
  for (const def of prog.regions) collectCalls(def.body, def.name);
  collectCalls(prog.body, "<graph>");

  const adjacency = new Map<string, Edge[]>();
  for (const e of edges) {
    const list = adjacency.get(e.from) ?? [];
    list.push(e);
    adjacency.set(e.from, list);
  }
  const state = new Map<string, "visiting" | "done">();
  const stack: string[] = [];
  const visit = (node: string): void => {
    state.set(node, "visiting");
    stack.push(node);
    for (const e of adjacency.get(node) ?? []) {
      const s = state.get(e.to);
      if (s === "visiting") {
        const at = stack.indexOf(e.to);
        const cycle = [...stack.slice(at >= 0 ? at : 0), e.to].join(" -> ");
        err(e.line, e.col, `call to '${e.to}' closes a recursion cycle (${cycle}) — region calls must not recurse; use reenter for loops`);
        continue;
      }
      if (s === undefined) visit(e.to);
    }
    stack.pop();
    state.set(node, "done");
  };
  for (const name of regions.keys()) {
    if (state.get(name) === undefined) visit(name);
  }

  // --- bodies --------------------------------------------------------------
  const operandTypes = new Map<Operand, Type>();
  const regLookups = new Map<RegOperand, RegisterDef | null>();
  const regBases = new Map<RegOperand, RegBase>();

  /** The entry port that carries a handle of device `name`, if the graph has one. */
  const handleFor = (name: string): Port | undefined => {
    for (const p of entryPorts.values()) {
      if (deviceNameOf(p.type as DeviceType) === name) return p;
    }
    return undefined;
  };

  /**
   * Resolve `x.register`, reporting unknown device/register at its location.
   * `x` is either an entry port (its type names the device) or a device name.
   * The base address is decided here too: a port prefix uses that handle, a
   * device prefix uses its `at` clause when it has one, and otherwise the only
   * handle of that device type the graph has.
   */
  const regOf = (o: RegOperand): RegisterDef | null => {
    if (regLookups.has(o)) return regLookups.get(o)!;
    let found: RegisterDef | null = null;
    const port = entryPorts.get(o.device);
    const devName = port ? deviceNameOf(port.type as DeviceType) : o.device;
    const dev = devices.get(devName);
    if (!dev) {
      if (!port) {
        const names = [...devices.keys()];
        err(
          o.line,
          o.col,
          names.length > 0
            ? `unknown device '${o.device}' — declared devices: ${names.join(", ")}`
            : `unknown device '${o.device}' — no device is declared`,
        );
      }
    } else {
      const reg = registerMaps.get(devName)!.get(o.register);
      if (!reg) {
        const names = dev.registers.map((r) => r.name);
        err(
          o.regLine,
          o.regCol,
          names.length > 0
            ? `unknown register '${o.device}.${o.register}' — device '${devName}' declares: ${names.join(", ")}`
            : `unknown register '${o.device}.${o.register}' — device '${devName}' declares no registers`,
        );
      } else {
        found = reg;
        // Where the base comes from: the port the source named, else the `at`
        // clause, else the handle of that device type — and if the graph has
        // none, the register cannot be named at all.
        const handle = port ?? (dev.address === null ? handleFor(devName) : undefined);
        if (handle) {
          regBases.set(o, { base: { kind: "handle", port: handle.name }, device: devName, reg });
        } else if (dev.address !== null) {
          regBases.set(o, { base: { kind: "address", addr: dev.address }, device: devName, reg });
        } else {
          err(
            o.line,
            o.col,
            `cannot name register '${o.device}.${o.register}': device '${devName}' has no 'at' address and the graph has no entry port of type '${devName}' — the handle comes from the loader as [[start (h : ${devName})]]`,
          );
        }
      }
    }
    regLookups.set(o, found);
    return found;
  };

  const resolveReg = (o: RegOperand, allowReg: boolean): RegisterDef | null => {
    const reg = regOf(o);
    if (!allowReg && reg) {
      err(
        o.line,
        o.col,
        `register '${o.device}.${o.register}' is a device register — access it with 'read' or 'write', not as a value`,
      );
    }
    operandTypes.set(o, reg ? reg.width : "unknown");
    return reg;
  };

  const resolve = (o: Operand, env: Map<string, Type>, allowReg = false): Type => {
    let t: Type;
    if (o.kind === "literal") {
      t = o.type;
    } else if (o.kind === "reg") {
      const reg = resolveReg(o, allowReg);
      t = reg ? reg.width : "unknown";
    } else {
      const bound = env.get(o.name);
      if (bound === undefined) {
        if (windows.has(o.name)) {
          // A window is not a value: it is reached by index, at an access.
          err(o.line, o.col, `a window is not a value — access it as '${o.name}, <index>'`);
        } else if (buffers.has(o.name)) {
          err(o.line, o.col, `a buffer is not a value — access it as '${o.name}, <index>'`);
        } else if (entryPorts.has(o.name)) {
          // A handle is not a value: it can only be the prefix of a register.
          err(
            o.line,
            o.col,
            `'${o.name}' is a device handle, not a value — access its registers as '${o.name}.<register>'`,
          );
        } else if (windowPort !== null && windowPort.name === o.name) {
          const w = windows.get(deviceNameOf(windowPort.type as DeviceType));
          err(
            o.line,
            o.col,
            `'${o.name}' carries the handle of window '${w ? w.name : o.name}', not a value — access the window as '${w ? w.name : o.name}, <index>'`,
          );
        } else {
          err(o.line, o.col, `unknown name '${o.name}' — a value must be defined earlier in this region`);
        }
        t = "unknown";
      } else {
        t = bound;
      }
    }
    operandTypes.set(o, t);
    return t;
  };

  const bind = (name: string, ty: Type, at: { line: number; col: number }, env: Map<string, Type>) => {
    if (windows.has(name) || buffers.has(name)) {
      err(
        at.line,
        at.col,
        `'${name}' names a ${windows.has(name) ? "window" : "buffer"} and cannot name a value`,
      );
      return;
    }
    if (env.has(name)) {
      err(at.line, at.col, `duplicate value name '${name}' in this region`);
      return;
    }
    env.set(name, ty);
  };

  // --- memory accesses (stage C, variant 1) --------------------------------
  // `win, i >> read >> b`, `win, i, b >> write`, `win >> length >> n`, and the
  // same three on a buffer. The window's length is the loader's (rsi); the
  // buffer's is COUNT*WIDTH, so a constant index is checked here. The index is
  // a u64 and the value is exactly the element width — no implicit conversion.
  const memAccesses = new Map<NodeStmt | WriteStmt, MemAccess>();

  const memTargetOf = (o: Operand): MemTarget | null => {
    if (o.kind !== "ref") return null;
    const w = windows.get(o.name);
    if (w) return { kind: "window", name: w.name, width: w.width, readOnly: w.readOnly, bytes: null };
    const b = buffers.get(o.name);
    if (b) {
      return {
        kind: "buffer",
        name: b.name,
        width: b.width,
        readOnly: false,
        bytes: b.count * widthBytes(b.width),
      };
    }
    return null;
  };

  const memTargetOrError = (o: Operand, what: string): MemTarget | null => {
    const t = memTargetOf(o);
    if (t) return t;
    if (o.kind === "ref") {
      if (
        devices.has(o.name) ||
        entryPorts.has(o.name) ||
        (windowPort !== null && windowPort.name === o.name)
      ) {
        err(
          o.line,
          o.col,
          `${what} takes a window or a buffer name, not a device — access a device through its registers, e.g. 'uart.status >> read >> seen'`,
        );
      } else {
        err(
          o.line,
          o.col,
          `${what} takes a window or a buffer name, and '${o.name}' is not one — declare [[window ${o.name} : …]] or [[buffer ${o.name} : …]]`,
        );
      }
    } else if (o.kind === "reg") {
      err(o.line, o.col, `${what} takes a window or a buffer name, not the register '${o.device}.${o.register}'`);
    } else {
      err(o.line, o.col, `${what} takes a window or a buffer name, got the literal ${o.value}:${o.type}`);
    }
    return null;
  };

  type IndexCheck = { ok: true; indexConst: bigint | null } | { ok: false };

  const checkMemIndex = (o: Operand, target: MemTarget, env: Map<string, Type>): IndexCheck => {
    const t = resolve(o, env);
    if (t === "unknown") return { ok: false };
    if (t !== "u64") {
      err(o.line, o.col, `the index into ${target.kind} '${target.name}' is u64, got ${t}`);
      return { ok: false };
    }
    if (o.kind === "literal") {
      if (target.kind === "buffer") {
        const b = buffers.get(target.name)!;
        if (o.value >= b.count) {
          err(
            o.line,
            o.col,
            `index ${o.value} is out of range for buffer '${target.name}' — COUNT is ${b.count}, so a constant index must be less than ${b.count}`,
          );
          return { ok: false };
        }
      }
      return { ok: true, indexConst: o.value };
    }
    return { ok: true, indexConst: null };
  };

  const requireMemory = (at: { line: number; col: number }, ctx: Ctx, what: string): void => {
    if (!ctx.effects.has("memory")) {
      const caller = ctx.regionName === null ? "the graph" : `region '${ctx.regionName}'`;
      err(at.line, at.col, `${what} requires the 'memory' effect, which ${caller} does not declare`);
    }
  };

  const checkArgs = (
    operands: Operand[],
    ports: Port[],
    env: Map<string, Type>,
    at: { line: number; col: number },
    what: string,
  ) => {
    if (operands.length !== ports.length) {
      err(at.line, at.col, `${what} takes ${ports.length} argument(s), got ${operands.length}`);
      return;
    }
    for (let i = 0; i < ports.length; i += 1) {
      const o = operands[i]!;
      const got = resolve(o, env);
      if (got !== "unknown" && got !== ports[i]!.type) {
        err(o.line, o.col, `${what} parameter '${ports[i]!.name}' is ${ports[i]!.type}, got ${got}`);
      }
    }
  };

  const checkOperation = (node: NodeStmt, ts: Type[]): Type => {
    const { op, operands } = node;
    const fail = (message: string) => err(node.line, node.col, message);
    const arity = (n: number): boolean => {
      if (operands.length !== n) {
        fail(`${op} takes ${n} operand${n === 1 ? "" : "s"}, got ${operands.length}`);
        return false;
      }
      return true;
    };
    const poisoned = ts.some((t) => t === "unknown");

    /** Two integer operands of one and the same type; returns that type. */
    const sameInt = (): Type => {
      const [a, b] = ts as [Type, Type];
      if (!isIntType(a) || !isIntType(b)) {
        fail(`${op} needs two integer operands, got ${a} and ${b}`);
        return "unknown";
      }
      if (a !== b) {
        fail(`${op} needs two operands of the same type, got ${a} and ${b}`);
        return "unknown";
      }
      return a;
    };

    /** One integer operand, plus the target type the source names. */
    const conversion = (): Type => {
      const src = ts[0]!;
      const dst = node.targetType;
      if (dst === undefined) {
        fail(`internal: ${op} has no target type`);
        return "unknown";
      }
      if (!isIntType(src)) {
        fail(`${op} converts an integer, got ${src}`);
        return "unknown";
      }
      if (op === "zext") {
        if (isSigned(src)) {
          fail(`zext widens an unsigned value; ${src} is signed — use sext`);
          return "unknown";
        }
        if (widthOf(dst) <= widthOf(src)) {
          fail(`zext must widen, but ${src} -> ${dst} would lose information — trunc! narrows explicitly`);
          return "unknown";
        }
      } else if (op === "sext") {
        if (!isSigned(src)) {
          fail(`sext widens a signed value; ${src} is unsigned — use zext`);
          return "unknown";
        }
        if (!isSigned(dst) || widthOf(dst) <= widthOf(src)) {
          fail(`sext must widen to a signed type, but ${src} -> ${dst} is not a wider signed type`);
          return "unknown";
        }
      } else {
        // trunc!: narrower, or the same width with the other signedness.
        if (widthOf(dst) > widthOf(src)) {
          fail(`trunc! narrows, but ${src} -> ${dst} widens — use zext or sext`);
          return "unknown";
        }
        if (widthOf(dst) === widthOf(src) && isSigned(dst) === isSigned(src)) {
          fail(`trunc! from ${src} to ${dst} changes nothing`);
          return "unknown";
        }
      }
      return dst;
    };

    switch (op) {
      case "bind": {
        if (!arity(1)) return "unknown";
        return ts[0]!;
      }

      case "add!":
      case "sub!":
      case "mul!":
      case "div!":
      case "and":
      case "or":
      case "xor":
      case "shl":
      case "shr": {
        if (!arity(2)) return "unknown";
        if (poisoned) return "unknown";
        return sameInt();
      }

      case "eq": {
        if (!arity(2)) return "unknown";
        const [a, b] = ts as [Type, Type];
        if (poisoned) return "unknown";
        if (a !== b) {
          fail(`eq compares two values of the same type, got ${a} and ${b}`);
          return "unknown";
        }
        if (!isIntType(a) && a !== "bool") {
          fail(`eq compares two integers or two bools, got ${a}`);
          return "unknown";
        }
        return "bool";
      }

      case "lt":
      case "le":
      case "gt":
      case "ge": {
        if (!arity(2)) return "unknown";
        if (poisoned) return "unknown";
        const t = sameInt();
        return t === "unknown" ? "unknown" : "bool";
      }

      case "zext":
      case "sext":
      case "trunc!": {
        if (!arity(1)) return "unknown";
        if (poisoned) return "unknown";
        return conversion();
      }

      case "status": {
        if (!arity(1)) return "unknown";
        const a = ts[0]!;
        if (a === "unknown") return "unknown";
        if (a !== "bool") {
          fail(`status turns a bool into an exit status, got ${a}`);
          return "unknown";
        }
        return "status";
      }

      case "read": {
        if (!arity(1)) return "unknown";
        const o = operands[0]!;
        if (o.kind !== "reg") {
          fail("read takes a device register, e.g. 'uart.status >> read >> seen'");
          return "unknown";
        }
        return ts[0]!;
      }

      default:
        fail(`unknown operation '${op}'`);
        return "unknown";
    }
  };

  const checkBody = (stmts: Stmt[], env: Map<string, Type>, ctx: Ctx): boolean => {
    for (let idx = 0; idx < stmts.length; idx += 1) {
      const s = stmts[idx]!;

      switch (s.kind) {
        case "node": {
          // `win, i >> read >> b`: a window or a buffer, an index, one element.
          if (s.op === "read" && s.operands.length === 2) {
            const target = memTargetOrError(s.operands[0]!, "read");
            if (!target) {
              bind(s.target, "unknown", s, env);
              break;
            }
            requireMemory(s, ctx, `reading ${target.kind} '${target.name}'`);
            const idx = checkMemIndex(s.operands[1]!, target, env);
            if (idx.ok) memAccesses.set(s, { target, indexConst: idx.indexConst });
            bind(s.target, target.width, s, env);
            break;
          }
          // `win >> length >> n`: the length in bytes, u64 — the loader's for a
          // window, COUNT*WIDTH for a buffer.
          if (s.op === "length") {
            if (s.operands.length !== 1) {
              err(
                s.line,
                s.col,
                `length takes a window or a buffer name, got ${s.operands.length} operand${s.operands.length === 1 ? "" : "s"}`,
              );
              bind(s.target, "unknown", s, env);
              break;
            }
            const target = memTargetOrError(s.operands[0]!, "length");
            if (!target) {
              bind(s.target, "unknown", s, env);
              break;
            }
            requireMemory(s, ctx, `'length' of ${target.kind} '${target.name}'`);
            memAccesses.set(s, { target, indexConst: null });
            bind(s.target, "u64", s, env);
            break;
          }
          if (s.op === "read" && s.operands.length !== 1) {
            err(
              s.line,
              s.col,
              `read takes a device register ('uart.status >> read >> seen') or a window or a buffer and an index ('win, i >> read >> b'), got ${s.operands.length} operands`,
            );
            for (const o of s.operands) resolve(o, env, false);
            bind(s.target, "unknown", s, env);
            break;
          }
          const isRead = s.op === "read";
          const ts = s.operands.map((o) => resolve(o, env, isRead));
          const first = s.operands.length === 1 ? s.operands[0] : undefined;
          if (isRead && first && first.kind === "reg") {
            const o = first;
            const reg = regOf(o);
            if (reg) {
              if (reg.mode !== "read") {
                err(o.regLine, o.regCol, `register '${o.device}.${o.register}' is write-only; it cannot be read`);
              }
              if (!ctx.effects.has("device")) {
                const caller = ctx.regionName === null ? "the graph" : `region '${ctx.regionName}'`;
                err(
                  s.line,
                  s.col,
                  `reading register '${o.device}.${o.register}' requires the 'device' effect, which ${caller} does not declare`,
                );
              }
            }
          }
          const rt = checkOperation(s, ts);
          bind(s.target, rt, s, env);
          break;
        }

        case "write": {
          // `win, i, b >> write`: a window or a buffer, an index, one element.
          if (s.operands.length === 3) {
            const target = memTargetOrError(s.operands[0]!, "write");
            const value = s.operands[2]!;
            if (!target) {
              resolve(s.operands[1]!, env, false);
              resolve(value, env, false);
              break;
            }
            requireMemory(s, ctx, `writing ${target.kind} '${target.name}'`);
            if (target.kind === "window" && target.readOnly) {
              const o = s.operands[0]!;
              err(o.line, o.col, `window '${target.name}' is read-only; it cannot be written`);
            }
            const idx = checkMemIndex(s.operands[1]!, target, env);
            if (idx.ok) memAccesses.set(s, { target, indexConst: idx.indexConst });
            const vt = resolve(value, env, false);
            if (vt !== "unknown" && vt !== target.width) {
              err(
                value.line,
                value.col,
                `write to ${target.kind} '${target.name}' expects ${target.width}, got ${vt}`,
              );
            }
            break;
          }
          if (s.operands.length !== 2) {
            err(
              s.line,
              s.col,
              `write takes a device register and a value, got ${s.operands.length} operand${s.operands.length === 1 ? "" : "s"}`,
            );
            for (const o of s.operands) resolve(o, env, false);
            break;
          }
          const target = s.operands[0]!;
          const value = s.operands[1]!;
          let reg: RegisterDef | null = null;
          if (target.kind !== "reg") {
            err(target.line, target.col, "write targets a device register, e.g. 'uart.data, value >> write'");
            resolve(target, env, false);
          } else {
            reg = resolveReg(target, true);
            if (reg) {
              if (reg.mode !== "write") {
                err(target.regLine, target.regCol, `register '${target.device}.${target.register}' is read-only; it cannot be written`);
              }
              if (!ctx.effects.has("device")) {
                const caller = ctx.regionName === null ? "the graph" : `region '${ctx.regionName}'`;
                err(
                  s.line,
                  s.col,
                  `writing register '${target.device}.${target.register}' requires the 'device' effect, which ${caller} does not declare`,
                );
              }
            }
          }
          const vt = resolve(value, env, false);
          if (reg && target.kind === "reg" && vt !== "unknown" && vt !== reg.width) {
            err(
              value.line,
              value.col,
              `write to '${target.device}.${target.register}' expects ${reg.width}, got ${vt}`,
            );
          }
          break;
        }

        case "bind": {
          const t = resolve(s.operand, env);
          bind(s.target, t, s, env);
          break;
        }

        case "call": {
          const info = regions.get(s.region);
          if (!info) {
            err(s.line, s.col, `unknown region '${s.region}'`);
            break;
          }
          checkArgs(s.operands, info.def.params, env, s, `region '${s.region}'`);
          const caller = ctx.regionName === null ? "the graph" : `region '${ctx.regionName}'`;
          for (const e of info.def.effects) {
            if (!ctx.effects.has(e)) {
              err(s.line, s.col, `region '${s.region}' requires effect '${e}', which ${caller} does not declare`);
            }
          }
          if (!info.returns) {
            err(s.line, s.col, `region '${s.region}' never returns (every path reenters), so it cannot be called`);
          }
          if (s.targets.length !== info.def.results.length) {
            err(s.line, s.col, `region '${s.region}' returns ${info.def.results.length} result(s), but ${s.targets.length} name(s) were given`);
          } else {
            s.targets.forEach((t, k) => bind(t, info.def.results[k]!.type, s, env));
          }
          break;
        }

        case "reenter": {
          if (ctx.regionName === null) {
            err(s.line, s.col, "reenter is only valid inside a region");
            return false;
          }
          if (s.region !== ctx.regionName) {
            err(s.line, s.col, `reenter targets '${s.region}', but the enclosing region is '${ctx.regionName}'`);
          }
          const info = regions.get(ctx.regionName);
          if (info) checkArgs(s.operands, info.def.params, env, s, `reenter '${info.def.name}'`);
          return false;
        }

        case "fork": {
          const ty = resolve(s.operand, env);
          if (ty !== "unknown" && ty !== "bool") {
            err(s.line, s.col, `fork needs a bool operand, got ${ty}`);
          }
          const arms = s.arms.map((a) => ({ arm: a, env: new Map(env), falls: false }));
          for (const ar of arms) {
            ar.falls = checkBody(ar.arm.body, ar.env, ctx);
          }
          const falling = arms.filter((a) => a.falls);
          if (falling.length === 0) {
            if (idx + 1 < stmts.length) {
              const next = stmts[idx + 1]!;
              err(next.line, next.col, "unreachable statement — every arm of the fork above reenters");
            }
            return false;
          }

          // A name is visible after the fork only when every arm that falls
          // through binds it, with the same type: that is the junction. Names
          // bound in some arms only stay local to those arms.
          const junction = new Map<string, Type>();
          for (const [name, t] of falling[0]!.env) {
            if (!env.has(name)) junction.set(name, t);
          }
          for (const f of falling) {
            for (const name of [...junction.keys()]) {
              const t = f.env.get(name);
              if (t === undefined) {
                junction.delete(name);
                continue;
              }
              const prev = junction.get(name)!;
              if (prev !== t) {
                err(f.arm.line, f.arm.col, `arm '${f.arm.name}' binds '${name}' as ${t}, another arm binds it as ${prev}`);
              }
            }
          }
          for (const [name, t] of junction) env.set(name, t);
          break;
        }
      }
    }
    return true;
  };

  // --- regions -------------------------------------------------------------
  for (const info of regions.values()) {
    const env = new Map<string, Type>();
    for (const p of info.def.params) {
      env.set(p.name, p.type);
    }
    const ctx: Ctx = {
      regionName: info.def.name,
      effects: info.def.effects,
    };
    const falls = checkBody(info.def.body, env, ctx);
    if (!falls) {
      // No path reaches the end of the region, so the result port is never
      // produced. That is a diagnostic at the region, not a code generator
      // surprise: there is no value to return and nothing to fall through to.
      for (const rp of info.def.results) {
        if (!env.has(rp.name)) {
          err(
            info.def.line,
            info.def.col,
            `region '${info.def.name}' never returns (every path reenters), so its result port '${rp.name}' is never bound`,
          );
        }
      }
    } else {
      for (const rp of info.def.results) {
        const t = env.get(rp.name);
        if (t === undefined) {
          err(
            info.def.line,
            info.def.col,
            `region '${info.def.name}' does not bind its result port '${rp.name}' on the path that reaches the end`,
          );
        } else if (t !== rp.type) {
          err(
            info.def.line,
            info.def.col,
            `result port '${rp.name}' is ${rp.type}, but the region binds it as ${t}`,
          );
        }
      }
    }
  }

  // --- graph body ----------------------------------------------------------
  const graphEnv = new Map<string, Type>();
  const graphCtx: Ctx = { regionName: null, effects: prog.effects };
  const graphFalls = checkBody(prog.body, graphEnv, graphCtx);
  if (!graphFalls) {
    err(prog.exit.line, prog.exit.col, "the graph body never reaches !exit — every path reenters");
  }

  const exitType = resolve(prog.exit.operand, graphEnv);
  if (exitType !== "unknown" && exitType !== "status" && !isIntegral(exitType)) {
    err(
      prog.exit.line,
      prog.exit.col,
      `!exit expects a status value (a 'status', or a u8 or u64 exit code), got ${exitType}`,
    );
  }
  if (!prog.effects.has("io")) {
    err(prog.exit.line, prog.exit.col, "!exit requires the 'io' effect, which the graph does not declare");
  }

  if (diags.length > 0) throw new CompileError(file, diags);
  return { regions, regBases, operandTypes, memAccesses, windowPort };
}
