#!/usr/bin/env bun
// ARGUS conformance suite runner.
//
//   bun run conformance/runner.ts            # everything
//   bun run conformance/runner.ts --no-fuzz  # skip the fuzz pass
//   bun run conformance/runner.ts --fuzz-only
//
// Primary oracle: the raw freestanding profile, whose rax result is observed
// in full through the test-only loader. Cross-check: the Linux ELF profile,
// whose process exit status is the low 8 bits of the same result.
//
// Every positive expectation is validated before it runs: a case that cannot
// distinguish a trap (64..127) from an ordinary result is rejected as a suite
// error, not counted as a pass.

import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";
import {
  runLinuxElf,
  runRawImage,
  validateExpectation,
  biasedValue,
  type ExpectedKind,
} from "./oracle";
import { positiveCases } from "./cases/positive";
import { negativeCases, type NegativeCase } from "./cases/negative";
import { regressionNegativeCases, regressionPositiveCases } from "./cases/regressions";
import { runFuzz } from "./fuzz";

const args = process.argv.slice(2);
const fuzzOnly = args.includes("--fuzz-only");
const noFuzz = args.includes("--no-fuzz");

let passed = 0;
let failed = 0;
const failures: string[] = [];
let knownOpenFailed = 0;

function ok(name: string, detail = ""): void {
  passed += 1;
  console.log(`ok   ${name}${detail ? `  (${detail})` : ""}`);
}

function bad(name: string, detail: string, knownOpen?: string): void {
  failed += 1;
  if (knownOpen) knownOpenFailed += 1;
  const suffix = knownOpen ? ` [known open: ${knownOpen}]` : "";
  failures.push(`${name}${suffix}: ${detail}`);
  console.log(`FAIL ${name}${suffix}\n     ${detail.replace(/\n/g, "\n     ")}`);
}

// --- oracle self-check: the runner must reject unbanded expectations ---------

function oracleSelfCheck(): void {
  const expectations: [ExpectedKind, number, boolean][] = [
    ["result", 70, false], // an ordinary result in the trap band
    ["result", 1094, false], // 1094 & 0xff == 70: Linux cross-check ambiguous
    ["result", 1000, false], // not biased above 1000
    ["result", 42, false], // unbanded
    ["result", 1001, true],
    ["result", 1324, true],
    ["result", 1234, true],
    ["trap", 70, true],
    ["trap", 73, true],
    ["trap", 74, true],
    ["trap", 1001, false], // a trap must live in 64..127
    ["trap", 0, false],
    ["status", 0, true],
    ["status", 1, true],
    ["status", 2, false],
  ];
  let selfOk = true;
  for (const [kind, expected, shouldPass] of expectations) {
    const why = validateExpectation(kind, expected);
    const accepted = why === null;
    if (accepted !== shouldPass) {
      selfOk = false;
      bad(`oracle self-check (${kind} ${expected})`, `accepted=${accepted}, expected accepted=${shouldPass}${why ? ` (${why})` : ""}`);
    }
  }
  // biasedValue must never produce an expectation the oracle would reject.
  const samples: [bigint, boolean][] = [
    [0n, false],
    [42n, false],
    [255n, false],
    [42n, true],
    [-50n, true],
    [65000n, false],
    [300n, true],
  ];
  for (const [v, signed] of samples) {
    const b = biasedValue(v, signed);
    if (b === null) {
      selfOk = false;
      bad("oracle self-check (bias)", `biasedValue(${v}, signed=${signed}) returned null`);
      continue;
    }
    const why = validateExpectation("result", b.expected);
    if (why !== null) {
      selfOk = false;
      bad("oracle self-check (bias)", `biasedValue(${v}, signed=${signed}) -> ${b.expected}: ${why}`);
    }
  }
  if (selfOk) ok("oracle self-check: unbanded/trap-ambiguous expectations rejected");
}

// --- positive cases -----------------------------------------------------------

interface PositiveLike {
  name: string;
  source: string;
  kind: ExpectedKind;
  expected: number;
}

function runPositive(c: PositiveLike): void {
  const why = validateExpectation(c.kind, c.expected);
  if (why !== null) {
    bad(c.name, `case rejected by the oracle: ${why}`);
    return;
  }
  const file = `${c.name.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "")}.argus`;

  let image: Uint8Array;
  try {
    const raw = compile(c.source, file, "raw");
    if (raw.image === null) {
      bad(c.name, "raw profile produced no image");
      return;
    }
    image = raw.image;
  } catch (err) {
    const msg = err instanceof CompileError ? err.format() : `${(err as Error).name}: ${(err as Error).message}`;
    bad(c.name, `raw compile failed: ${msg}`);
    return;
  }

  const rawRun = runRawImage(image, 4_000);
  if (rawRun.error) {
    bad(c.name, `raw oracle failed: ${rawRun.error}`);
    return;
  }
  if (rawRun.result !== c.expected) {
    bad(c.name, `raw oracle: expected ${c.expected}, observed ${rawRun.result}`);
    return;
  }

  let elf: Uint8Array;
  try {
    const linux = compile(c.source, file, "linux");
    if (linux.elf === null) {
      bad(c.name, "linux profile produced no ELF");
      return;
    }
    elf = linux.elf;
  } catch (err) {
    const msg = err instanceof CompileError ? err.format() : `${(err as Error).name}: ${(err as Error).message}`;
    bad(c.name, `linux compile failed: ${msg}`);
    return;
  }
  const linuxRun = runLinuxElf(elf, 4_000);
  if (linuxRun.error) {
    bad(c.name, `linux cross-check failed: ${linuxRun.error}`);
    return;
  }
  const expectedExit = c.expected & 0xff;
  if (linuxRun.exitCode !== expectedExit) {
    bad(c.name, `linux cross-check: expected exit ${expectedExit} (from raw ${c.expected} & 0xff), observed ${linuxRun.exitCode}`);
    return;
  }
  ok(c.name, `raw=${rawRun.result}, linux=${linuxRun.exitCode}`);
}

