// ARGUS seed compiler — parser.
//
// Surface (Variant A of SYNTAX-PROPOSAL.md), all of it inside
// [[start]] … [[end]]:
//
//   program     = "[[start]]", newline, [effectsRow], { region }, body, "[[end]]" ;
//   effectsRow  = "[[effects", effect, { ",", effect }, "]]", newline ;
//   region      = "[[region", ident, ":", ports, "->", ports, "!", effect,
//                 "]]", newline, body, "[[end]]", newline ;
//   ports       = "(", [ ident, ":", type, { ",", ident, ":", type } ], ")" ;
//   body        = { stmt }, [ exit ], newline ;
//   stmt        = node | call | fork | reenter ;
//   node        = operands, ">>", operation, ">>", ident ;
//   call        = operands, ">>", regionName, [ ">>", ident, { ",", ident } ] ;
//   fork        = operand, ">>", "fork", ">>", ident, ",", ident, newline,
//                 "[[", ident, "]]", newline, body, "[[end]]", newline,
//                 "[[", ident, "]]", newline, body, "[[end]]", newline ;
//   reenter     = operands, ">>", "reenter", ident ;
//   exit        = operand, ">>", "!exit" ;
//
// The §2 seed surface is a strict subset of this grammar: a program with no
// regions, forks or reenters parses exactly as before.

import { CompileError } from "./diagnostics";
import type { Token } from "./lexer";
import {
  INT_TYPES,
  TYPE_NAMES,
  deviceType,
  fitsIn,
  isIntType,
  minOf,
  maxOf,
  type IntType,
  type Type,
} from "./types";

export type { IntType, Type };
export { INT_TYPES, TYPE_NAMES, isIntType };

export const OPERATIONS = [
  "bind",
  "add!",
  "sub!",
  "mul!",
  "div!",
  "xor",
  "and",
  "or",
  "shl",
  "shr",
  "eq",
  "lt",
  "le",
  "gt",
  "ge",
  "zext",
  "sext",
  "trunc!",
  "status",
  "read",
  "length",
] as const;

/** Operations that name their target type in the source: `x >> zext u16 >> y`. */
export const CONVERSIONS = new Set(["zext", "sext", "trunc!"]);

/** Compiler limits, so hostile input cannot exhaust the host stack or memory. */
const MAX_DEPTH = 256;
const MAX_REGIONS = 1024;
const MAX_DEVICES = 256;
const MAX_REGISTERS = 256;

/** Words that can never name a region, an arm or a value. */
const RESERVED = new Set<string>([
  "fork",
  "reenter",
  "region",
  "effects",
  "start",
  "end",
  "device",
  "register",
  "window",
  "buffer",
  "memory",
  "write",
  "gives",
  "takes",
  ...OPERATIONS,
  ...INT_TYPES,
  "bool",
  "status",
]);

export interface LiteralOperand {
  kind: "literal";
  value: bigint;
  type: IntType;
  line: number;
  col: number;
}

export interface RefOperand {
  kind: "ref";
  name: string;
  line: number;
  col: number;
}

/**
 * `uart.status`: a device register, not a value. It is only legal as the
 * operand of `read` or the target of `write`, and it is the only way to reach
 * a device — no integer converts to an address.
 */
export interface RegOperand {
  kind: "reg";
  device: string;
  register: string;
  line: number;
  col: number;
  regLine: number;
  regCol: number;
}

export type Operand = LiteralOperand | RefOperand | RegOperand;

export interface NodeStmt {
  kind: "node";
  operands: Operand[];
  op: string;
  /** Target type, named in the source for zext / sext / trunc!. */
  targetType?: IntType;
  target: string;
  line: number;
  col: number;
}

/** `value >> name`: the value becomes the name (how an arm binds a port). */
export interface BindStmt {
  kind: "bind";
  operand: Operand;
  target: string;
  line: number;
  col: number;
}

export interface CallStmt {
  kind: "call";
  operands: Operand[];
  region: string;
  targets: string[];
  line: number;
  col: number;
}

export interface ReenterStmt {
  kind: "reenter";
  operands: Operand[];
  region: string;
  line: number;
  col: number;
}

/** `uart.data, byte >> write`: one device access, no result. */
export interface WriteStmt {
  kind: "write";
  operands: Operand[];
  line: number;
  col: number;
}

export interface ForkStmt {
  kind: "fork";
  operand: Operand;
  armNames: string[];
  arms: Arm[];
  line: number;
  col: number;
}

export interface Arm {
  name: string;
  body: Stmt[];
  line: number;
  col: number;
}

export type Stmt = NodeStmt | BindStmt | CallStmt | ReenterStmt | ForkStmt | WriteStmt;

/** The register map is frozen: its meaning never depends on the device address. */
export type RegWidth = "u8" | "u16" | "u32" | "u64";
export type RegMode = "read" | "write";

export interface RegisterDef {
  name: string;
  offset: bigint;
  width: RegWidth;
  mode: RegMode;
  line: number;
  col: number;
}

/**
 * A device block: the binding clause (`at ADDR:u64, span N:u64`) is kept apart
 * from the register map. Stage B drops only the `at` clause; the `[[register]]`
 * lines stay byte-for-byte the same in A, B and C.
 *
 * `address` is the stage A binding from source. It is null when the block has
 * no `at` clause: the device is then a nominal type whose handle must arrive
 * as an entry port (`[[start (h : NAME)]]`), never as an integer.
 */
export interface DeviceDef {
  name: string;
  address: bigint | null;
  span: bigint;
  registers: RegisterDef[];
  line: number;
  col: number;
}

/**
 * A memory window (stage C, variant 1): `[[window win : u8]]` or
 * `[[window win : u8, read]]`. Its base arrives in rdi and its length in rsi
 * from the loader — the length is never a value in the source, so no static
 * check can stand in for the run-time check. `WIDTH` is the element width.
 */
export interface WindowDef {
  name: string;
  width: RegWidth;
  readOnly: boolean;
  line: number;
  col: number;
}

/**
 * A buffer of the program: `[[buffer scratch : u8, 32:u64]]` — COUNT elements
 * of WIDTH, static length COUNT*WIDTH bytes, zero before the program starts.
 */
export interface BufferDef {
  name: string;
  width: RegWidth;
  count: bigint;
  line: number;
  col: number;
}

