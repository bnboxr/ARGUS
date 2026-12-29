// ARGUS seed compiler — the module object (`.argusm`), stage 4.
//
// `argusc --module uart.argus -o uart.argusm` writes a JSON object holding:
//   * the interface — every name the module gives out, with its kind: a
//     device (span + verified register map), a region (ports + effect row), a
//     window (width + mode) or a buffer (width + count);
//   * the checked body — the declarations and the region bodies, with the
//     types and register bases the checker resolved, so the importer can
//     generate code without re-reading or re-checking the module's source;
//   * the hash of the source the object was built from.
//
// An importer reads this file instead of the module's source. It checks its
// calls against the interface and never re-checks the body. The hash is what
// the stage-8 linker will use to refuse two objects built against different
// interfaces; in stage 4 it also catches a stale object next to a newer source.

import type { CheckResult, MemAccess, MemTarget, RegBase, RegTarget } from "./checker";
import {
  TYPE_NAMES,
  isRegWidth,
  type Arm,
  type BindStmt,
  type BufferDef,
  type CallStmt,
  type DeviceDef,
  type ForkStmt,
  type ImportDecl,
  type ModuleAst,
  type NodeStmt,
  type Operand,
  type Port,
  type ReenterStmt,
  type RegionDef,
  type RegMode,
  type RegisterDef,
  type RegWidth,
  type Stmt,
  type Type,
  type WindowDef,
  type WriteStmt,
} from "./parser";

export const MODULE_FORMAT = "argus-module/1";

/** What an importer needs from a module object to generate the module's code. */
export interface ModuleAnnotations {
  operandTypes: Map<Operand, Type>;
  regBases: Map<Operand, RegTarget>;
  memAccesses: Map<NodeStmt | WriteStmt, MemAccess>;
  regionReturns: Map<string, boolean>;
}

// --- serialisation -----------------------------------------------------------

function serRegister(r: RegisterDef): unknown {
  return {
    name: r.name,
    offset: r.offset.toString(),
    width: r.width,
    mode: r.mode,
    line: r.line,
    col: r.col,
  };
}

function serDevice(d: DeviceDef): unknown {
  return {
    name: d.name,
    address: d.address === null ? null : d.address.toString(),
    span: d.span.toString(),
    registers: d.registers.map(serRegister),
    line: d.line,
    col: d.col,
  };
}

function serWindow(w: WindowDef): unknown {
  return { name: w.name, width: w.width, readOnly: w.readOnly, line: w.line, col: w.col };
}

function serBuffer(b: BufferDef): unknown {
  return { name: b.name, width: b.width, count: b.count.toString(), line: b.line, col: b.col };
}

function serPorts(ports: Port[]): unknown {
  return ports.map((p) => ({ name: p.name, type: p.type, line: p.line, col: p.col }));
}

function serRegBase(b: RegBase): unknown {
  if (b.kind === "address") return { kind: "address", addr: b.addr.toString() };
  if (b.kind === "handle") return { kind: "handle", port: b.port };
  return { kind: "device", device: b.device };
}

function serMem(mem: MemAccess): unknown {
  return {
    target: {
      kind: mem.target.kind,
      name: mem.target.name,
      width: mem.target.width,
      readOnly: mem.target.readOnly,
      bytes: mem.target.bytes === null ? null : mem.target.bytes.toString(),
    },
    indexConst: mem.indexConst === null ? null : mem.indexConst.toString(),
  };
}

function serOperand(o: Operand, checked: CheckResult): unknown {
  const t = checked.operandTypes.get(o) ?? (o.kind === "literal" ? o.type : "unknown");
  if (o.kind === "literal") {
    return { kind: "literal", value: o.value.toString(), type: o.type, line: o.line, col: o.col, t };
  }
  if (o.kind === "ref") {
    return { kind: "ref", name: o.name, line: o.line, col: o.col, t };
  }
  const rt = checked.regBases.get(o);
  return {
    kind: "reg",
    device: o.device,
    register: o.register,
    line: o.line,
    col: o.col,
    regLine: o.regLine,
    regCol: o.regCol,
    t,
    targetDevice: rt ? rt.device : null,
    base: rt ? serRegBase(rt.base) : null,
    reg: rt ? serRegister(rt.reg) : null,
  };
}

