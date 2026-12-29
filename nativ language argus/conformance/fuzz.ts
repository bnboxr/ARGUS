// Fuzzing with an oracle.
//
// Part A — malformed input (lexer, parser, checker, codegen):
//   deterministic token soup, random bytes, and mutations of real programs.
//   The oracle: compilation must end in either a CompileError whose every
//   diagnostic is located inside the source and formatted file:line:col, or a
//   program that compiles in both profiles, satisfies the raw/ELF structural
//   checks, runs without a signal, and whose Linux exit status equals
//   raw_result & 0xff. No hang, no uncaught exception, no internal error.
//
// Part B — expression fuzz with a value oracle:
//   random well-typed checked-arithmetic expression trees over every integer
//   type. The expected value (or trap code) is computed in BigInt from the
//   language rules; the compiled raw image must return exactly that, and the
//   Linux exit status must agree on the low 8 bits.

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import {
  biasedValue,
  checkLinuxElf,
  checkRawImage,
  FAIL_CODE,
  OUT,
  PASS_CODE,
  ROOT,
  runLinuxElf,
  runRawImage,
  runProcess,
  TRAP,
  validateExpectation,
} from "./oracle";

export interface FuzzReport {
  malformedPassed: number;
  malformedFailed: number;
  oraclePassed: number;
  oracleFailed: number;
  compiled: number;
  diagnostics: number;
  runtimeTimeouts: number;
  failures: string[];
}

type Diag = { line: number; col: number; message: string };
type WorkerReport = {
  raw: { ok: true; bytes: number } | { ok: false; error: any };
  linux: { ok: true; bytes: number } | { ok: false; error: any };
};

function validateDiags(diags: Diag[], source: string, format: string, file: string): string | null {
  if (!Array.isArray(diags) || diags.length === 0) return "CompileError carried no diagnostics";
  const lines = source.split("\n");
  for (const d of diags) {
    if (!Number.isInteger(d.line) || !Number.isInteger(d.col) || d.line < 1 || d.col < 1) {
      return `unlocated diagnostic ${JSON.stringify(d)}`;
    }
    if (d.line > lines.length) return `diagnostic line ${d.line} is beyond the source (${lines.length} lines)`;
    const len = lines[d.line - 1]!.length;
    if (d.col > len + 1) return `diagnostic column ${d.col} is beyond line length ${len} at line ${d.line}`;
    if (typeof d.message !== "string" || d.message.length === 0) return "diagnostic with an empty message";
    if (/internal compiler error|internal:/i.test(d.message)) return `internal error leaked as a diagnostic: ${d.message}`;
    const expected = `${file}:${d.line}:${d.col}: error: ${d.message}`;
    if (!format.includes(expected)) return `diagnostic format mismatch: expected '${expected}' inside '${format}'`;
  }
  return null;
}

function runWorker(
  source: string,
  label: string,
  index: number,
): { report?: WorkerReport; rawPath?: string; elfPath?: string; error?: string } {
  const srcPath = join(OUT, `fuzz-${index}.argus`);
  const rawPath = join(OUT, `fuzz-${index}.raw`);
  const elfPath = join(OUT, `fuzz-${index}.elf`);
  writeFileSync(srcPath, source);
  const proc = runProcess(
    ["bun", "run", join(ROOT, "conformance/fuzz-worker.ts"), srcPath, rawPath, elfPath, label],
    4_000,
  );
  if (proc.timedOut) return { error: `compiler did not finish within 4000 ms (hang?)` };
  if (proc.signalCode) return { error: `compiler worker died with signal ${proc.signalCode}` };
  if (proc.exitCode !== 0) {
    return { error: `compiler worker crashed (exit ${proc.exitCode}): ${proc.stderr.trim().slice(0, 400)}` };
  }
  let report: WorkerReport;
  try {
    report = JSON.parse(proc.stdout);
  } catch {
    return { error: `compiler worker produced unreadable output: ${proc.stdout.slice(0, 200)}` };
  }
  return { report, rawPath, elfPath };
}