/** `u8`, `u16`, `u32` or `u64`: the element width of a window, a buffer or a register. */
export function isRegWidth(s: string): s is RegWidth {
  return s === "u8" || s === "u16" || s === "u32" || s === "u64";
}

export interface Port {
  name: string;
  type: Type;
  line: number;
  col: number;
}

export interface RegionDef {
  name: string;
  params: Port[];
  results: Port[];
  effects: Set<string>;
  body: Stmt[];
  line: number;
  col: number;
}

export interface ExitStmt {
  operand: Operand;
  line: number;
  col: number;
}

/**
 * `[[takes "uart.argus"]]` — stage 4, variant 1: the importer names a file and
 * receives every name that file gives out. The path is relative to the
 * importing file's directory.
 */
export interface ImportDecl {
  path: string;
  /** Location of the [[takes tag. */
  line: number;
  col: number;
  /** Location of the quoted path — where an import is reported. */
  pathLine: number;
  pathCol: number;
}

/** `[[gives uart, send, wait_ready]]` — the names a module gives out. */
export interface GivesEntry {
  name: string;
  line: number;
  col: number;
}

export interface GivesDecl {
  entries: GivesEntry[];
  line: number;
  col: number;
}

/** Header lines: imports, the gives list, and whether the file is a program. */
export interface FileHeader {
  imports: ImportDecl[];
  gives: GivesDecl | null;
  /** True when the first line after the header is `[[start]]` / `[[start (…)]]. */
  startsProgram: boolean;
}

export interface Program {
  kind: "program";
  file: string;
  startLine: number;
  startCol: number;
  imports: ImportDecl[];
  /** A program cannot be imported, so it never has a [[gives]] list. */
  gives: null;
  /** Effect row of the graph. Absent row defaults to {io} (harness profile). */
  effects: Set<string>;
  hasEffectsDecl: boolean;
  /** Entry ports of the graph: `[[start (dev : uart)]]`. Empty for `[[start]]`. */
  ports: Port[];
  devices: DeviceDef[];
  windows: WindowDef[];
  buffers: BufferDef[];
  regions: RegionDef[];
  body: Stmt[];
  exit: ExitStmt;
}

/**
 * A module (stage 4): declarations only. It has no [[start]], no graph body
 * and no [[end]] of its own, so it has no !exit and no graph effect row. Each
 * region carries its own effect annotation as before.
 */
export interface ModuleAst {
  kind: "module";
  file: string;
  imports: ImportDecl[];
  gives: GivesDecl | null;
  devices: DeviceDef[];
  windows: WindowDef[];
  buffers: BufferDef[];
  regions: RegionDef[];
}

export type UnitAst = Program | ModuleAst;

// --- token lines ------------------------------------------------------------

function splitLines(tokens: Token[]): Token[][] {
  const lines: Token[][] = [];
  let cur: Token[] = [];
  for (const t of tokens) {
    if (t.kind === "newline" || t.kind === "eof") {
      if (cur.length > 0) lines.push(cur);
      cur = [];
      continue;
    }
    cur.push(t);
  }
  if (cur.length > 0) lines.push(cur);
  return lines;
}

/** Best-effort pre-scan of region headers: name -> number of result ports. */
function prescanRegions(lines: Token[][]): Map<string, number> {
  const out = new Map<string, number>();
  for (const line of lines) {
    const tag = line[0];
    if (!tag || tag.kind !== "tagopen" || tag.text !== "region") continue;
    const name = line[1];
    if (!name || name.kind !== "ident") continue;
    const arrow = line.findIndex((t) => t.kind === "arrow");
    let results = 0;
    if (arrow >= 0 && line[arrow + 1]?.kind === "lparen") {
      let j = arrow + 2;
      while (j < line.length && line[j]!.kind !== "rparen") {
        if (line[j]!.kind === "ident" && line[j + 1]?.kind === "colon") results += 1;
        j += 1;
      }
    }
    out.set(name.text, results);
  }
  return out;
}

// --- line reader ------------------------------------------------------------

class LineReader {
  i = 0;
  constructor(
    readonly toks: Token[],
    readonly file: string,
  ) {}

  peek(): Token | undefined {
    return this.toks[this.i];
  }

  next(): Token | undefined {
    return this.toks[this.i++];
  }

  fail(message: string, tok?: Token): never {
    const t = tok ?? this.toks[Math.min(this.i, this.toks.length - 1)] ?? this.toks[0];
    throw new CompileError(this.file, [
      { line: t?.line ?? 1, col: t?.col ?? 1, message },
    ]);
  }

  expect(kind: Token["kind"], message: string): Token {
    const t = this.next();
    if (!t || t.kind !== kind) this.fail(message, t);
    return t;
  }

  endOfLine(): void {
    const t = this.peek();
    if (t) this.fail(`unexpected '${t.text}' at the end of the line`);
  }
}

function parseOperand(r: LineReader): Operand {
  const t = r.next();
  if (!t) r.fail("expected an operand");

  if (t.kind === "number") {
    const colon = r.next();
    if (!colon || colon.kind !== "colon") {
      r.fail("a literal needs a type annotation, e.g. 42:u64", colon ?? t);
    }
    const ty = r.next();
    if (!ty || ty.kind !== "ident" || !isIntType(ty.text)) {
      r.fail(`expected an integer type after ':' (${INT_TYPES.join(", ")})`, ty ?? colon);
    }
    const value = BigInt(t.text);
    if (!fitsIn(value, ty.text)) {
      r.fail(
        `literal ${t.text} does not fit in ${ty.text} (range ${minOf(ty.text)}..${maxOf(ty.text)})`,
        t,
      );
    }
    return { kind: "literal", value, type: ty.text, line: t.line, col: t.col };
  }

  if (t.kind === "ident") {
    const after = r.peek();
    if (after && after.kind === "dot") {
      r.next();
      const regTok = r.expect("ident", `expected a register name after '${t.text}.'`);
      return {
        kind: "reg",
        device: t.text,
        register: regTok.text,
        line: t.line,
        col: t.col,
        regLine: regTok.line,
        regCol: regTok.col,
      };
    }
    if (after && after.kind === "colon") {
      r.fail("a reference takes no type annotation — write the name alone", after);
    }
    return { kind: "ref", name: t.text, line: t.line, col: t.col };
  }

  r.fail(`expected an operand, found '${t.text}'`, t);
}