function serStmt(s: Stmt, checked: CheckResult): unknown {
  switch (s.kind) {
    case "node": {
      const mem = checked.memAccesses.get(s);
      const out: Record<string, unknown> = {
        kind: "node",
        operands: s.operands.map((o) => serOperand(o, checked)),
        op: s.op,
        target: s.target,
        line: s.line,
        col: s.col,
      };
      if (s.targetType !== undefined) out.targetType = s.targetType;
      if (mem) out.mem = serMem(mem);
      return out;
    }
    case "write": {
      const mem = checked.memAccesses.get(s);
      const out: Record<string, unknown> = {
        kind: "write",
        operands: s.operands.map((o) => serOperand(o, checked)),
        line: s.line,
        col: s.col,
      };
      if (mem) out.mem = serMem(mem);
      return out;
    }
    case "bind":
      return {
        kind: "bind",
        operand: serOperand(s.operand, checked),
        target: s.target,
        line: s.line,
        col: s.col,
      };
    case "call":
      return {
        kind: "call",
        operands: s.operands.map((o) => serOperand(o, checked)),
        region: s.region,
        targets: s.targets,
        line: s.line,
        col: s.col,
      };
    case "reenter":
      return {
        kind: "reenter",
        operands: s.operands.map((o) => serOperand(o, checked)),
        region: s.region,
        line: s.line,
        col: s.col,
      };
    case "fork":
      return {
        kind: "fork",
        operand: serOperand(s.operand, checked),
        armNames: s.armNames,
        arms: s.arms.map((a) => ({
          name: a.name,
          body: a.body.map((x) => serStmt(x, checked)),
          line: a.line,
          col: a.col,
        })),
        line: s.line,
        col: s.col,
      };
  }
}

/** The interface: each given name with its kind, at its declaration's location. */
function serExports(ast: ModuleAst): unknown[] {
  const out: unknown[] = [];
  for (const g of ast.gives?.entries ?? []) {
    const dev = ast.devices.find((d) => d.name === g.name);
    if (dev) {
      out.push({
        name: dev.name,
        kind: "device",
        line: dev.line,
        col: dev.col,
        span: dev.span.toString(),
        registers: dev.registers.map(serRegister),
      });
      continue;
    }
    const reg = ast.regions.find((r) => r.name === g.name);
    if (reg) {
      out.push({
        name: reg.name,
        kind: "region",
        line: reg.line,
        col: reg.col,
        params: serPorts(reg.params),
        results: serPorts(reg.results),
        effects: [...reg.effects],
      });
      continue;
    }
    const w = ast.windows.find((x) => x.name === g.name);
    if (w) {
      out.push({ name: w.name, kind: "window", line: w.line, col: w.col, width: w.width, readOnly: w.readOnly });
      continue;
    }
    const b = ast.buffers.find((x) => x.name === g.name);
    if (b) {
      out.push({ name: b.name, kind: "buffer", line: b.line, col: b.col, width: b.width, count: b.count.toString() });
      continue;
    }
    // A [[gives]] name that is not a declaration is a checker error, so a
    // module that reaches serialisation never gets here.
  }
  return out;
}

export function serializeModule(
  unit: { display: string; ast: ModuleAst },
  checked: CheckResult,
  sourceHash: string,
): string {
  const ast = unit.ast;
  const obj = {
    format: MODULE_FORMAT,
    module: unit.display,
    sourceHash,
    gives: (ast.gives?.entries ?? []).map((e) => ({ name: e.name, line: e.line, col: e.col })),
    exports: serExports(ast),
    imports: ast.imports,
    body: {
      devices: ast.devices.map(serDevice),
      windows: ast.windows.map(serWindow),
      buffers: ast.buffers.map(serBuffer),
      regions: ast.regions.map((r) => ({
        name: r.name,
        params: serPorts(r.params),
        results: serPorts(r.results),
        effects: [...r.effects],
        line: r.line,
        col: r.col,
        returns: checked.regions.get(r.name)?.returns ?? true,
        body: r.body.map((s) => serStmt(s, checked)),
      })),
    },
  };
  return JSON.stringify(obj, null, 2) + "\n";
}

// --- deserialisation ---------------------------------------------------------

function bad(what: string): never {
  throw new Error(what);
}

function num(v: unknown, what: string): number {
  if (typeof v !== "number" || !Number.isFinite(v)) bad(`${what} is not a number`);
  return v;
}

function str(v: unknown, what: string): string {
  if (typeof v !== "string") bad(`${what} is not a string`);
  return v;
}