function checkCompiledPair(
  report: WorkerReport,
  rawPath: string,
  elfPath: string,
): { rawResult?: number; error?: string; timeout?: boolean } {
  if (report.raw.ok !== report.linux.ok) {
    return { error: "profiles disagree: one compiled, the other did not" };
  }
  if (!report.raw.ok) return { error: "both profiles failed but compile was expected to succeed" };
  const image = new Uint8Array(readFileSync(rawPath));
  const rawStruct = checkRawImage(image);
  if (rawStruct !== null) return { error: rawStruct };
  const elf = new Uint8Array(readFileSync(elfPath));
  const elfStruct = checkLinuxElf(elf);
  if (elfStruct !== null) return { error: elfStruct };

  const rawRun = runRawImage(image, 1_200);
  const linuxRun = runLinuxElf(elf, 1_200);
  if (rawRun.timedOut && linuxRun.timedOut) return { timeout: true };
  if (rawRun.timedOut !== linuxRun.timedOut) {
    return { error: "profiles disagree: one timed out, the other finished" };
  }
  if (rawRun.error) return { error: `raw run: ${rawRun.error}` };
  if (linuxRun.error) return { error: `linux run: ${linuxRun.error}` };
  const rawResult = rawRun.result!;
  const linuxExit = linuxRun.exitCode!;
  if ((rawResult & 0xff) !== linuxExit) {
    return { error: `profiles disagree: raw result ${rawResult} (low byte ${rawResult & 0xff}) vs Linux exit ${linuxExit}` };
  }
  return { rawResult };
}

// --- Part A: malformed / mutated input ---------------------------------------

const PIECES = [
  "[[start]]", "[[end]]", "[[region", "[[effects", "[[device", "[[register", "[[", "]]",
  ">>", ">", "!exit", "!none", "!io", "!device", "!magic", "fork", "reenter", "region",
  "effects", "device", "register", "at", "span", "volatile", "read", "write", "u8", "u16",
  "u32", "u64", "i8", "i16", "i32", "i64", "bool", "status", ":", ",", "(", ")", "->",
  "0:u64", "-1:i8", "42", "256:u8", "999999999999999999999999999", "x", "y", "z",
  "add!", "sub!", "mul!", "div!", "lt", "eq", "gt", "le", "ge", "and", "or", "xor", "shl",
  "shr", "zext", "sext", "trunc!", "bind", "status", "\\n", " ", "\t", "// comment\n",
  "\0", "ü", "€", "\r\n", "@", "#", "'", '"',
];

function xorshift(seed: number): () => number {
  let s = seed >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s >>>= 0;
    s ^= s >>> 17;
    s ^= s << 5;
    s >>>= 0;
    return s;
  };
}

function readSeed(path: string): string {
  try {
    return readFileSync(join(ROOT, path), "utf8");
  } catch {
    return "";
  }
}

function deepNestingSource(levels: number): string {
  let src = "[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a0, b0\n";
  for (let d = 0; d < levels; d += 1) {
    src += `[[a${d}]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a${d + 1}, b${d + 1}\n`;
  }
  src += `[[a${levels}]]\n1:u64 >> v\n[[end]]\n`;
  for (let d = levels; d >= 0; d -= 1) {
    src += `[[end]]\n[[b${d}]]\n1:u64 >> v\n[[end]]\n`;
  }
  src += "v >> !exit\n[[end]]\n";
  return src;
}

