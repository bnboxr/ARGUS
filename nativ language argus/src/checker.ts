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
// Stage 4 (modules, variant 1) adds:
//   * a file is a program or a module; the program's namespace is one space
//     over every file (devices, windows and buffers share it; regions have
//     their own), and a name is only visible in a file that declares it or
//     imports a module that gives it out;
//   * a name declared twice across files is an error at the import line (or at
//     the local declaration made after the import), with a note at the first;
//   * a module region's device handle is the program's entry port: a device
//     touched anywhere in the program must be bound at [[start]], and that is
//     reported at [[start]] with a note at the region;
//   * a module loaded from a `.argusm` is not re-checked: its annotations come
//     from the object, its interface decides what callers see.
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
  GivesEntry,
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
import type { Project, ProjectUnit } from "./modules";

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
 * named in source, the handle of an entry port (stage B), or — for a region in
 * a module — the entry port the *program* binds that device to (stage 4). A
 * `device` base is resolved against the program's entry once the whole project
 * is known.
 */
export type RegBase =
  | { kind: "address"; addr: bigint }
  | { kind: "handle"; port: string }
  | { kind: "device"; device: string };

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
  /** The merged program: the root graph over every unit's declarations. */
  program: Program;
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

type DeclKind = "device" | "window" | "buffer" | "region";

interface DeclRef {
  name: string;
  kind: DeclKind;
  line: number;
  col: number;
  unit: ProjectUnit;
}

function declsOf(unit: ProjectUnit): DeclRef[] {
  const a = unit.ast;
  return [
    ...a.devices.map((d) => ({ name: d.name, kind: "device" as const, line: d.line, col: d.col, unit })),
    ...a.windows.map((w) => ({ name: w.name, kind: "window" as const, line: w.line, col: w.col, unit })),
    ...a.buffers.map((b) => ({ name: b.name, kind: "buffer" as const, line: b.line, col: b.col, unit })),
    ...a.regions.map((r) => ({ name: r.name, kind: "region" as const, line: r.line, col: r.col, unit })),
  ];
}

function collectCallsInto(stmts: Stmt[], from: string, into: { from: string; to: string; line: number; col: number }[]): void {
  for (const s of stmts) {
    if (s.kind === "call") into.push({ from, to: s.region, line: s.line, col: s.col });
    if (s.kind === "fork") for (const a of s.arms) collectCallsInto(a.body, from, into);
  }
}

