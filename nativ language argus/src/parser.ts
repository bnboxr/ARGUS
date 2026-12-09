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
] as const;

/** Operations that name their target type in the source: `x >> zext u16 >> y`. */
export const CONVERSIONS = new Set(["zext", "sext", "trunc!"]);

/** Compiler limits, so hostile input cannot exhaust the host stack or memory. */
const MAX_DEPTH = 256;
const MAX_REGIONS = 1024;

/** Words that can never name a region, an arm or a value. */
const RESERVED = new Set<string>([
  "fork",
  "reenter",
  "region",
  "effects",
  "start",
  "end",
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

export type Operand = LiteralOperand | RefOperand;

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

export type Stmt = NodeStmt | BindStmt | CallStmt | ReenterStmt | ForkStmt;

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

export interface Program {
  /** Effect row of the graph. Absent row defaults to {io} (harness profile). */
  effects: Set<string>;
  hasEffectsDecl: boolean;
  regions: RegionDef[];
  body: Stmt[];
  exit: ExitStmt;
}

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

  constructor(
    readonly lines: Token[][],
    readonly file: string,
  ) {
    this.regionResults = prescanRegions(lines);
  }

  fail(tok: { line: number; col: number } | undefined, message: string): never {
    const t = tok ?? this.lines[this.lines.length - 1]?.[0];
    throw new CompileError(this.file, [{ line: t?.line ?? 1, col: t?.col ?? 1, message }]);
  }

  parseProgram(): Program {
    const first = this.lines[0];
    if (!first) this.fail(undefined, "a program starts with [[start]]");
    if (!(first.length === 1 && first[0]!.kind === "start")) {
      this.fail(first[0], "a program starts with [[start]]");
    }
    this.i = 1;

    let effects = new Set<string>(["io"]);
    let hasEffectsDecl = false;
    const row = this.lines[this.i];
    if (row && row[0]!.kind === "tagopen" && row[0]!.text === "effects") {
      effects = this.parseEffectsRow(row);
      hasEffectsDecl = true;
      this.i += 1;
    }

    const regions: RegionDef[] = [];
    for (;;) {
      const line = this.lines[this.i];
      if (!line || line[0]!.kind !== "tagopen" || line[0]!.text !== "region") break;
      if (regions.length >= MAX_REGIONS) {
        this.fail(line[0], `more than ${MAX_REGIONS} regions — this is a compiler limit`);
      }
      regions.push(this.parseRegion());
    }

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

    return { effects, hasEffectsDecl, regions, body: stmts, exit };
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
      else if (nameTok.text !== "none") {
        this.fail(nameTok, `unknown effect '${nameTok.text}' — the seed knows 'io' and 'none'`);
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
    if (RESERVED.has(nameTok.text)) {
      this.fail(nameTok, `'${nameTok.text}' is reserved and cannot name a region`);
    }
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
    else if (first.text !== "!none") {
      this.fail(first, `unknown effect '${first.text}' — a region declares '!none' or '!io'`);
    }
    let count = 1;
    while (r.peek()?.kind === "comma") {
      r.next();
      const s = r.expect("sigil", "expected an effect after ','");
      if (s.text === "!io") effects.add("io");
      else if (s.text === "!none") {
        this.fail(s, "'!none' cannot be combined with other effects");
      } else {
        this.fail(s, `unknown effect '${s.text}' — a region declares '!none' or '!io'`);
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

    // `value >> name`: a bind, the form an arm uses to bind a port.
    if (r.peek() === undefined) {
      if (this.regionResults.has(opTok.text)) {
        this.fail(opTok, `region '${opTok.text}' returns a result — name it after '>>'`);
      }
      this.checkName(opTok, "a value");
      if (RESERVED.has(opTok.text)) {
        this.fail(opTok, `'${opTok.text}' is reserved and cannot name a value`);
      }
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

export function parse(tokens: Token[], file: string): Program {
  return new Parser(splitLines(tokens), file).parseProgram();
}