function big(v: unknown, what: string): bigint {
  if (typeof v !== "string" || !/^-?[0-9]+$/.test(v)) bad(`${what} is not an integer string`);
  return BigInt(v);
}

function bool(v: unknown, what: string): boolean {
  if (typeof v !== "boolean") bad(`${what} is not a boolean`);
  return v;
}

function arr(v: unknown, what: string): unknown[] {
  if (!Array.isArray(v)) bad(`${what} is not an array`);
  return v;
}

function isTypeName(t: unknown): t is Type {
  return typeof t === "string" && (TYPE_NAMES as readonly string[]).includes(t);
}

function isWidth(w: unknown): w is RegWidth {
  return typeof w === "string" && isRegWidth(w);
}

function isMode(m: unknown): m is RegMode {
  return m === "read" || m === "write";
}

function deRegister(j: unknown): RegisterDef {
  const o = j as Record<string, unknown>;
  if (typeof o !== "object" || o === null) bad("register is not an object");
  if (typeof o.name !== "string") bad("register name is not a string");
  if (!isWidth(o.width)) bad(`register '${o.name}' has an unknown width`);
  if (!isMode(o.mode)) bad(`register '${o.name}' has an unknown mode`);
  return {
    name: o.name,
    offset: big(o.offset, `register '${o.name}' offset`),
    width: o.width,
    mode: o.mode,
    line: num(o.line, "register line"),
    col: num(o.col, "register col"),
  };
}

function dePorts(j: unknown, what: string): Port[] {
  return arr(j, what).map((p) => {
    const o = p as Record<string, unknown>;
    if (typeof o !== "object" || o === null) bad(`${what} port is not an object`);
    if (!isTypeName(o.type)) bad(`${what} port '${String(o.name)}' has an unknown type`);
    return {
      name: str(o.name, `${what} port name`),
      type: o.type,
      line: num(o.line, `${what} port line`),
      col: num(o.col, `${what} port col`),
    };
  });
}

function deEffects(j: unknown): Set<string> {
  const out = new Set<string>();
  for (const e of arr(j, "effects")) {
    if (e === "io" || e === "device" || e === "memory") out.add(e);
    else bad(`unknown effect '${String(e)}'`);
  }
  return out;
}

function deImport(j: unknown): ImportDecl {
  const o = j as Record<string, unknown>;
  if (typeof o !== "object" || o === null) bad("import is not an object");
  return {
    path: str(o.path, "import path"),
    line: num(o.line, "import line"),
    col: num(o.col, "import col"),
    pathLine: num(o.pathLine, "import path line"),
    pathCol: num(o.pathCol, "import path col"),
  };
}

/**
 * Rebuild a module from its object. Returns the module AST and the checked
 * annotations the module was compiled with — nothing is re-checked here.
 * Anything malformed throws a plain Error the loader reports at the import
 * line; it never reaches code generation as a surprise.
 */