export function checkProject(project: Project): CheckResult {
  const { root, units, mode } = project;
  const rootAst = root.ast;
  const rootIsProgram = rootAst.kind === "program";

  const diags: Diag[] = [];
  let curFile = root.display;
  const err = (line: number, col: number, message: string) => {
    diags.push({ file: curFile, line, col, message });
  };
  const note = (file: string, line: number, col: number, message: string) => {
    diags.push({ file, line, col, severity: "note", message });
  };
  const errAt = (file: string, line: number, col: number, message: string) => {
    diags.push({ file, line, col, message });
  };

  // --- declarations and [[gives]], per file ---------------------------------
  const declsByUnit = new Map<ProjectUnit, DeclRef[]>();
  for (const u of units) declsByUnit.set(u, declsOf(u));

  const givesByUnit = new Map<ProjectUnit, GivesEntry[]>();
  for (const unit of units) {
    curFile = unit.display;
    const out: GivesEntry[] = [];
    const g = unit.gives;
    if (g) {
      const seen = new Set<string>();
      const decls = declsByUnit.get(unit)!;
      for (const e of g.entries) {
        if (seen.has(e.name)) {
          err(e.line, e.col, `'${e.name}' appears twice in [[gives]]`);
          continue;
        }
        seen.add(e.name);
        if (!decls.some((d) => d.name === e.name)) {
          err(
            e.line,
            e.col,
            `'${e.name}' is not a declaration of this file — [[gives]] names a [[device]], [[region]], [[window]] or [[buffer]] declared here`,
          );
          continue;
        }
        out.push(e);
      }
    }
    givesByUnit.set(unit, out);
  }

  // --- one namespace for the program, and the conflicts ---------------------
  // Devices, windows and buffers share one table; regions have their own. A
  // module's declarations enter the program when the import that loads it is
  // read; the program's own declarations enter after its imports (they stand
  // after them in the file), so a local declaration that collides with an
  // imported name is reported at the local declaration.
  const claimed = new Map<string, DeclRef>();
  const claimedRegions = new Map<string, DeclRef>();
  const skipped = new Set<string>(); // `${unit.display}\0${name}`: a declaration dropped by a conflict
  const conflictReported = new Set<string>();
  const unitKey = (unit: ProjectUnit, name: string) => `${unit.display}\0${name}`;

  const visit = (unit: ProjectUnit, loader: { file: string; line: number; col: number; unit: ProjectUnit } | null): void => {
    const own = declsByUnit.get(unit)!;
    const ownByName = new Map<string, DeclRef>();
    for (const d of own) if (!ownByName.has(d.name)) ownByName.set(d.name, d);
    const imported = new Map<string, DeclRef>();

    for (const imp of unit.imports) {
      const target = imp.unit;
      visit(target, { file: unit.display, line: imp.decl.pathLine, col: imp.decl.pathCol, unit });
      for (const g of givesByUnit.get(target) ?? []) {
        const decl = declsByUnit.get(target)!.find((d) => d.name === g.name)!;
        const mine = ownByName.get(g.name);
        if (mine) {
          errAt(
            unit.display,
            mine.line,
            mine.col,
            `${mine.kind} '${g.name}' is already declared in ${target.display}`,
          );
          note(target.display, decl.line, decl.col, `${decl.kind} '${g.name}' declared here`);
          skipped.add(unitKey(unit, g.name));
          continue;
        }
        const prev = imported.get(g.name);
        if (prev) {
          if (!conflictReported.has(unitKey(unit, g.name))) {
            errAt(
              unit.display,
              imp.decl.pathLine,
              imp.decl.pathCol,
              `${decl.kind} '${g.name}' is already declared in ${prev.unit.display}`,
            );
            note(prev.unit.display, prev.line, prev.col, `${decl.kind} '${g.name}' declared here`);
          }
          continue;
        }
        imported.set(g.name, decl);
      }
    }

    for (const d of own) {
      if (skipped.has(unitKey(unit, d.name))) continue; // already reported at the gives check above
      const table = d.kind === "region" ? claimedRegions : claimed;
      const prev = table.get(d.name);
      if (prev) {
        if (prev.unit === d.unit) continue; // duplicate inside one file: reported by the tables below
        if (loader) {
          errAt(
            loader.file,
            loader.line,
            loader.col,
            `${d.kind} '${d.name}' is already declared in ${prev.unit.display}`,
          );
          note(prev.unit.display, prev.line, prev.col, `${d.kind} '${d.name}' declared here`);
          conflictReported.add(unitKey(loader.unit, d.name));
        } else {
          errAt(
            d.unit.display,
            d.line,
            d.col,
            `${d.kind} '${d.name}' is already declared in ${prev.unit.display}`,
          );
          note(prev.unit.display, prev.line, prev.col, `${d.kind} '${d.name}' declared here`);
        }
        skipped.add(unitKey(d.unit, d.name));
        continue;
      }
      table.set(d.name, d);
    }
  };
  visit(root, null);

  /** What a file can name: its own declarations plus what its imports give. */
  const visibleByUnit = new Map<ProjectUnit, Set<string>>();
  for (const unit of units) {
    const s = new Set<string>();
    for (const d of declsByUnit.get(unit)!) s.add(d.name);
    for (const imp of unit.imports) {
      for (const g of givesByUnit.get(imp.unit) ?? []) s.add(g.name);
    }
    visibleByUnit.set(unit, s);
  }

  // --- device table: binding clause + register map -------------------------
  // The register map's meaning (offset, width, mode) never depends on the
  // address clause. Geometry is checked against `span`; the address is used
  // only when generating an access, never to decide what a register is.
  const devices = new Map<string, DeviceDef>();
  const deviceOwner = new Map<string, ProjectUnit>();
  const registerMaps = new Map<string, Map<string, RegisterDef>>();
  const widthBytes = (w: RegWidth): bigint => BigInt(Number(w.slice(1)) / 8);

  for (const unit of units) {
    curFile = unit.display;
    for (const dev of unit.ast.devices) {
      if (skipped.has(unitKey(unit, dev.name))) continue;
      if (devices.has(dev.name)) {
        if (deviceOwner.get(dev.name) === unit) err(dev.line, dev.col, `duplicate device '${dev.name}'`);
        continue;
      }
      devices.set(dev.name, dev);
      deviceOwner.set(dev.name, unit);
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
  }

  // --- windows and buffers (stage C, variant 1) ----------------------------
  // A window's length comes from the loader (rsi), so it is never a static
  // number; a buffer's length is COUNT*WIDTH, known here. A device, a window
  // and a buffer share one namespace, so a name says which one is meant — now
  // across the whole program.
  const windows = new Map<string, WindowDef>();
  const windowOwner = new Map<string, ProjectUnit>();
  const buffers = new Map<string, BufferDef>();
  const bufferOwner = new Map<string, ProjectUnit>();

  for (const unit of units) {
    curFile = unit.display;
    for (const w of unit.ast.windows) {
      if (skipped.has(unitKey(unit, w.name))) continue;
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
      windowOwner.set(w.name, unit);
    }
  }

  for (const unit of units) {
    curFile = unit.display;
    for (const b of unit.ast.buffers) {
      if (skipped.has(unitKey(unit, b.name))) continue;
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
      bufferOwner.set(b.name, unit);
    }
  }

  // --- entry ports: the device handle or the window the loader passes -------
  // A `[[device]]` block without `at` is a nominal type, and the only value of
  // that type is the entry port that carries the handle. There is no integer
  // that converts to it, so a program that has no port of the type cannot name
  // a register of that device at all. A `[[window]]` is bound the same way:
  // the port names the window, and the loader passes its base in rdi and its
  // length in rsi. With modules, the port type must be a name the program's
  // file can see — its own declaration or one a module gives it.
  const entryPorts = new Map<string, Port>();
  let windowPort: Port | null = null;
  const rootVisible = visibleByUnit.get(root)!;
  curFile = root.display;

  if (rootIsProgram) {
    rootAst.ports.forEach((p, idx) => {
      if (idx > 0) {
        err(
          p.line,
          p.col,
          `the entry has ${rootAst.ports.length} ports — the loader passes one device handle in rdi, so at most one entry port is supported`,
        );
        return;
      }
      const name = deviceNameOf(p.type as DeviceType);
      if (!rootVisible.has(name)) {
        const decl = claimed.get(name);
        if (decl && decl.unit !== root) {
          if (root.imports.some((i) => i.unit === decl.unit)) {
            err(
              p.line,
              p.col,
              `entry port '${p.name}' has type '${name}' — '${name}' is not given out by '${decl.unit.display}'`,
            );
            note(decl.unit.display, decl.line, decl.col, `${decl.kind} '${name}' declared here, but not in [[gives]]`);
          } else {
            const names = [...devices.keys(), ...windows.keys()].filter((n) => rootVisible.has(n));
            err(
              p.line,
              p.col,
              `entry port '${p.name}' has type '${name}' — an entry port takes a device type declared with [[device]]` +
                (names.length > 0 ? `: ${names.join(", ")}` : " (no device is declared)") +
                ", or a window declared with [[window]]",
            );
            note(decl.unit.display, decl.line, decl.col, `${decl.kind} '${name}' declared here`);
          }
        } else {
          const names = [...devices.keys(), ...windows.keys()].filter((n) => rootVisible.has(n));
          err(
            p.line,
            p.col,
            `entry port '${p.name}' has type '${name}' — an entry port takes a device type declared with [[device]]` +
              (names.length > 0 ? `: ${names.join(", ")}` : " (no device is declared)") +
              ", or a window declared with [[window]]",
          );
        }
        return;
      }
      if (windows.has(name)) {
        windowPort = p;
        return;
      }
      if (!devices.has(name)) {
        const names = [...devices.keys(), ...windows.keys()].filter((n) => rootVisible.has(n));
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
  }

  // A window the loader never binds has no base and no length, and the source
  // has no other way to reach one. A window declared by the program is
  // reported at the declaration, as before; a window a module declares is
  // reported at the program's [[start]], because that is where the binding is
  // missing, with a note at the window's declaration.
  if (rootIsProgram) {
    for (const [name, w] of windows) {
      const owner = windowOwner.get(name)!;
      if (windowPort === null || deviceNameOf(windowPort.type as DeviceType) !== w.name) {
        const msg = `window '${w.name}' is never bound to the loader — declare [[start (h : ${w.name})]] so the base arrives in rdi and the length in rsi`;
        if (owner === root) {
          curFile = owner.display;
          err(w.line, w.col, msg);
        } else {
          errAt(root.display, rootAst.startLine, rootAst.startCol, msg);
          note(owner.display, w.line, w.col, `window '${w.name}' declared here`);
        }
      }
    }
  }

  // --- region table --------------------------------------------------------
  const regions = new Map<string, RegionCheck>();
  const regionOwner = new Map<string, ProjectUnit>();
  for (const unit of units) {
    curFile = unit.display;
    for (const def of unit.ast.regions) {
      if (skipped.has(unitKey(unit, def.name))) continue;
      if (regions.has(def.name)) {
        if (regionOwner.get(def.name) === unit) err(def.line, def.col, `duplicate region '${def.name}'`);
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
      const returns = unit.prechecked
        ? (unit.prechecked.regionReturns.get(def.name) ?? fallsThrough(def.body))
        : fallsThrough(def.body);
      regions.set(def.name, { def, returns });
      regionOwner.set(def.name, unit);
    }
  }

  // --- recursion: region calls must be acyclic -----------------------------
  type Edge = { from: string; to: string; line: number; col: number };
  const edges: Edge[] = [];
  for (const unit of units) {
    for (const def of unit.ast.regions) {
      if (regions.get(def.name)?.def === def) collectCallsInto(def.body, def.name, edges);
    }
  }
  if (rootIsProgram) collectCallsInto(rootAst.body, "<graph>", edges);

  const adjacency = new Map<string, Edge[]>();
  for (const e of edges) {
    const list = adjacency.get(e.from) ?? [];
    list.push(e);
    adjacency.set(e.from, list);
  }
  const state = new Map<string, "visiting" | "done">();
  const stack: string[] = [];
  const visitRegion = (node: string): void => {
    state.set(node, "visiting");
    stack.push(node);
    for (const e of adjacency.get(node) ?? []) {
      const s = state.get(e.to);
      if (s === "visiting") {
        const at = stack.indexOf(e.to);
        const cycle = [...stack.slice(at >= 0 ? at : 0), e.to].join(" -> ");
        const owner = regionOwner.get(e.from);
        curFile = owner ? owner.display : root.display;
        err(e.line, e.col, `call to '${e.to}' closes a recursion cycle (${cycle}) — region calls must not recurse; use reenter for loops`);
        continue;
      }
      if (s === undefined) visitRegion(e.to);
    }
    stack.pop();
    state.set(node, "done");
  };
  for (const name of regions.keys()) {
    if (state.get(name) === undefined) visitRegion(name);
  }

  // --- bodies --------------------------------------------------------------
  // The annotations a module object carries are what its body was checked
  // with: the importer does not re-check it, it generates code from these.
  const operandTypes = new Map<Operand, Type>();
  const regBases = new Map<RegOperand, RegTarget>();
  const memAccesses = new Map<NodeStmt | WriteStmt, MemAccess>();
  for (const unit of units) {
    if (!unit.prechecked) continue;
    for (const [k, v] of unit.prechecked.operandTypes) operandTypes.set(k, v);
    for (const [k, v] of unit.prechecked.regBases) regBases.set(k, v);
    for (const [k, v] of unit.prechecked.memAccesses) memAccesses.set(k, v);
  }
  const regLookups = new Map<RegOperand, RegisterDef | null>();

  let currentUnit: ProjectUnit = root;

  /** The entry port that carries a handle of device `name`, if the program has one. */
  const handleFor = (name: string): Port | undefined => {
    for (const p of entryPorts.values()) {
      if (deviceNameOf(p.type as DeviceType) === name) return p;
    }
    return undefined;
  };

  /**
   * A name that exists somewhere in the program but is not visible in the
   * current file: a module declares it and this file imports that module (so
   * it was left out of [[gives]]), or no import reaches it at all. Returns
   * true when it reported the name.
   */
  const reportNotVisible = (name: string, kindWord: string, at: { line: number; col: number }): boolean => {
    const decl = claimed.get(name) ?? claimedRegions.get(name);
    if (!decl || decl.unit === currentUnit) return false;
    if (currentUnit.imports.some((i) => i.unit === decl.unit)) {
      err(at.line, at.col, `'${name}' is not given out by '${decl.unit.display}' — add it to that module's [[gives]]`);
      note(decl.unit.display, decl.line, decl.col, `${decl.kind} '${name}' declared here, but not in [[gives]]`);
    } else {
      err(at.line, at.col, `unknown ${kindWord} '${name}' — '${name}' is declared in '${decl.unit.display}', which this file does not import`);
      note(decl.unit.display, decl.line, decl.col, `${decl.kind} '${name}' declared here`);
    }
    return true;
  };

  /**
   * Resolve `x.register`, reporting unknown device/register at its location.
   * `x` is either an entry port (its type names the device) or a device name.
   * The base address is decided here too: a port prefix uses that handle, a
   * device prefix uses its `at` clause when it has one, and otherwise the only
   * handle of that device type the program has. A region in a module whose
   * device the program does not bind records a `device` base: the whole
   * project decides it, and an unbound device is reported at the [[start]].
   */
  const regOf = (o: RegOperand): RegisterDef | null => {
    if (regLookups.has(o)) return regLookups.get(o)!;
    let found: RegisterDef | null = null;
    const unit = currentUnit;
    const vis = visibleByUnit.get(unit)!;
    const port = entryPorts.get(o.device);
    const devName = port ? deviceNameOf(port.type as DeviceType) : o.device;

    if (!port && !vis.has(devName)) {
      const decl = claimed.get(devName);
      if (decl && decl.unit !== unit) {
        if (unit.imports.some((i) => i.unit === decl.unit)) {
          err(o.line, o.col, `'${o.device}' is not given out by '${decl.unit.display}' — add it to that module's [[gives]]`);
          note(decl.unit.display, decl.line, decl.col, `device '${o.device}' declared here, but not in [[gives]]`);
        } else {
          err(o.line, o.col, `unknown device '${o.device}' — '${o.device}' is declared in '${decl.unit.display}', which this file does not import`);
          note(decl.unit.display, decl.line, decl.col, `device '${o.device}' declared here`);
        }
      } else {
        const names = [...devices.keys()].filter((n) => vis.has(n));
        err(
          o.line,
          o.col,
          names.length > 0
            ? `unknown device '${o.device}' — declared devices: ${names.join(", ")}`
            : `unknown device '${o.device}' — no device is declared`,
        );
      }
      regLookups.set(o, null);
      return null;
    }

    const dev = devices.get(devName);
    if (!dev) {
      if (!port) {
        const names = [...devices.keys()].filter((n) => vis.has(n));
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
        // clause, else the handle of that device type — and if the program has
        // none, the register cannot be named at all. In the program's own
        // regions that is an error here; in a module's region it is decided
        // once the whole project is known, and reported at the [[start]].
        const handle = port ?? (dev.address === null ? handleFor(devName) : undefined);
        if (handle) {
          regBases.set(o, { base: { kind: "handle", port: handle.name }, device: devName, reg });
        } else if (dev.address !== null) {
          regBases.set(o, { base: { kind: "address", addr: dev.address }, device: devName, reg });
        } else if (rootIsProgram && unit === root) {
          err(
            o.line,
            o.col,
            `cannot name register '${o.device}.${o.register}': device '${devName}' has no 'at' address and the graph has no entry port of type '${devName}' — the handle comes from the loader as [[start (h : ${devName})]]`,
          );
        } else {
          regBases.set(o, { base: { kind: "device", device: devName }, device: devName, reg });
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
      const vis = visibleByUnit.get(currentUnit)!;
      if (bound === undefined) {
        if (vis.has(o.name) && windows.has(o.name)) {
          // A window is not a value: it is reached by index, at an access.
          err(o.line, o.col, `a window is not a value — access it as '${o.name}, <index>'`);
          t = "unknown";
        } else if (vis.has(o.name) && buffers.has(o.name)) {
          err(o.line, o.col, `a buffer is not a value — access it as '${o.name}, <index>'`);
          t = "unknown";
        } else if (entryPorts.has(o.name)) {
          // A handle is not a value: it can only be the prefix of a register.
          err(
            o.line,
            o.col,
            `'${o.name}' is a device handle, not a value — access its registers as '${o.name}.<register>'`,
          );
          t = "unknown";
        } else if (windowPort !== null && windowPort.name === o.name) {
          const w = windows.get(deviceNameOf(windowPort.type as DeviceType));
          err(
            o.line,
            o.col,
            `'${o.name}' carries the handle of window '${w ? w.name : o.name}', not a value — access the window as '${w ? w.name : o.name}, <index>'`,
          );
          t = "unknown";
        } else if (!vis.has(o.name)) {
          if (!reportNotVisible(o.name, "name", o)) {
            err(o.line, o.col, `unknown name '${o.name}' — a value must be defined earlier in this region`);
          }
          t = "unknown";
        } else {
          err(o.line, o.col, `unknown name '${o.name}' — a value must be defined earlier in this region`);
          t = "unknown";
        }
      } else {
        t = bound;
      }
    }
    operandTypes.set(o, t);
    return t;
  };

  const bind = (name: string, ty: Type, at: { line: number; col: number }, env: Map<string, Type>) => {
    const vis = visibleByUnit.get(currentUnit)!;
    if (vis.has(name) && (windows.has(name) || buffers.has(name))) {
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
  const memTargetOf = (o: Operand): MemTarget | null => {
    if (o.kind !== "ref") return null;
    const vis = visibleByUnit.get(currentUnit)!;
    if (!vis.has(o.name)) return null;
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
      if (reportNotVisible(o.name, "name", o)) return null;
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
    noteAt: { file: string; line: number; col: number; message: string } | null = null,
  ) => {
    const complain = (line: number, col: number, message: string) => {
      err(line, col, message);
      if (noteAt) note(noteAt.file, noteAt.line, noteAt.col, noteAt.message);
    };
    if (operands.length !== ports.length) {
      complain(at.line, at.col, `${what} takes ${ports.length} argument(s), got ${operands.length}`);
      return;
    }
    for (let i = 0; i < ports.length; i += 1) {
      const o = operands[i]!;
      const got = resolve(o, env);
      if (got !== "unknown" && got !== ports[i]!.type) {
        complain(o.line, o.col, `${what} parameter '${ports[i]!.name}' is ${ports[i]!.type}, got ${got}`);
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
          const vis = visibleByUnit.get(currentUnit)!;
          const owner = regionOwner.get(s.region);
          const visible = !!info && (owner === currentUnit || vis.has(s.region));
          if (!info || !visible) {
            if (!reportNotVisible(s.region, "region", s)) {
              err(s.line, s.col, `unknown region '${s.region}'`);
            }
            break;
          }
          const importedNote =
            owner && owner !== currentUnit
              ? { file: owner.display, line: info.def.line, col: info.def.col, message: `region '${s.region}' declared here` }
              : null;
          checkArgs(s.operands, info.def.params, env, s, `region '${s.region}'`, importedNote);
          const caller = ctx.regionName === null ? "the graph" : `region '${ctx.regionName}'`;
          for (const e of info.def.effects) {
            if (!ctx.effects.has(e)) {
              err(s.line, s.col, `region '${s.region}' requires effect '${e}', which ${caller} does not declare`);
              if (importedNote) note(importedNote.file, importedNote.line, importedNote.col, importedNote.message);
            }
          }
          if (!info.returns) {
            err(s.line, s.col, `region '${s.region}' never returns (every path reenters), so it cannot be called`);
          }
          if (s.targets.length !== info.def.results.length) {
            err(s.line, s.col, `region '${s.region}' returns ${info.def.results.length} result(s), but ${s.targets.length} name(s) were given`);
            if (importedNote) note(importedNote.file, importedNote.line, importedNote.col, importedNote.message);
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

  // --- regions and the graph body ------------------------------------------
  // The root file first (its regions, then its graph), then every module in
  // import order: the order diagnostics come out in is the file order.
  for (const unit of units) {
    currentUnit = unit;
    curFile = unit.display;
    if (!unit.prechecked) {
      for (const def of unit.ast.regions) {
        const info = regions.get(def.name);
        if (!info || info.def !== def) continue;
        const env = new Map<string, Type>();
        for (const p of def.params) {
          env.set(p.name, p.type);
        }
        const ctx: Ctx = {
          regionName: def.name,
          effects: def.effects,
        };
        const falls = checkBody(def.body, env, ctx);
        if (!falls) {
          // No path reaches the end of the region, so the result port is never
          // produced. That is a diagnostic at the region, not a code generator
          // surprise: there is no value to return and nothing to fall through to.
          for (const rp of def.results) {
            if (!env.has(rp.name)) {
              err(
                def.line,
                def.col,
                `region '${def.name}' never returns (every path reenters), so its result port '${rp.name}' is never bound`,
              );
            }
          }
        } else {
          for (const rp of def.results) {
            const t = env.get(rp.name);
            if (t === undefined) {
              err(
                def.line,
                def.col,
                `region '${def.name}' does not bind its result port '${rp.name}' on the path that reaches the end`,
              );
            } else if (t !== rp.type) {
              err(
                def.line,
                def.col,
                `result port '${rp.name}' is ${rp.type}, but the region binds it as ${t}`,
              );
            }
          }
        }
      }
    }

    if (unit === root && rootIsProgram) {
      const graphEnv = new Map<string, Type>();
      const graphCtx: Ctx = { regionName: null, effects: rootAst.effects };
      const graphFalls = checkBody(rootAst.body, graphEnv, graphCtx);
      if (!graphFalls) {
        err(rootAst.exit.line, rootAst.exit.col, "the graph body never reaches !exit — every path reenters");
      }

      const exitType = resolve(rootAst.exit.operand, graphEnv);
      if (exitType !== "unknown" && exitType !== "status" && !isIntegral(exitType)) {
        err(
          rootAst.exit.line,
          rootAst.exit.col,
          `!exit expects a status value (a 'status', or a u8 or u64 exit code), got ${exitType}`,
        );
      }
      if (!rootAst.effects.has("io")) {
        err(rootAst.exit.line, rootAst.exit.col, "!exit requires the 'io' effect, which the graph does not declare");
      }
    }
  }

  // --- the entry binds every device a module region touches -----------------
  // Rule 8 of the module surface: a device whose registers are touched
  // anywhere in the program — including inside a module's region — must be
  // bound at the program's entry. A module's region is checked with the whole
  // program in hand, so the binding is decided here, once.
  if (mode === "program" && rootIsProgram) {
    const reported = new Set<string>();
    const walk = (stmts: Stmt[], def: RegionDef, unit: ProjectUnit): void => {
      for (const s of stmts) {
        const ops: Operand[] = [];
        if (s.kind === "node" || s.kind === "call" || s.kind === "reenter" || s.kind === "write") {
          ops.push(...s.operands);
        } else if (s.kind === "bind") {
          ops.push(s.operand);
        } else if (s.kind === "fork") {
          ops.push(s.operand);
          for (const a of s.arms) walk(a.body, def, unit);
        }
        for (const o of ops) {
          if (o.kind !== "reg") continue;
          const rt = regBases.get(o);
          if (!rt) continue;
          if (unit === root && !unit.prechecked) continue; // the program's own regions were decided at the use
          const handle = handleFor(rt.device);
          if (handle) {
            if (rt.base.kind !== "handle") rt.base = { kind: "handle", port: handle.name };
            continue;
          }
          if (rt.base.kind === "address") continue;
          const d = devices.get(rt.device);
          if (d && d.address !== null) {
            rt.base = { kind: "address", addr: d.address };
            continue;
          }
          const key = `${unit.display}\0${def.name}\0${rt.device}`;
          if (reported.has(key)) continue;
          reported.add(key);
          const where = unit === root ? "" : ` in ${unit.display}`;
          errAt(
            root.display,
            rootAst.startLine,
            rootAst.startCol,
            `region '${def.name}'${where} accesses device '${rt.device}', but the entry does not bind it — declare [[start (h : ${rt.device})]]`,
          );
          note(unit.display, def.line, def.col, `region '${def.name}' declared here`);
        }
      }
    };
    for (const unit of units) {
      for (const def of unit.ast.regions) {
        if (regions.get(def.name)?.def !== def) continue;
        walk(def.body, def, unit);
      }
    }
  }

  if (diags.length > 0) {
    // The order is fixed: the root file first, then the imported files in the
    // order their import line first appears, then the line, then the column.
    // A note stays with the error it belongs to.
    const fileRank = (f: string): number => {
      const i = units.findIndex((u) => u.display === f);
      return i < 0 ? units.length : i;
    };
    const blocks: Diag[][] = [];
    for (const d of diags) {
      if ((d.severity ?? "error") === "note" && blocks.length > 0) {
        blocks[blocks.length - 1]!.push(d);
      } else {
        blocks.push([d]);
      }
    }
    blocks.sort((a, b) => {
      const fa = a[0]!.file ?? root.display;
      const fb = b[0]!.file ?? root.display;
      const ra = fileRank(fa);
      const rb = fileRank(fb);
      if (ra !== rb) return ra - rb;
      if (a[0]!.line !== b[0]!.line) return a[0]!.line - b[0]!.line;
      return a[0]!.col - b[0]!.col;
    });
    throw new CompileError(root.display, blocks.flat());
  }

  const program: Program = {
    kind: "program",
    file: root.display,
    startLine: rootIsProgram ? rootAst.startLine : 1,
    startCol: rootIsProgram ? rootAst.startCol : 1,
    imports: [],
    gives: null,
    effects: rootIsProgram ? rootAst.effects : new Set<string>(["io"]),
    hasEffectsDecl: rootIsProgram ? rootAst.hasEffectsDecl : false,
    ports: rootIsProgram ? rootAst.ports : [],
    devices: [...devices.values()],
    windows: [...windows.values()],
    buffers: [...buffers.values()],
    regions: [...regions.values()].map((r) => r.def),
    body: rootIsProgram ? rootAst.body : [],
    exit: rootIsProgram
      ? rootAst.exit
      : { operand: { kind: "literal", value: 0n, type: "u8", line: 1, col: 1 }, line: 1, col: 1 },
  };

  return { program, regions, regBases, operandTypes, memAccesses, windowPort };
}