function parseOperandList(r: LineReader): Operand[] {
  const operands: Operand[] = [parseOperand(r)];
  while (r.peek()?.kind === "comma") {
    r.next();
    operands.push(parseOperand(r));
  }
  return operands;
}

// --- parser -----------------------------------------------------------------

class Parser {
  i = 0;
  depth = 0;
  readonly regionResults: Map<string, number>;
  imports: ImportDecl[] = [];
  gives: GivesDecl | null = null;

  constructor(
    readonly lines: Token[][],
    readonly file: string,
    /** Region names that come from imported modules: `x >> name >> y` is a call. */
    readonly externalRegions: Set<string> = new Set(),
  ) {
    this.regionResults = prescanRegions(lines);
  }

  fail(tok: { line: number; col: number } | undefined, message: string): never {
    const t = tok ?? this.lines[this.lines.length - 1]?.[0];
    throw new CompileError(this.file, [{ line: t?.line ?? 1, col: t?.col ?? 1, message }]);
  }

  /**
   * The header: `[[takes "path"]]` lines and, in a module, one `[[gives …]]`.
   * Both stand before any declaration or `[[start]]`. Leaves `this.i` on the
   * first line after the header.
   */
  parseHeaderLines(): void {
    for (;;) {
      const line = this.lines[this.i];
      if (!line || line[0]!.kind !== "tagopen") break;
      const word = line[0]!.text;
      if (word === "takes") {
        this.imports.push(this.parseTakesLine(line));
        this.i += 1;
        continue;
      }
      if (word === "gives") {
        if (this.gives !== null) {
          this.fail(line[0], "[[gives]] is declared once per module — a second [[gives]] line is a duplicate");
        }
        this.gives = this.parseGivesLine(line);
        this.i += 1;
        continue;
      }
      break;
    }
  }