function malformedInputs(count: number): { label: string; source: string }[] {
  const rng = xorshift(0x2545f491);
  const seeds = [
    readSeed("examples/first.argus"),
    readSeed("examples/variant-a.argus"),
    readSeed("examples/driver-poll.argus"),
    readSeed("examples/integers.argus"),
  ].filter((s) => s.length > 0);
  const out: { label: string; source: string }[] = [];

  const randomChars = "[[[]]]>>!!::,,()-->0u8i64x \n\t\0ü€@#\"'abcxyz0123456789".split("");
  const structured: string[] = [
    "",
    " ",
    "\0",
    "[[start]]",
    "[[start]]\n[[end]]",
    "[[start]]\n" + "x".repeat(20_000) + "\n[[end]]",
    "[[start]]\n" + "1:u64 >> !exit\n".repeat(500) + "[[end]]",
    deepNestingSource(270),
    "[[start]]\n" + Array.from({ length: 50 }, (_, i) => `[[region r${i} : (n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]`).join("\n") + "\n1:u64 >> !exit\n[[end]]\n",
    "[[start]]\n1:u64 >> !exit\n[[end]]\n// trailing comment without newline",
    "\uFEFF[[start]]\n1:u64 >> !exit\n[[end]]\n",
    "[[start]]\r\n1:u64, 2:u64 >> add! >> v\r\nv >> !exit\r\n[[end]]\r\n",
  ];

  for (let i = 0; i < count; i += 1) {
    const mode = i % 5;
    let source: string;
    if (mode === 0) {
      const n = 1 + (rng() % 60);
      let s = "";
      for (let k = 0; k < n; k += 1) s += PIECES[rng() % PIECES.length]!;
      source = s;
    } else if (mode === 1) {
      const n = rng() % 300;
      let s = "";
      for (let k = 0; k < n; k += 1) s += randomChars[rng() % randomChars.length]!;
      source = s;
    } else if (mode === 2 && seeds.length > 0) {
      let s = seeds[rng() % seeds.length]!;
      const edits = 1 + (rng() % 12);
      for (let k = 0; k < edits; k += 1) {
        const at = rng() % (s.length + 1);
        const op = rng() % 4;
        if (op === 0) s = s.slice(0, at) + s.slice(at + 1);
        else if (op === 1) s = s.slice(0, at) + PIECES[rng() % PIECES.length]! + s.slice(at);
        else if (op === 2) s = s.slice(0, at) + String.fromCharCode(rng() % 256) + s.slice(at + 1);
        else s = s.slice(0, at);
      }
      source = s;
    } else if (mode === 3 && seeds.length > 0) {
      const lines = seeds[rng() % seeds.length]!.split("\n");
      const edits = 1 + (rng() % 6);
      for (let k = 0; k < edits; k += 1) {
        if (lines.length === 0) break;
        const at = rng() % lines.length;
        const op = rng() % 3;
        if (op === 0) lines.splice(at, 1);
        else if (op === 1) lines.splice(at, 0, lines[rng() % lines.length]!);
        else lines[at] = lines[at]!.slice(0, rng() % (lines[at]!.length + 1)) + PIECES[rng() % PIECES.length]!;
      }
      source = lines.join("\n");
    } else {
      source = structured[i % structured.length]!;
    }
    out.push({ label: `fuzz-${i}.argus`, source });
  }
  return out;
}

// --- Part B: expression oracle -----------------------------------------------

const INT_TYPES = ["u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"] as const;
type IntType = (typeof INT_TYPES)[number];

const isSigned = (t: IntType): boolean => t[0] === "i";
const widthOf = (t: IntType): number => Number(t.slice(1));
const minOf = (t: IntType): bigint => (isSigned(t) ? -(1n << (BigInt(widthOf(t)) - 1n)) : 0n);
const maxOf = (t: IntType): bigint => (isSigned(t) ? (1n << (BigInt(widthOf(t)) - 1n)) - 1n : (1n << BigInt(widthOf(t))) - 1n);
const fits = (v: bigint, t: IntType): boolean => v >= minOf(t) && v <= maxOf(t);
const decode = (t: IntType, bits: bigint): bigint => {
  const w = BigInt(widthOf(t));
  const mask = (1n << w) - 1n;
  const x = bits & mask;
  return isSigned(t) && (x >> (w - 1n)) & 1n ? x - (1n << w) : x;
};

type Expr = { kind: "lit"; value: bigint } | { kind: "bin"; op: string; left: Expr; right: Expr };

const OPS = ["add!", "sub!", "mul!", "div!", "and", "or", "xor", "shl", "shr"] as const;

function genExpr(rng: () => number, t: IntType, depth: number): Expr {
  if (depth <= 0 || rng() % 100 < 30) {
    const min = minOf(t);
    const max = maxOf(t);
    const edges = [min, min + 1n, -1n, 0n, 1n, 2n, 3n, max - 1n, max];
    const usable = edges.filter((v) => fits(v, t));
    if (rng() % 2 === 0) return { kind: "lit", value: usable[rng() % usable.length]! };
    const span = max - min + 1n;
    const pick = span > 1000n ? BigInt(rng() % 1000) : BigInt(rng()) % span;
    const v = min + (pick < 0n ? -pick : pick);
    return { kind: "lit", value: fits(v, t) ? v : 0n };
  }
  const op = OPS[rng() % OPS.length]!;
  if (op === "shl" || op === "shr") {
    const count = BigInt(rng() % (widthOf(t) + 1));
    return { kind: "bin", op, left: genExpr(rng, t, depth - 1), right: { kind: "lit", value: count } };
  }
  return { kind: "bin", op, left: genExpr(rng, t, depth - 1), right: genExpr(rng, t, depth - 1) };
}