export function deserializeModule(raw: unknown, display: string): { ast: ModuleAst; annotations: ModuleAnnotations } {
  if (typeof raw !== "object" || raw === null) bad("not a JSON object");
  const o = raw as Record<string, unknown>;
  if (o.format !== MODULE_FORMAT) {
    bad(`unknown format ${JSON.stringify(o.format)} — expected '${MODULE_FORMAT}'`);
  }
  str(o.sourceHash, "sourceHash");

  const annotations: ModuleAnnotations = {
    operandTypes: new Map(),
    regBases: new Map(),
    memAccesses: new Map(),
    regionReturns: new Map(),
  };

  const deBase = (j: unknown): RegBase => {
    const b = j as Record<string, unknown>;
    if (typeof b !== "object" || b === null) bad("register base is not an object");
    if (b.kind === "address") return { kind: "address", addr: big(b.addr, "register base address") };
    if (b.kind === "handle") return { kind: "handle", port: str(b.port, "register base port") };
    if (b.kind === "device") return { kind: "device", device: str(b.device, "register base device") };
    bad("register base has an unknown kind");
  };

  const deMem = (j: unknown): MemAccess => {
    const m = j as Record<string, unknown>;
    const t = m.target as Record<string, unknown>;
    if (typeof t !== "object" || t === null) bad("memory target is not an object");
    if (t.kind !== "window" && t.kind !== "buffer") bad("memory target has an unknown kind");
    if (!isWidth(t.width)) bad(`memory target '${String(t.name)}' has an unknown width`);
    return {
      target: {
        kind: t.kind,
        name: str(t.name, "memory target name"),
        width: t.width,
        readOnly: bool(t.readOnly, "memory target readOnly"),
        bytes: t.bytes === null ? null : big(t.bytes, "memory target bytes"),
      },
      indexConst: m.indexConst === null ? null : big(m.indexConst, "memory index"),
    };
  };

  const deOperand = (j: unknown): Operand => {
    const p = j as Record<string, unknown>;
    if (typeof p !== "object" || p === null) bad("operand is not an object");
    const t = p.t;
    if (!isTypeName(t) && !(typeof t === "string" && t.startsWith("device:")) && t !== "unknown") {
      bad("operand has an unknown type");
    }
    if (p.kind === "literal") {
      const op: Operand = {
        kind: "literal",
        value: big(p.value, "literal value"),
        type: str(p.type, "literal type") as never,
        line: num(p.line, "literal line"),
        col: num(p.col, "literal col"),
      };
      annotations.operandTypes.set(op, t);
      return op;
    }
    if (p.kind === "ref") {
      const op: Operand = {
        kind: "ref",
        name: str(p.name, "operand name"),
        line: num(p.line, "operand line"),
        col: num(p.col, "operand col"),
      };
      annotations.operandTypes.set(op, t);
      return op;
    }
    if (p.kind === "reg") {
      const op: Operand = {
        kind: "reg",
        device: str(p.device, "register device"),
        register: str(p.register, "register name"),
        line: num(p.line, "register operand line"),
        col: num(p.col, "register operand col"),
        regLine: num(p.regLine, "register line"),
        regCol: num(p.regCol, "register col"),
      };
      annotations.operandTypes.set(op, t);
      if (p.base !== null && p.base !== undefined && p.reg !== null && p.reg !== undefined) {
        annotations.regBases.set(op, {
          base: deBase(p.base),
          device: p.targetDevice === null ? op.device : str(p.targetDevice, "register target device"),
          reg: deRegister(p.reg),
        });
      }
      return op;
    }
    bad(`operand has an unknown kind ${JSON.stringify(p.kind)}`);
  };

  const deStmt = (j: unknown): Stmt => {
    const s = j as Record<string, unknown>;
    if (typeof s !== "object" || s === null) bad("statement is not an object");
    const line = num(s.line, "statement line");
    const col = num(s.col, "statement col");
    const operands = (): Operand[] => arr(s.operands, "statement operands").map(deOperand);
    switch (s.kind) {
      case "node": {
        const st: NodeStmt = {
          kind: "node",
          operands: operands(),
          op: str(s.op, "operation"),
          target: str(s.target, "target"),
          line,
          col,
        };
        if (s.targetType !== undefined) st.targetType = str(s.targetType, "target type") as never;
        if (s.mem !== undefined) annotations.memAccesses.set(st, deMem(s.mem));
        return st;
      }
      case "write": {
        const st: WriteStmt = { kind: "write", operands: operands(), line, col };
        if (s.mem !== undefined) annotations.memAccesses.set(st, deMem(s.mem));
        return st;
      }
      case "bind": {
        const st: BindStmt = {
          kind: "bind",
          operand: deOperand(s.operand),
          target: str(s.target, "bind target"),
          line,
          col,
        };
        return st;
      }
      case "call": {
        const st: CallStmt = {
          kind: "call",
          operands: operands(),
          region: str(s.region, "call region"),
          targets: arr(s.targets, "call targets").map((x) => str(x, "call target")),
          line,
          col,
        };
        return st;
      }
      case "reenter": {
        const st: ReenterStmt = {
          kind: "reenter",
          operands: operands(),
          region: str(s.region, "reenter region"),
          line,
          col,
        };
        return st;
      }
      case "fork": {
        const arms: Arm[] = arr(s.arms, "fork arms").map((a) => {
          const arm = a as Record<string, unknown>;
          return {
            name: str(arm.name, "arm name"),
            body: arr(arm.body, "arm body").map(deStmt),
            line: num(arm.line, "arm line"),
            col: num(arm.col, "arm col"),
          };
        });
        const st: ForkStmt = {
          kind: "fork",
          operand: deOperand(s.operand),
          armNames: arr(s.armNames, "fork arm names").map((x) => str(x, "fork arm name")),
          arms,
          line,
          col,
        };
        return st;
      }
      default:
        bad(`statement has an unknown kind ${JSON.stringify(s.kind)}`);
    }
  };

  const body = o.body as Record<string, unknown>;
  if (typeof body !== "object" || body === null) bad("body is not an object");

  const devices: DeviceDef[] = arr(body.devices, "body devices").map((d) => {
    const x = d as Record<string, unknown>;
    if (typeof x !== "object" || x === null) bad("device is not an object");
    return {
      name: str(x.name, "device name"),
      address: x.address === null ? null : big(x.address, "device address"),
      span: big(x.span, "device span"),
      registers: arr(x.registers, "device registers").map(deRegister),
      line: num(x.line, "device line"),
      col: num(x.col, "device col"),
    };
  });

  const windows: WindowDef[] = arr(body.windows, "body windows").map((w) => {
    const x = w as Record<string, unknown>;
    if (!isWidth(x.width)) bad("window width is unknown");
    return {
      name: str(x.name, "window name"),
      width: x.width,
      readOnly: bool(x.readOnly, "window readOnly"),
      line: num(x.line, "window line"),
      col: num(x.col, "window col"),
    };
  });

  const buffers: BufferDef[] = arr(body.buffers, "body buffers").map((b) => {
    const x = b as Record<string, unknown>;
    if (!isWidth(x.width)) bad("buffer width is unknown");
    return {
      name: str(x.name, "buffer name"),
      width: x.width,
      count: big(x.count, "buffer count"),
      line: num(x.line, "buffer line"),
      col: num(x.col, "buffer col"),
    };
  });

  const regions: RegionDef[] = arr(body.regions, "body regions").map((r) => {
    const x = r as Record<string, unknown>;
    const reg: RegionDef = {
      name: str(x.name, "region name"),
      params: dePorts(x.params, "region"),
      results: dePorts(x.results, "region"),
      effects: deEffects(x.effects),
      body: arr(x.body, "region body").map(deStmt),
      line: num(x.line, "region line"),
      col: num(x.col, "region col"),
    };
    annotations.regionReturns.set(reg.name, bool(x.returns, "region returns"));
    return reg;
  });

  const givesEntries = arr(o.gives, "gives").map((g) => {
    const x = g as Record<string, unknown>;
    return {
      name: str(x.name, "gives name"),
      line: num(x.line, "gives line"),
      col: num(x.col, "gives col"),
    };
  });

  const imports = arr(o.imports, "imports").map(deImport);

  const ast: ModuleAst = {
    kind: "module",
    file: display,
    imports,
    gives: { entries: givesEntries, line: 1, col: 1 },
    devices,
    windows,
    buffers,
    regions,
  };

  // The interface is what the importer checks against: each export must match
  // a declaration in the body, and the export's signature wins over the body's.
  const exportNames = new Set<string>();
  for (const e of arr(o.exports, "exports")) {
    const x = e as Record<string, unknown>;
    const name = str(x.name, "export name");
    exportNames.add(name);
    const kind = str(x.kind, "export kind");
    if (kind === "region") {
      const reg = regions.find((r) => r.name === name);
      if (!reg) bad(`exported region '${name}' is not in the module body`);
      reg.params = dePorts(x.params, "exported region");
      reg.results = dePorts(x.results, "exported region");
      reg.effects = deEffects(x.effects);
    } else if (kind === "device") {
      const dev = devices.find((d) => d.name === name);
      if (!dev) bad(`exported device '${name}' is not in the module body`);
      dev.span = big(x.span, `exported device '${name}' span`);
      dev.registers = arr(x.registers, `exported device '${name}' registers`).map(deRegister);
    } else if (kind === "window") {
      const w = windows.find((y) => y.name === name);
      if (!w) bad(`exported window '${name}' is not in the module body`);
      if (!isWidth(x.width)) bad(`exported window '${name}' has an unknown width`);
      w.width = x.width;
      w.readOnly = bool(x.readOnly, `exported window '${name}' readOnly`);
    } else if (kind === "buffer") {
      const b = buffers.find((y) => y.name === name);
      if (!b) bad(`exported buffer '${name}' is not in the module body`);
      if (!isWidth(x.width)) bad(`exported buffer '${name}' has an unknown width`);
      b.width = x.width;
      b.count = big(x.count, `exported buffer '${name}' count`);
    } else {
      bad(`export '${name}' has an unknown kind ${JSON.stringify(kind)}`);
    }
  }
  for (const g of givesEntries) {
    if (!exportNames.has(g.name)) bad(`[[gives]] names '${g.name}', which the interface does not export`);
  }

  return { ast, annotations };
}