  /** `[[takes "uart.argus"]]` — one quoted path, relative to this file. */
  parseTakesLine(line: Token[]): ImportDecl {
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[takes");
    if (tag.text !== "takes") this.fail(tag, "expected [[takes");
    const pathTok = r.next();
    if (!pathTok || pathTok.kind !== "string") {
      this.fail(pathTok ?? tag, `[[takes]] needs a quoted path, e.g. [[takes "uart.argus"]]`);
    }
    if (pathTok.text === "") {
      this.fail(pathTok, "[[takes]] needs a non-empty path");
    }
    if (r.peek()?.kind !== "tagclose") {
      this.fail(r.peek() ?? pathTok, `[[takes]] takes exactly one path, e.g. [[takes "uart.argus"]]`);
    }
    r.expect("tagclose", "expected ']]' to close [[takes");
    r.endOfLine();
    return {
      path: pathTok.text,
      line: tag.line,
      col: tag.col,
      pathLine: pathTok.line,
      // The column of the path text itself, one past the opening quote:
      // `[[takes "uart.argus"]]` reports at column 10.
      pathCol: pathTok.col + 1,
    };
  }

  /** `[[gives uart, send, wait_ready]]` — the declarations a module gives out. */
  parseGivesLine(line: Token[]): GivesDecl {
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[gives");
    if (tag.text !== "gives") this.fail(tag, "expected [[gives");
    const entries: GivesEntry[] = [];
    if (r.peek()?.kind === "tagclose") {
      this.fail(tag, "[[gives]] names at least one declaration, e.g. [[gives uart, send]]");
    }
    for (;;) {
      const nameTok = r.expect("ident", "expected a declaration name in [[gives ...]]");
      this.checkName(nameTok, "a [[gives]] name");
      entries.push({ name: nameTok.text, line: nameTok.line, col: nameTok.col });
      if (r.peek()?.kind === "comma") {
        r.next();
        continue;
      }
      break;
    }
    r.expect("tagclose", "expected ']]' to close [[gives");
    r.endOfLine();
    return { entries, line: tag.line, col: tag.col };
  }

  /**
   * A file is a program (it has `[[start]]`) or a module (declarations only:
   * `[[device]]`, `[[window]]`, `[[buffer]]`, `[[region]]`).
   */
  parseUnit(): UnitAst {
    this.parseHeaderLines();
    const first = this.lines[this.i];
    if (!first) {
      if (this.imports.length === 0 && this.gives === null) {
        this.fail(undefined, "a program starts with [[start]]");
      }
      // A module with only header lines: it declares nothing and gives nothing.
      return {
        kind: "module",
        file: this.file,
        imports: this.imports,
        gives: this.gives,
        devices: [],
        windows: [],
        buffers: [],
        regions: [],
      };
    }

    const tag = first[0]!;
    const isStart =
      tag.kind === "start" || (tag.kind === "tagopen" && tag.text === "start");
    if (isStart) {
      if (this.gives !== null) {
        this.fail(
          { line: this.gives.line, col: this.gives.col },
          "a program cannot be imported, so [[gives]] belongs only to a module",
        );
      }
      return this.parseProgram();
    }

    const word = tag.kind === "tagopen" ? tag.text : "";
    if (word === "device" || word === "window" || word === "buffer" || word === "region") {
      return this.parseModuleRest();
    }
    if (word === "gives") {
      this.fail(tag, "[[gives]] must come before the first declaration");
    }
    if (word === "takes") {
      this.fail(tag, "[[takes]] must come before the first declaration");
    }
    if (word === "effects") {
      this.fail(tag, "[[effects]] belongs to a program graph — a module is declarations only");
    }
    this.fail(
      tag,
      "a file is a program (starts with [[start]]) or a module (declarations only) — a program starts with [[start]]",
    );
  }

  /** Declarations shared by a program and a module: devices, windows, buffers. */
  parseDeclBlocks(): { devices: DeviceDef[]; windows: WindowDef[]; buffers: BufferDef[] } {
    const devices: DeviceDef[] = [];
    const windows: WindowDef[] = [];
    const buffers: BufferDef[] = [];
    for (;;) {
      const line = this.lines[this.i];
      if (!line || line[0]!.kind !== "tagopen") break;
      const word = line[0]!.text;
      if (word === "device") {
        if (devices.length >= MAX_DEVICES) {
          this.fail(line[0], `more than ${MAX_DEVICES} devices — this is a compiler limit`);
        }
        devices.push(this.parseDevice());
        continue;
      }
      if (word === "window") {
        windows.push(this.parseWindow());
        continue;
      }
      if (word === "buffer") {
        buffers.push(this.parseBuffer());
        continue;
      }
      break;
    }
    return { devices, windows, buffers };
  }

  parseRegionBlocks(): RegionDef[] {
    const regions: RegionDef[] = [];
    for (;;) {
      const line = this.lines[this.i];
      if (!line || line[0]!.kind !== "tagopen" || line[0]!.text !== "region") break;
      if (regions.length >= MAX_REGIONS) {
        this.fail(line[0], `more than ${MAX_REGIONS} regions — this is a compiler limit`);
      }
      regions.push(this.parseRegion());
    }
    return regions;
  }

  /** A module: the same declarations as a program, and nothing else. */
  parseModuleRest(): ModuleAst {
    const { devices, windows, buffers } = this.parseDeclBlocks();
    const regions = this.parseRegionBlocks();
    if (this.i < this.lines.length) {
      const tag = this.lines[this.i]![0]!;
      const word = tag.kind === "tagopen" ? tag.text : "";
      if (tag.kind === "start" || word === "start") {
        this.fail(tag, "a module has no [[start]] — a program is [[start]] … [[end]]; a module is declarations only");
      }
      if (word === "gives") this.fail(tag, "[[gives]] must come before the first declaration");
      if (word === "takes") this.fail(tag, "[[takes]] must come before the first declaration");
      if (word === "effects") this.fail(tag, "[[effects]] belongs to a program graph — a module is declarations only");
      if (word === "register") this.fail(tag, "[[register]] must appear inside a [[device ...]] block");
      this.fail(tag, "a module is declarations only — [[device]], [[window]], [[buffer]] and [[region]]");
    }
    return {
      kind: "module",
      file: this.file,
      imports: this.imports,
      gives: this.gives,
      devices,
      windows,
      buffers,
      regions,
    };
  }

  parseProgram(): Program {
    const first = this.lines[this.i]!;
    const startTag = first[0]!;
    let ports: Port[] = [];
    if (first.length === 1 && startTag.kind === "start") {
      // `[[start]]`: no entry ports, the loader's handle is ignored.
    } else if (startTag.kind === "tagopen" && startTag.text === "start") {
      ports = this.parseStartLine(first);
    } else {
      this.fail(startTag, "a program starts with [[start]]");
    }
    this.i += 1;

    let effects = new Set<string>(["io"]);
    let hasEffectsDecl = false;
    const row = this.lines[this.i];
    if (row && row[0]!.kind === "tagopen" && row[0]!.text === "effects") {
      effects = this.parseEffectsRow(row);
      hasEffectsDecl = true;
      this.i += 1;
    }

    // Device blocks, windows and buffers are declared before the regions: the
    // binding clause and the frozen register map, the window's element width,
    // the buffer's static geometry.
    const { devices, windows, buffers } = this.parseDeclBlocks();
    const regions = this.parseRegionBlocks();

    const { stmts, exit } = this.parseBody(null);
    if (this.i < this.lines.length) {
      this.fail(this.lines[this.i]![0], "unexpected content after [[end]]");
    }
    if (!exit) {
      this.fail(
        this.lines[this.lines.length - 1]?.[0],
        "missing !exit — the graph must terminate with '<value> >> !exit'",
      );
    }

    return {
      kind: "program",
      file: this.file,
      startLine: startTag.line,
      startCol: startTag.col,
      imports: this.imports,
      gives: null,
      effects,
      hasEffectsDecl,
      ports,
      devices,
      windows,
      buffers,
      regions,
      body: stmts,
      exit,
    };
  }

  /**
   * `[[start (dev : uart)]]` — the entry ports of the graph. A port's type is
   * a device name declared with `[[device]]`; the checker resolves it, because
   * the devices come after this line.
   */
  parseStartLine(line: Token[]): Port[] {
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[start");
    if (tag.text !== "start") this.fail(tag, "expected [[start");
    const ports = this.parseEntryPorts(r);
    r.expect("tagclose", "expected ']]' to close [[start …]]");
    r.endOfLine();
    return ports;
  }

  parseEntryPorts(r: LineReader): Port[] {
    r.expect("lparen", "expected '(' before the entry ports, e.g. [[start (dev : uart)]]");
    const ports: Port[] = [];
    if (r.peek()?.kind !== "rparen") {
      for (;;) {
        const nameTok = r.expect("ident", "expected an entry port name");
        this.checkName(nameTok, "an entry port");
        r.expect("colon", `expected ':' after entry port '${nameTok.text}'`);
        const tyTok = r.expect("ident", `expected a device type after '${nameTok.text}:'`);
        ports.push({
          name: nameTok.text,
          type: deviceType(tyTok.text),
          line: nameTok.line,
          col: nameTok.col,
        });
        if (r.peek()?.kind === "comma") {
          r.next();
          continue;
        }
        break;
      }
    }
    r.expect("rparen", "expected ')' after the entry ports");
    return ports;
  }

  /**
   * `[[device NAME : at ADDR:u64, span N:u64]]` (stage A: the address is named
   * in source) or `[[device NAME : span N:u64]]` (stage B: the device is a
   * nominal type and its handle arrives as an entry port). Only the binding
   * clause differs; the register map inside is the same either way.
   */
  parseDevice(): DeviceDef {
    const line = this.lines[this.i]!;
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[device");
    if (tag.text !== "device") this.fail(tag, "expected [[device");
    const nameTok = r.expect("ident", "expected the device name after [[device");
    this.checkName(nameTok, "a device");
    r.expect("colon", "expected ':' after the device name");

    // Binding clause, kept apart from the register map: [at ADDR:u64,] span N:u64.
    let address: bigint | null = null;
    const head = r.expect(
      "ident",
      "expected 'at ADDR:u64, span N:u64' or 'span N:u64': [[device name : span N:u64]]",
    );
    if (head.text === "at") {
      const addrTok = r.expect("number", "expected the device address after 'at'");
      if (addrTok.text.startsWith("-")) {
        this.fail(addrTok, `device address cannot be negative: got ${addrTok.text}`);
      }
      r.expect("colon", "a device address needs a type annotation, e.g. 268435456:u64");
      const addrTy = r.expect("ident", "expected u64 after the address ':'");
      if (addrTy.text !== "u64") this.fail(addrTy, `a device address is u64, got '${addrTy.text}'`);
      r.expect("comma", "expected ',' after the device address");
      address = BigInt(addrTok.text);
      const spanTok = r.expect("ident", "expected 'span' and the device span: span N:u64");
      if (spanTok.text !== "span") {
        this.fail(spanTok, `expected the span clause 'span N:u64' after the address, found '${spanTok.text}'`);
      }
    } else if (head.text !== "span") {
      this.fail(
        head,
        `expected the binding clause 'at ADDR:u64, span N:u64' or 'span N:u64', found '${head.text}'`,
      );
    }
    const spanTokNum = r.expect("number", "expected the device span in bytes after 'span'");
    if (spanTokNum.text.startsWith("-")) {
      this.fail(spanTokNum, `device span cannot be negative: got ${spanTokNum.text}`);
    }
    r.expect("colon", "a device span needs a type annotation, e.g. span 8:u64");
    const spanTy = r.expect("ident", "expected u64 after the span ':'");
    if (spanTy.text !== "u64") this.fail(spanTy, `a device span is u64, got '${spanTy.text}'`);
    r.expect("tagclose", "expected ']]' to close the device header");
    r.endOfLine();
    this.i += 1;

    const registers: RegisterDef[] = [];
    for (;;) {
      const l = this.lines[this.i];
      if (!l) this.fail(tag, `missing [[end]] for device '${nameTok.text}'`);
      if (l[0]!.kind === "end") {
        if (l.length !== 1) this.fail(l[1], "unexpected tokens after [[end]]");
        this.i += 1;
        break;
      }
      if (l[0]!.kind === "tagopen" && l[0]!.text === "register") {
        if (registers.length >= MAX_REGISTERS) {
          this.fail(l[0], `more than ${MAX_REGISTERS} registers in device '${nameTok.text}' — this is a compiler limit`);
        }
        registers.push(this.parseRegister(l));
        this.i += 1;
        continue;
      }
      this.fail(
        l[0],
        `only [[register ...]] lines may appear inside device '${nameTok.text}' before [[end]]`,
      );
    }

    return {
      name: nameTok.text,
      address,
      span: BigInt(spanTokNum.text),
      registers,
      line: nameTok.line,
      col: nameTok.col,
    };
  }

  /**
   * `[[register NAME : OFFSET:u64, WIDTH, MODE, volatile]]` — the line is
   * identical in A, B and C: it names an offset, a width, a mode and volatile,
   * never an address.
   */
  parseRegister(line: Token[]): RegisterDef {
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[register");
    if (tag.text !== "register") this.fail(tag, "expected [[register");
    const nameTok = r.expect("ident", "expected the register name after [[register");
    r.expect("colon", `expected ':' after register name '${nameTok.text}'`);
    const offTok = r.expect("number", `expected the register offset after '${nameTok.text}:'`);
    if (offTok.text.startsWith("-")) {
      this.fail(offTok, `register offset cannot be negative: got ${offTok.text}`);
    }
    r.expect("colon", "a register offset needs a type annotation, e.g. 0:u64");
    const offTy = r.expect("ident", "expected u64 after the register offset ':'");
    if (offTy.text !== "u64") this.fail(offTy, `a register offset is u64, got '${offTy.text}'`);
    r.expect("comma", "expected ',' after the register offset");
    const widthTok = r.expect("ident", "expected the register width (u8, u16, u32 or u64)");
    if (widthTok.text !== "u8" && widthTok.text !== "u16" && widthTok.text !== "u32" && widthTok.text !== "u64") {
      this.fail(widthTok, `register width must be one of u8, u16, u32, u64, got '${widthTok.text}'`);
    }
    r.expect("comma", "expected ',' after the register width");
    const modeTok = r.expect("ident", "expected the register mode (read or write)");
    if (modeTok.text !== "read" && modeTok.text !== "write") {
      this.fail(modeTok, `register mode must be 'read' or 'write', got '${modeTok.text}'`);
    }
    r.expect("comma", "expected ',' after the register mode");
    const volTok = r.expect(
      "ident",
      "a device register must be declared volatile: [[register name : OFFSET:u64, WIDTH, MODE, volatile]]",
    );
    if (volTok.text !== "volatile") {
      this.fail(volTok, `a device register must be declared volatile, found '${volTok.text}'`);
    }
    r.expect("tagclose", "expected ']]' to close the register declaration");
    r.endOfLine();
    return {
      name: nameTok.text,
      offset: BigInt(offTok.text),
      width: widthTok.text,
      mode: modeTok.text,
      line: nameTok.line,
      col: nameTok.col,
    };
  }

  /**
   * `[[window NAME : WIDTH]]` (read+write) or `[[window NAME : WIDTH, read]]`
   * (read-only). The length in bytes is the loader's, in rsi; the source only
   * names the element width.
   */
  parseWindow(): WindowDef {
    const line = this.lines[this.i]!;
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[window");
    if (tag.text !== "window") this.fail(tag, "expected [[window");
    const nameTok = r.expect("ident", "expected the window name after [[window");
    this.checkName(nameTok, "a window");
    r.expect("colon", `expected ':' after the window name '${nameTok.text}'`);
    const widthTok = r.expect(
      "ident",
      `expected the element width (u8, u16, u32 or u64) after '${nameTok.text}:'`,
    );
    if (!isRegWidth(widthTok.text)) {
      this.fail(widthTok, `window width must be one of u8, u16, u32, u64, got '${widthTok.text}'`);
    }
    let readOnly = false;
    if (r.peek()?.kind === "comma") {
      r.next();
      const modeTok = r.expect("ident", "expected 'read' after ',' in [[window ...]]");
      if (modeTok.text !== "read") {
        this.fail(modeTok, `the only clause a window takes is ', read', found ', ${modeTok.text}'`);
      }
      readOnly = true;
    }
    r.expect("tagclose", "expected ']]' to close the window declaration");
    r.endOfLine();
    this.i += 1;
    return {
      name: nameTok.text,
      width: widthTok.text,
      readOnly,
      line: nameTok.line,
      col: nameTok.col,
    };
  }

  /**
   * `[[buffer NAME : WIDTH, COUNT:u64]]` — COUNT elements of WIDTH, static
   * length COUNT*WIDTH bytes, zero before the program starts.
   */
  parseBuffer(): BufferDef {
    const line = this.lines[this.i]!;
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[buffer");
    if (tag.text !== "buffer") this.fail(tag, "expected [[buffer");
    const nameTok = r.expect("ident", "expected the buffer name after [[buffer");
    this.checkName(nameTok, "a buffer");
    r.expect("colon", `expected ':' after the buffer name '${nameTok.text}'`);
    const widthTok = r.expect(
      "ident",
      `expected the element width (u8, u16, u32 or u64) after '${nameTok.text}:'`,
    );
    if (!isRegWidth(widthTok.text)) {
      this.fail(widthTok, `buffer width must be one of u8, u16, u32, u64, got '${widthTok.text}'`);
    }
    r.expect(
      "comma",
      `expected ',' and the element count after the width: [[buffer ${nameTok.text} : ${widthTok.text}, 32:u64]]`,
    );
    const countTok = r.expect("number", "expected the element count after ',' in [[buffer ...]]");
    if (countTok.text.startsWith("-")) {
      this.fail(countTok, `buffer count cannot be negative: got ${countTok.text}`);
    }
    r.expect("colon", "a buffer count needs a type annotation, e.g. 32:u64");
    const countTy = r.expect("ident", "expected u64 after the buffer count ':'");
    if (countTy.text !== "u64") {
      this.fail(countTy, `a buffer count is u64, got '${countTy.text}'`);
    }
    r.expect("tagclose", "expected ']]' to close the buffer declaration");
    r.endOfLine();
    this.i += 1;
    return {
      name: nameTok.text,
      width: widthTok.text,
      count: BigInt(countTok.text),
      line: nameTok.line,
      col: nameTok.col,
    };
  }

  parseEffectsRow(line: Token[]): Set<string> {
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[effects");
    if (tag.text !== "effects") this.fail(tag, "expected [[effects");
    const effects = new Set<string>();
    const names: Token[] = [];
    for (;;) {
      const t = r.peek();
      if (!t || t.kind === "tagclose") break;
      const nameTok = r.expect("ident", "expected an effect name in [[effects ...]]");
      names.push(nameTok);
      if (nameTok.text === "io") effects.add("io");
      else if (nameTok.text === "device") effects.add("device");
      else if (nameTok.text === "memory") effects.add("memory");
      else if (nameTok.text !== "none") {
        this.fail(
          nameTok,
          `unknown effect '${nameTok.text}' — the seed knows 'io', 'device', 'memory' and 'none'`,
        );
      }
      if (r.peek()?.kind === "comma") {
        r.next();
        continue;
      }
      break;
    }
    if (names.length === 0) {
      this.fail(r.peek() ?? tag, "[[effects]] needs at least one effect name, e.g. [[effects io]]");
    }
    const none = names.find((t) => t.text === "none");
    if (none && names.length > 1) {
      this.fail(none, "'none' cannot be combined with other effects in the graph row");
    }
    r.expect("tagclose", "expected ']]' to close [[effects");
    r.endOfLine();
    return effects;
  }

  parseRegion(): RegionDef {
    const line = this.lines[this.i]!;
    const r = new LineReader(line, this.file);
    const tag = r.expect("tagopen", "expected [[region");
    if (tag.text !== "region") this.fail(tag, "expected [[region");
    const nameTok = r.expect("ident", "expected the region name after [[region");
    this.checkName(nameTok, "a region");
    r.expect("colon", "expected ':' after the region name");
    const params = this.parsePorts(r, "parameter");
    r.expect("arrow", "expected '->' between the parameter and result ports");
    const results = this.parsePorts(r, "result");
    const effects = this.parseEffectAnnotation(r);
    r.expect("tagclose", "expected ']]' to close the region header");
    r.endOfLine();
    this.i += 1;
    const { stmts } = this.parseBody(nameTok.text);
    return {
      name: nameTok.text,
      params,
      results,
      effects,
      body: stmts,
      line: nameTok.line,
      col: nameTok.col,
    };
  }

  /**
   * A type name is never a name: `u64`, `bool` and `status` are the words that
   * name types, so they cannot name a value, a port, an arm or a region.
   */
  checkName(tok: Token, what: string): void {
    if ((TYPE_NAMES as readonly string[]).includes(tok.text)) {
      this.fail(tok, `'${tok.text}' is a type name and cannot name ${what}`);
    }
    if (RESERVED.has(tok.text)) {
      this.fail(tok, `'${tok.text}' is reserved and cannot name ${what}`);
    }
  }

  parsePorts(r: LineReader, what: string): Port[] {
    r.expect("lparen", `expected '(' before the ${what} ports`);
    const ports: Port[] = [];
    if (r.peek()?.kind !== "rparen") {
      for (;;) {
        const nameTok = r.expect("ident", `expected a ${what} port name`);
        this.checkName(nameTok, `a ${what} port`);
        r.expect("colon", `expected ':' after port '${nameTok.text}'`);
        const tyTok = r.expect("ident", `expected a type after '${nameTok.text}:'`);
        if (!(TYPE_NAMES as readonly string[]).includes(tyTok.text)) {
          this.fail(tyTok, `unknown type '${tyTok.text}' — the seed knows ${TYPE_NAMES.join(", ")}`);
        }
        ports.push({
          name: nameTok.text,
          type: tyTok.text as Type,
          line: nameTok.line,
          col: nameTok.col,
        });
        if (r.peek()?.kind === "comma") {
          r.next();
          continue;
        }
        break;
      }
    }
    r.expect("rparen", `expected ')' to close the ${what} ports`);
    return ports;
  }

  parseEffectAnnotation(r: LineReader): Set<string> {
    const effects = new Set<string>();
    const first = r.expect("sigil", "expected an effect annotation like '!none' after the result ports");
    if (first.text === "!io") effects.add("io");
    else if (first.text === "!device") effects.add("device");
    else if (first.text === "!memory") effects.add("memory");
    else if (first.text !== "!none") {
      this.fail(first, `unknown effect '${first.text}' — a region declares '!none', '!io', '!device' or '!memory'`);
    }
    let count = 1;
    while (r.peek()?.kind === "comma") {
      r.next();
      const s = r.expect("sigil", "expected an effect after ','");
      if (s.text === "!io") effects.add("io");
      else if (s.text === "!device") effects.add("device");
      else if (s.text === "!memory") effects.add("memory");
      else if (s.text === "!none") {
        this.fail(s, "'!none' cannot be combined with other effects");
      } else {
        this.fail(s, `unknown effect '${s.text}' — a region declares '!none', '!io', '!device' or '!memory'`);
      }
      count += 1;
    }
    if (count > 1 && first.text === "!none") {
      this.fail(first, "'!none' cannot be combined with other effects");
    }
    return effects;
  }

  /**
   * Parses statements up to and including the next [[end]] line. `regionName`
   * is null for the graph body; reenter is only legal inside a region.
   */
  parseBody(regionName: string | null): { stmts: Stmt[]; exit: ExitStmt | null } {
    this.depth += 1;
    if (this.depth > MAX_DEPTH) {
      this.fail(
        this.lines[this.i]?.[0],
        `blocks nest deeper than ${MAX_DEPTH} levels — this is a compiler limit`,
      );
    }
    try {
      return this.parseBodyInner(regionName);
    } finally {
      this.depth -= 1;
    }
  }

  private parseBodyInner(regionName: string | null): { stmts: Stmt[]; exit: ExitStmt | null } {
    const stmts: Stmt[] = [];
    let exit: ExitStmt | null = null;

    for (;;) {
      if (this.i >= this.lines.length) {
        this.fail(
          this.lines[this.lines.length - 1]?.[0],
          regionName === null ? "missing [[end]]" : `missing [[end]] for region '${regionName}'`,
        );
      }
      const line = this.lines[this.i]!;

      if (line[0]!.kind === "end") {
        if (line.length !== 1) this.fail(line[1], "unexpected tokens after [[end]]");
        this.i += 1;
        return { stmts, exit };
      }

      if (line[0]!.kind === "tagopen") {
        const word = line[0]!.text;
        this.fail(
          line[0],
          word === "region" || word === "effects"
            ? `[[${word}]] must be declared before the graph body`
            : word === "device"
              ? "[[device]] must be declared before the regions"
              : word === "window" || word === "buffer"
                ? `[[${word}]] must be declared before the regions`
                : word === "register"
                  ? "[[register]] must appear inside a [[device ...]] block"
                  : word === "takes"
                    ? "[[takes]] must come before [[start]]"
                    : word === "gives"
                      ? "a program cannot be imported, so [[gives]] belongs only to a module"
                      : `unexpected [[${word}]] — an arm tag must follow a fork on the line above`,
        );
      }

      if (exit) this.fail(line[0], "!exit must be the last statement of the graph");

      if (line.some((t) => t.kind === "sigil" && t.text === "!exit")) {
        const sig = line.find((t) => t.kind === "sigil")!;
        if (regionName !== null) {
          this.fail(sig, "!exit terminates the graph; a region returns through its result ports");
        }
        this.i += 1;
        exit = this.parseExitLine(line);
        continue;
      }

      this.i += 1;
      const stmt = this.parseStmt(line, regionName);
      stmts.push(stmt);

      if (stmt.kind === "reenter") {
        const next = this.lines[this.i];
        const isEnd = !!next && next.length === 1 && next[0]!.kind === "end";
        if (!isEnd) {
          this.fail(next?.[0] ?? this.lines[this.lines.length - 1]?.[0],
            "reenter is the last operation of its arm — nothing may follow it");
        }
      }
    }
  }

  parseExitLine(line: Token[]): ExitStmt {
    const r = new LineReader(line, this.file);
    const operand = parseOperand(r);
    r.expect("gtgt", "expected '>>' before '!exit'");
    const sig = r.expect("sigil", "expected '!exit'");
    if (sig.text !== "!exit") this.fail(sig, `expected '!exit', found '${sig.text}'`);
    r.endOfLine();
    return { operand, line: sig.line, col: sig.col };
  }

  parseStmt(line: Token[], regionName: string | null): Stmt {
    const r = new LineReader(line, this.file);
    // A call to a region with no parameters starts with the arrow itself.
    const operands: Operand[] = r.peek()?.kind === "gtgt" ? [] : parseOperandList(r);
    r.expect("gtgt", "expected '>>' after the operands");
    const opTok = r.expect("ident", "expected an operation, a region name, 'fork' or 'reenter'");

    if (opTok.text === "reenter") {
      if (regionName === null) {
        this.fail(opTok, "reenter targets a region; the graph body is not a region");
      }
      const nameTok = r.expect("ident", "expected the region name after 'reenter'");
      r.endOfLine();
      return { kind: "reenter", operands, region: nameTok.text, line: opTok.line, col: opTok.col };
    }

    // `uart.data, value >> write`: an effect statement, no result.
    if (opTok.text === "write") {
      r.endOfLine();
      return { kind: "write", operands, line: opTok.line, col: opTok.col };
    }

    if (opTok.text === "fork") {
      r.expect("gtgt", "expected '>>' after 'fork' before the arm names");
      const nameToks: Token[] = [r.expect("ident", "expected an arm name after 'fork >>'")];
      while (r.peek()?.kind === "comma") {
        r.next();
        nameToks.push(r.expect("ident", "expected an arm name after ','"));
      }
      for (const tok of nameToks) this.checkName(tok, "an arm");
      r.endOfLine();
      return this.parseFork(operands, nameToks.map((t) => t.text), opTok, regionName);
    }

    // Conversions name the type they produce: `x >> zext u16 >> y`.
    if (CONVERSIONS.has(opTok.text)) {
      const tyTok = r.expect(
        "ident",
        `expected a target type after '${opTok.text}', e.g. '${opTok.text} u32'`,
      );
      if (!isIntType(tyTok.text)) {
        this.fail(
          tyTok,
          `'${tyTok.text}' is not an integer type — ${opTok.text} converts to one of ${INT_TYPES.join(", ")}`,
        );
      }
      r.expect("gtgt", `expected '>>' after '${opTok.text} ${tyTok.text}'`);
      const targetTok = r.expect("ident", "expected a value name after '>>'");
      this.checkName(targetTok, "a value");
      if (targetTok.text.endsWith("!")) {
        this.fail(targetTok, `'${targetTok.text}' is not a valid value name`);
      }
      r.endOfLine();
      return {
        kind: "node",
        operands,
        op: opTok.text,
        targetType: tyTok.text,
        target: targetTok.text,
        line: line[0]!.line,
        col: line[0]!.col,
      };
    }

    if ((OPERATIONS as readonly string[]).includes(opTok.text)) {
      r.expect("gtgt", `expected '>>' after '${opTok.text}'`);
      const targetTok = r.expect("ident", "expected a value name after '>>'");
      this.checkName(targetTok, "a value");
      if (targetTok.text.endsWith("!")) {
        this.fail(targetTok, `'${targetTok.text}' is not a valid value name`);
      }
      r.endOfLine();
      return {
        kind: "node",
        operands,
        op: opTok.text,
        target: targetTok.text,
        line: line[0]!.line,
        col: line[0]!.col,
      };
    }

    // A region that comes from an imported module is not in this file's
    // prescan, so the parser recognises it by name: `x >> send >> done` (and
    // `x >> send` with no result named, which the checker rejects). An
    // operation, `fork`, `reenter` and `write` are handled above, so they can
    // never be shadowed here.
    if (this.externalRegions.has(opTok.text)) {
      const targetToks: Token[] = [];
      if (r.peek()?.kind === "gtgt") {
        r.next();
        targetToks.push(r.expect("ident", "expected a value name for the region result"));
        while (r.peek()?.kind === "comma") {
          r.next();
          targetToks.push(r.expect("ident", "expected a value name after ','"));
        }
      } else if (r.peek() !== undefined) {
        this.fail(r.peek(), `expected '>>' after region '${opTok.text}' to name its result`);
      }
      for (const tok of targetToks) this.checkName(tok, "a value");
      r.endOfLine();
      return {
        kind: "call",
        operands,
        region: opTok.text,
        targets: targetToks.map((t) => t.text),
        line: line[0]!.line,
        col: line[0]!.col,
      };
    }

    // `value >> name`: a bind, the form an arm uses to bind a port.
    if (r.peek() === undefined) {
      if (this.regionResults.has(opTok.text)) {
        this.fail(opTok, `region '${opTok.text}' returns a result — name it after '>>'`);
      }
      this.checkName(opTok, "a value");
      if (opTok.text.endsWith("!")) {
        this.fail(opTok, `'${opTok.text}' is not a valid value name`);
      }
      if (operands.length !== 1) {
        this.fail(opTok, `a bind takes one operand, got ${operands.length}`);
      }
      return {
        kind: "bind",
        operand: operands[0]!,
        target: opTok.text,
        line: line[0]!.line,
        col: line[0]!.col,
      };
    }

    if (this.regionResults.has(opTok.text)) {
      r.expect("gtgt", `expected '>>' after region '${opTok.text}' to name its result`);
      const targetToks: Token[] = [r.expect("ident", "expected a value name for the region result")];
      while (r.peek()?.kind === "comma") {
        r.next();
        targetToks.push(r.expect("ident", "expected a value name after ','"));
      }
      for (const tok of targetToks) this.checkName(tok, "a value");
      r.endOfLine();
      return {
        kind: "call",
        operands,
        region: opTok.text,
        targets: targetToks.map((t) => t.text),
        line: line[0]!.line,
        col: line[0]!.col,
      };
    }

    this.fail(opTok, `unknown operation '${opTok.text}' — no such operation and no such region`);
  }

  parseFork(
    operands: Operand[],
    names: string[],
    opTok: Token,
    regionName: string | null,
  ): ForkStmt {
    if (operands.length !== 1) {
      this.fail(opTok, `fork takes one bool operand, got ${operands.length}`);
    }
    if (names.length !== 2) {
      this.fail(opTok, `fork opens exactly two arms (true, false), got ${names.length}`);
    }
    if (names[0] === names[1]) {
      this.fail(opTok, `fork arm names must differ, both are '${names[0]}'`);
    }

    const arms: Arm[] = [];
    for (const expected of names) {
      const line = this.lines[this.i];
      if (!line) {
        this.fail(opTok, `missing arm [[${expected}]] — a fork line is followed by its arms`);
      }
      if (line[0]!.kind === "end") {
        this.fail(line[0], `missing arm [[${expected}]] for the fork above`);
      }
      if (line[0]!.kind !== "tagopen") {
        this.fail(line[0], `expected the arm tag [[${expected}]] after the fork`);
      }
      const tag = line[0]!;
      if (tag.text === "region" || tag.text === "effects") {
        this.fail(tag, `[[${tag.text}]] is not an arm name`);
      }
      if (line.length !== 2 || line[1]!.kind !== "tagclose") {
        this.fail(line[1] ?? tag, `the arm tag [[${tag.text}]] must be alone on its line`);
      }
      if (tag.text !== expected) {
        this.fail(tag, `expected arm [[${expected}]], found [[${tag.text}]] — arms follow the order named after 'fork'`);
      }
      this.i += 1;
      const { stmts, exit } = this.parseBody(regionName);
      if (exit) {
        // A `!exit` inside an arm cannot be honoured yet: the graph leaves
        // through the single !exit of its body. Dropping it silently would
        // compile an arm into nothing, so the source is rejected instead.
        this.fail(
          { line: exit.line, col: exit.col },
          "!exit inside a fork arm is not supported yet — the graph ends with one !exit after the fork",
        );
      }
      arms.push({ name: tag.text, body: stmts, line: tag.line, col: tag.col });
    }

    return {
      kind: "fork",
      operand: operands[0]!,
      armNames: names,
      arms,
      line: opTok.line,
      col: opTok.col,
    };
  }
}

/** The header only: import lines, the gives list, and whether [[start]] follows. */
export function parseHeader(tokens: Token[], file: string): FileHeader {
  const p = new Parser(splitLines(tokens), file);
  p.parseHeaderLines();
  const next = p.lines[p.i]?.[0];
  const startsProgram =
    !!next && (next.kind === "start" || (next.kind === "tagopen" && next.text === "start"));
  return { imports: p.imports, gives: p.gives, startsProgram };
}

/**
 * Parse one file. `externalRegions` are the region names imported from other
 * modules: the parser treats `x >> name >> y` as a call for those, because the
 * prescan of this file cannot see them.
 */
export function parseUnit(tokens: Token[], file: string, externalRegions: Set<string> = new Set()): UnitAst {
  return new Parser(splitLines(tokens), file, externalRegions).parseUnit();
}