type EvalResult = { value: bigint } | { trap: number };

function applyOp(t: IntType, op: string, a: bigint, b: bigint): EvalResult {
  switch (op) {
    case "add!": {
      const r = a + b;
      return fits(r, t) ? { value: r } : { trap: TRAP.OVERFLOW };
    }
    case "sub!": {
      const r = a - b;
      return fits(r, t) ? { value: r } : { trap: TRAP.OVERFLOW };
    }
    case "mul!": {
      const r = a * b;
      return fits(r, t) ? { value: r } : { trap: TRAP.OVERFLOW };
    }
    case "div!": {
      if (b === 0n) return { trap: TRAP.DIVZERO };
      if (isSigned(t) && a === minOf(t) && b === -1n) return { trap: TRAP.OVERFLOW };
      const r = a / b;
      return fits(r, t) ? { value: r } : { trap: TRAP.OVERFLOW };
    }
    case "and":
      return { value: decode(t, a & b) };
    case "or":
      return { value: decode(t, a | b) };
    case "xor":
      return { value: decode(t, a ^ b) };
    case "shl": {
      if (b < 0n || b >= BigInt(widthOf(t))) return { trap: TRAP.SHIFT };
      const r = a << b;
      return fits(r, t) ? { value: r } : { trap: TRAP.OVERFLOW };
    }
    case "shr": {
      if (b < 0n || b >= BigInt(widthOf(t))) return { trap: TRAP.SHIFT };
      const r = isSigned(t) ? a >> b : (a & maxOf(t)) >> b;
      return { value: r };
    }
    default:
      throw new Error(`unexpected op ${op}`);
  }
}

function evalExpr(e: Expr, t: IntType): EvalResult {
  if (e.kind === "lit") return { value: e.value };
  const l = evalExpr(e.left, t);
  if ("trap" in l) return l;
  const r = evalExpr(e.right, t);
  if ("trap" in r) return r;
  return applyOp(t, e.op, l.value, r.value);
}

function emitExpr(e: Expr, t: IntType, lines: string[], counter: { n: number }): string {
  if (e.kind === "lit") {
    const name = `v${counter.n++}`;
    lines.push(`${e.value}:${t} >> bind >> ${name}`);
    return name;
  }
  const l = emitExpr(e.left, t, lines, counter);
  const r = emitExpr(e.right, t, lines, counter);
  const name = `v${counter.n++}`;
  lines.push(`${l}, ${r} >> ${e.op} >> ${name}`);
  return name;
}

interface OracleCase {
  source: string;
  kind: "result" | "trap";
  expected: number;
  description: string;
}

function oracleCases(count: number): OracleCase[] {
  const rng = xorshift(0x9e3779b9);
  const out: OracleCase[] = [];
  for (let i = 0; i < count; i += 1) {
    const t = INT_TYPES[i % INT_TYPES.length]!;
    const depth = 2 + (rng() % 2);
    const tree = genExpr(rng, t, depth);
    const lines = ["[[start]]"];
    const counter = { n: 0 };
    const root = emitExpr(tree, t, lines, counter);
    const ev = evalExpr(tree, t);
    if ("trap" in ev) {
      lines.push("0:u64 >> !exit", "[[end]]", "");
      out.push({
        source: lines.join("\n"),
        kind: "trap",
        expected: ev.trap,
        description: `${t} expression traps with ${ev.trap}`,
      });
      continue;
    }
    const b = biasedValue(ev.value, isSigned(t));
    if (b !== null) {
      let operand = root;
      if (t !== "u64" && t !== "i64") {
        const wide = isSigned(t) ? "i64" : "u64";
        const w = `v${counter.n++}`;
        lines.push(`${root} >> ${isSigned(t) ? "sext" : "zext"} ${wide} >> ${w}`);
        operand = w;
      }
      const wide = isSigned(t) ? "i64" : "u64";
      lines.push(`${operand}, ${b.bias}:${wide} >> add! >> out`, "out >> !exit", "[[end]]", "");
      out.push({
        source: lines.join("\n"),
        kind: "result",
        expected: b.expected,
        description: `${t} expression = ${ev.value} (biased to ${b.expected})`,
      });
    } else {
      lines.push(
        `${root}, ${ev.value}:${t} >> eq >> ok`,
        "ok >> fork >> pass, fail",
        "[[pass]]",
        `  ${PASS_CODE}:u64 >> out`,
        "[[end]]",
        "[[fail]]",
        `  ${FAIL_CODE}:u64 >> out`,
        "[[end]]",
        "out >> !exit",
        "[[end]]",
        "",
      );
      out.push({
        source: lines.join("\n"),
        kind: "result",
        expected: PASS_CODE,
        description: `${t} expression = ${ev.value} (compare-fork)`,
      });
    }
  }
  return out;
}