// --- negative cases -----------------------------------------------------------

function checkDiagsLocated(
  diags: { line: number; col: number; message: string }[],
  source: string,
  format: string,
  file: string,
): string | null {
  if (diags.length === 0) return "CompileError carried no diagnostics";
  const lines = source.split("\n");
  for (const d of diags) {
    if (!Number.isInteger(d.line) || !Number.isInteger(d.col) || d.line < 1 || d.col < 1) {
      return `unlocated diagnostic: ${JSON.stringify(d)}`;
    }
    if (d.line > lines.length) return `diagnostic line ${d.line} beyond source (${lines.length} lines)`;
    const len = lines[d.line - 1]!.length;
    if (d.col > len + 1) return `diagnostic column ${d.col} beyond line length ${len} at line ${d.line}`;
    if (typeof d.message !== "string" || d.message.length === 0) return "diagnostic with empty message";
    if (/internal compiler error|internal:/i.test(d.message)) return `internal error leaked: ${d.message}`;
    const expected = `${file}:${d.line}:${d.col}: error: ${d.message}`;
    if (!format.includes(expected)) return `format mismatch: expected '${expected}' in '${format}'`;
  }
  return null;
}

function runNegative(c: NegativeCase): void {
  const file = `${c.name.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "")}.argus`;
  let matched = false;
  let lastDetail = "";

  for (const profile of ["raw", "linux"] as const) {
    try {
      compile(c.source, file, profile);
      bad(c.name, `${profile} profile compiled successfully but the program must be rejected`, c.knownOpen);
      return;
    } catch (err) {
      if (!(err instanceof CompileError)) {
        bad(c.name, `not a located diagnostic (${profile}): ${(err as Error).name}: ${(err as Error).message}`, c.knownOpen);
        return;
      }
      const format = err.format();
      const located = checkDiagsLocated(err.diags, c.source, format, file);
      if (located !== null) {
        bad(c.name, `${profile} profile: ${located}`, c.knownOpen);
        return;
      }
      const hit = err.diags.find(
        (d) => d.line === c.line && d.col === c.col && d.message.includes(c.message),
      );
      if (hit) {
        matched = true;
      } else {
        lastDetail = `${profile} profile expected ${c.line}:${c.col} /${c.message}/, got: ${err.diags
          .map((d) => `${d.line}:${d.col}: ${d.message}`)
          .join(" | ")}`;
      }
    }
  }
  if (matched) {
    ok(c.name, `${c.line}:${c.col}`);
  } else {
    bad(c.name, lastDetail, c.knownOpen);
  }
}

// --- run ----------------------------------------------------------------------

const started = Date.now();

if (!fuzzOnly) {
  oracleSelfCheck();

  console.log("\n# positive cases (raw oracle + Linux cross-check)");
  for (const c of positiveCases()) runPositive(c);
  for (const c of regressionPositiveCases()) runPositive(c);

  console.log("\n# negative cases (exact line:column diagnostics)");
  for (const c of negativeCases()) runNegative(c);
  for (const c of regressionNegativeCases()) runNegative(c);
}

let fuzzReport: ReturnType<typeof runFuzz> | null = null;
if (!noFuzz) {
  console.log("\n# fuzz pass (malformed input + expression oracle)");
  fuzzReport = runFuzz();
  passed += fuzzReport.malformedPassed + fuzzReport.oraclePassed;
  failed += fuzzReport.malformedFailed + fuzzReport.oracleFailed;
  for (const f of fuzzReport.failures) failures.push(f);
  console.log(
    `ok   fuzz: ${fuzzReport.malformedPassed} malformed inputs (${fuzzReport.diagnostics} diagnostics, ${fuzzReport.compiled} compiled, ${fuzzReport.runtimeTimeouts} runtime timeouts), ${fuzzReport.oraclePassed} expression-oracle cases`,
  );
  if (fuzzReport.malformedFailed + fuzzReport.oracleFailed > 0) {
    console.log(
      `FAIL fuzz: ${fuzzReport.malformedFailed} malformed failures, ${fuzzReport.oracleFailed} expression-oracle failures`,
    );
    for (const f of fuzzReport.failures) console.log(`     ${f.replace(/\n/g, "\n     ")}`);
  }
}

console.log(`\n${passed} passed, ${failed} failed${knownOpenFailed > 0 ? ` (${knownOpenFailed} known open defect)` : ""} in ${Date.now() - started} ms`);
if (failures.length > 0) {
  console.log("\nFailures:");
  for (const f of failures) console.log(`- ${f}`);
}
process.exit(failed === 0 ? 0 : 1);