// --- driver -------------------------------------------------------------------

export function runFuzz(malformedCount = 220, oracleCount = 120): FuzzReport {
  const report: FuzzReport = {
    malformedPassed: 0,
    malformedFailed: 0,
    oraclePassed: 0,
    oracleFailed: 0,
    compiled: 0,
    diagnostics: 0,
    runtimeTimeouts: 0,
    failures: [],
  };

  // Part A: malformed input.
  const inputs = malformedInputs(malformedCount);
  for (let i = 0; i < inputs.length; i += 1) {
    const { label, source } = inputs[i]!;
    const fail = (why: string): void => {
      report.malformedFailed += 1;
      report.failures.push(`malformed ${label}: ${why}\n     source: ${JSON.stringify(source.slice(0, 160))}`);
    };
    const w = runWorker(source, label, i);
    if (w.error || !w.report) {
      fail(w.error ?? "no worker report");
      continue;
    }
    const rep = w.report;
    if (rep.raw.ok !== rep.linux.ok) {
      fail("profiles disagree: one compiled, the other did not");
      continue;
    }
    if (!rep.raw.ok) {
      if (rep.raw.error.kind !== "CompileError") {
        fail(`uncaught ${rep.raw.error.name}: ${rep.raw.error.message}`);
        continue;
      }
      const bad = validateDiags(rep.raw.error.diags, source, rep.raw.error.format, label);
      if (bad !== null) {
        fail(bad);
        continue;
      }
      const badLinux = validateDiags(rep.linux.error.diags, source, rep.linux.error.format, label);
      if (badLinux !== null) {
        fail(`linux profile: ${badLinux}`);
        continue;
      }
      if (JSON.stringify(rep.raw.error.diags) !== JSON.stringify(rep.linux.error.diags)) {
        fail("profiles produced different diagnostics");
        continue;
      }
      report.diagnostics += 1;
      report.malformedPassed += 1;
      continue;
    }
    const run = checkCompiledPair(rep, w.rawPath!, w.elfPath!);
    if (run.timeout) {
      report.runtimeTimeouts += 1;
      report.malformedPassed += 1;
      continue;
    }
    if (run.error) {
      fail(run.error);
      continue;
    }
    report.compiled += 1;
    report.malformedPassed += 1;
  }

  // Part B: expression oracle.
  const exprCases = oracleCases(oracleCount);
  for (let i = 0; i < exprCases.length; i += 1) {
    const c = exprCases[i]!;
    const label = `expr-${i}.argus`;
    const fail = (why: string): void => {
      report.oracleFailed += 1;
      report.failures.push(`oracle ${label} (${c.description}): ${why}\n     source: ${JSON.stringify(c.source)}`);
    };
    const why = validateExpectation(c.kind, c.expected);
    if (why !== null) {
      fail(`case declaration rejected by the oracle: ${why}`);
      continue;
    }
    const w = runWorker(c.source, label, 1000 + i);
    if (w.error || !w.report) {
      fail(w.error ?? "no worker report");
      continue;
    }
    const rep = w.report;
    if (!rep.raw.ok || !rep.linux.ok) {
      const e = rep.raw.ok ? rep.linux.error : rep.raw.error;
      fail(`expected a compiled program, got ${e.kind === "CompileError" ? e.format : `${e.name}: ${e.message}`}`);
      continue;
    }
    const run = checkCompiledPair(rep, w.rawPath!, w.elfPath!);
    if (run.timeout) {
      fail("generated expression program did not finish (unexpected loop)");
      continue;
    }
    if (run.error) {
      fail(run.error);
      continue;
    }
    if (run.rawResult !== c.expected) {
      fail(`expected raw result ${c.expected}, observed ${run.rawResult}`);
      continue;
    }
    report.oraclePassed += 1;
  }

  return report;
}
