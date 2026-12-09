#!/usr/bin/env bun
// ARGUS — integer surface conformance tests.
//
//   bun run test/int-tests.ts
//
// Every positive case is compiled to a native ELF, written to disk and
// *executed*: the program compares its own result against the expected value
// and turns that comparison into the process exit status, so a wrong answer is
// a failing process, not a passing one. Overflow, division by zero, an
// out-of-range shift and an out-of-range trunc! are observed as the distinct
// exit codes 70/71/72/73 — an error, never a crash. Negative cases must be
// rejected at compile time with a located diagnostic.
//
// A short raw-profile section repeats the error codes through the freestanding
// loader (test-only C harness) to show the checked surface does not depend on
// the Linux profile.

import { chmodSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-int-"));

const OVERFLOW = 70;
const DIVZERO = 71;
const SHIFT = 72;
const CONVERT = 73;

let passed = 0;
let failed = 0;

function ok(name: string, detail = ""): void {
  passed += 1;
  console.log(`ok   ${name}${detail ? `  (${detail})` : ""}`);
}

function bad(name: string, detail: string): void {
  failed += 1;
  console.log(`FAIL ${name}\n     ${detail}`);
}

function build(name: string, source: string): { path: string; elf: Uint8Array } | null {
  const safe = name.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "");
  const path = join(OUT, `${safe}.bin`);
  try {
    const { elf } = compile(source, `${name}.argus`);
    writeFileSync(path, elf);
    chmodSync(path, 0o755);
    return { path, elf };
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
    return null;
  }
}

/** Compile, run, and require the given process exit status. */
function runExit(name: string, source: string, expectedExit: number): void {
  const built = build(name, source);
  if (!built) return;

  const magic = Array.from(built.elf.slice(0, 4)).map((b) => b.toString(16).padStart(2, "0")).join(" ");
  if (magic !== "7f 45 4c 46") {
    bad(name, `not an ELF image (magic ${magic})`);
    return;
  }
  // W^X: the single PT_LOAD program header must not be writable.
  const flags = built.elf[68]! | (built.elf[69]! << 8) | (built.elf[70]! << 16) | (built.elf[71]! << 24);
  if ((flags & 0x2) !== 0) {
    bad(name, `program header is writable (flags 0x${flags.toString(16)}) — W^X is required`);
    return;
  }

  const proc = Bun.spawnSync([built.path], { stdout: "pipe", stderr: "pipe" });
  if (proc.signalCode) {
    bad(name, `process died with signal ${proc.signalCode} — a runtime error must not crash`);
    return;
  }
  if (proc.exitCode === expectedExit) {
    ok(name, `exit ${proc.exitCode}`);
  } else {
    bad(name, `expected exit ${expectedExit}, got ${proc.exitCode}`);
  }
}

/** `expr` must produce `v`; the program exits 0 when v == expected, 1 otherwise. */
function value(name: string, expr: string, expected: string, type: string): void {
  runExit(
    name,
    `[[start]]
${expr}
v, ${expected}:${type} >> eq >> match
match >> status >> outcome
outcome >> !exit
[[end]]
`,
    0,
  );
}

/** `expr` must produce a bool `v`; exit 0 when true, 1 when false. */
function truth(name: string, expr: string, expected: boolean): void {
  runExit(
    name,
    `[[start]]
${expr}
v >> status >> outcome
outcome >> !exit
[[end]]
`,
    expected ? 0 : 1,
  );
}

function reject(name: string, source: string, expected: RegExp): void {
  try {
    compile(source, `${name}.argus`);
    bad(name, "compiled successfully but should have been rejected");
  } catch (err) {
    if (!(err instanceof CompileError)) {
      bad(name, `wrong error type: ${(err as Error).message}`);
      return;
    }
    const text = err.format();
    if (expected.test(text)) ok(name, text.split("\n")[0]);
    else bad(name, `error did not match ${expected}:\n     ${text.replace(/\n/g, "\n     ")}`);
  }
}

const bin = (a: string, b: string, t: string, op: string, out = "v"): string =>
  `${a}:${t}, ${b}:${t} >> ${op} >> ${out}`;

// --- checked arithmetic, every width and signedness --------------------------

interface ArithCase {
  type: string;
  add: [string, string, string][]; // [a, b, a+b]
  sub: [string, string, string][];
  mul: [string, string, string][];
  div: [string, string, string][]; // truncating toward zero
  over: string[]; // expressions that must report overflow (70)
  divZero: string[];
}

const ARITH: ArithCase[] = [
  {
    type: "u8",
    add: [["100", "50", "150"], ["255", "0", "255"], ["7", "200", "207"]],
    sub: [["200", "100", "100"], ["0", "0", "0"], ["255", "255", "0"]],
    mul: [["16", "15", "240"], ["255", "1", "255"], ["0", "255", "0"]],
    div: [["250", "7", "35"], ["255", "255", "1"], ["0", "5", "0"]],
    over: [
      "200:u8, 100:u8 >> add!",
      "255:u8, 1:u8 >> add!",
      "0:u8, 1:u8 >> sub!",
      "16:u8, 16:u8 >> mul!",
      "255:u8, 2:u8 >> mul!",
    ],
    divZero: ["5:u8, 0:u8 >> div!"],
  },
  {
    type: "u16",
    add: [["60000", "5000", "65000"], ["65535", "0", "65535"]],
    sub: [["65535", "1", "65534"], ["0", "0", "0"]],
    mul: [["256", "255", "65280"], ["65535", "1", "65535"]],
    div: [["65000", "7", "9285"], ["65535", "65535", "1"]],
    over: [
      "65535:u16, 1:u16 >> add!",
      "0:u16, 1:u16 >> sub!",
      "256:u16, 256:u16 >> mul!",
      "65535:u16, 2:u16 >> mul!",
    ],
    divZero: ["65000:u16, 0:u16 >> div!"],
  },
  {
    type: "u32",
    add: [["4000000000", "294967295", "4294967295"], ["4294967294", "1", "4294967295"]],
    sub: [["4294967295", "1", "4294967294"], ["0", "0", "0"]],
    mul: [["65536", "65535", "4294901760"], ["4294967295", "1", "4294967295"]],
    div: [["4000000000", "3", "1333333333"], ["4294967295", "4294967295", "1"]],
    over: [
      "4294967295:u32, 1:u32 >> add!",
      "0:u32, 1:u32 >> sub!",
      "65536:u32, 65536:u32 >> mul!",
    ],
    divZero: ["4000000000:u32, 0:u32 >> div!"],
  },
  {
    type: "u64",
    add: [
      ["18446744073709551614", "1", "18446744073709551615"],
      ["18446744073709551615", "0", "18446744073709551615"],
    ],
    sub: [
      ["18446744073709551615", "18446744073709551615", "0"],
      ["18446744073709551615", "1", "18446744073709551614"],
    ],
    mul: [
      ["4294967296", "4294967295", "18446744069414584320"],
      ["18446744073709551615", "1", "18446744073709551615"],
    ],
    div: [["18446744073709551615", "2", "9223372036854775807"]],
    over: [
      "18446744073709551615:u64, 1:u64 >> add!",
      "0:u64, 1:u64 >> sub!",
      "4294967296:u64, 4294967296:u64 >> mul!",
    ],
    divZero: ["18446744073709551615:u64, 0:u64 >> div!"],
  },
  {
    type: "i8",
    add: [["-100", "50", "-50"], ["127", "0", "127"], ["-128", "0", "-128"]],
    sub: [["-100", "28", "-128"], ["127", "127", "0"], ["-1", "127", "-128"]],
    mul: [["-16", "8", "-128"], ["-1", "127", "-127"], ["11", "11", "121"]],
    div: [["-100", "7", "-14"], ["127", "-1", "-127"], ["-128", "2", "-64"]],
    over: [
      "100:i8, 100:i8 >> add!",
      "127:i8, 1:i8 >> add!",
      "-128:i8, -1:i8 >> add!",
      "-100:i8, 100:i8 >> sub!",
      "100:i8, -100:i8 >> sub!",
      "-16:i8, 9:i8 >> mul!",
      "16:i8, 8:i8 >> mul!",
      "-128:i8, -1:i8 >> div!",
    ],
    divZero: ["-100:i8, 0:i8 >> div!"],
  },
  {
    type: "i16",
    add: [["-30000", "2000", "-28000"], ["32767", "0", "32767"]],
    sub: [["-32768", "0", "-32768"], ["-32768", "-1", "-32767"], ["-1", "32767", "-32768"]],
    mul: [["-256", "128", "-32768"], ["-1", "32767", "-32767"]],
    div: [["-30000", "7", "-4285"], ["-32768", "2", "-16384"]],
    over: [
      "30000:i16, 30000:i16 >> add!",
      "-30000:i16, -30000:i16 >> add!",
      "-30000:i16, 30000:i16 >> sub!",
      "-256:i16, 129:i16 >> mul!",
      "-32768:i16, -1:i16 >> div!",
    ],
    divZero: ["-30000:i16, 0:i16 >> div!"],
  },
  {
    type: "i32",
    add: [["-2000000000", "1000000000", "-1000000000"], ["2147483647", "0", "2147483647"]],
    sub: [["0", "2147483647", "-2147483647"], ["2000000000", "-1", "2000000001"], ["-2147483648", "0", "-2147483648"]],
    mul: [["-65536", "32768", "-2147483648"], ["-1", "2147483647", "-2147483647"]],
    div: [["-2000000000", "3", "-666666666"], ["-2147483648", "2", "-1073741824"]],
    over: [
      "2000000000:i32, 2000000000:i32 >> add!",
      "-2000000000:i32, -2000000000:i32 >> add!",
      "-2000000000:i32, 2000000000:i32 >> sub!",
      "-65536:i32, 32769:i32 >> mul!",
      "-2147483648:i32, -1:i32 >> div!",
    ],
    divZero: ["-2000000000:i32, 0:i32 >> div!"],
  },
  {
    type: "i64",
    add: [
      ["9223372036854775806", "1", "9223372036854775807"],
      ["-9223372036854775808", "0", "-9223372036854775808"],
    ],
    sub: [
      ["-9223372036854775808", "-1", "-9223372036854775807"],
      ["0", "9223372036854775807", "-9223372036854775807"],
    ],
    mul: [
      ["4294967296", "2147483647", "9223372032559808512"],
      ["-1", "9223372036854775807", "-9223372036854775807"],
    ],
    div: [
      ["9223372036854775807", "2", "4611686018427387903"],
      ["-9223372036854775808", "2", "-4611686018427387904"],
    ],
    over: [
      "9223372036854775807:i64, 1:i64 >> add!",
      "-9223372036854775808:i64, -1:i64 >> add!",
      "9223372036854775807:i64, -1:i64 >> sub!",
      "4294967296:i64, 4294967296:i64 >> mul!",
      "-9223372036854775808:i64, -1:i64 >> div!",
    ],
    divZero: ["9223372036854775807:i64, 0:i64 >> div!"],
  },
];

for (const c of ARITH) {
  const t = c.type;
  for (const [i, [a, b, r]] of c.add.entries()) {
    value(`${t} add! ${a} + ${b}`, bin(a, b, t, "add!"), r, t);
  }
  for (const [i, [a, b, r]] of c.sub.entries()) {
    value(`${t} sub! ${a} - ${b}`, bin(a, b, t, "sub!"), r, t);
  }
  for (const [i, [a, b, r]] of c.mul.entries()) {
    value(`${t} mul! ${a} * ${b}`, bin(a, b, t, "mul!"), r, t);
  }
  for (const [i, [a, b, r]] of c.div.entries()) {
    value(`${t} div! ${a} / ${b}`, bin(a, b, t, "div!"), r, t);
  }
  for (const expr of c.over) {
    runExit(`${t} overflow: ${expr} -> ${OVERFLOW}`, `[[start]]
${expr} >> v
v, 0:${t} >> eq >> z
z >> status >> o
o >> !exit
[[end]]
`, OVERFLOW);
  }
  for (const expr of c.divZero) {
    runExit(`${t} division by zero: ${expr} -> ${DIVZERO}`, `[[start]]
${expr} >> v
v, 0:${t} >> eq >> z
z >> status >> o
o >> !exit
[[end]]
`, DIVZERO);
  }
}

// --- comparisons, signed and unsigned ---------------------------------------

const CMP_PAIRS: [string, string, string][] = [
  ["u8", "0", "0"],
  ["u8", "200", "100"],
  ["u8", "100", "200"],
  ["u16", "65535", "0"],
  ["u16", "300", "65535"],
  ["u32", "4294967295", "4294967294"],
  ["u32", "1", "4294967295"],
  ["u64", "18446744073709551615", "0"],
  ["u64", "4294967296", "4294967295"],
  ["i8", "-128", "127"],
  ["i8", "-1", "0"],
  ["i8", "127", "127"],
  ["i16", "-32768", "32767"],
  ["i16", "-1", "1"],
  ["i32", "-2147483648", "2147483647"],
  ["i32", "0", "-1"],
  ["i64", "-9223372036854775808", "9223372036854775807"],
  ["i64", "-1", "-2"],
];

for (const [t, a, b] of CMP_PAIRS) {
  const av = BigInt(a);
  const bv = BigInt(b);
  const expected: Record<string, boolean> = {
    eq: av === bv,
    lt: av < bv,
    le: av <= bv,
    gt: av > bv,
    ge: av >= bv,
  };
  for (const op of ["eq", "lt", "le", "gt", "ge"]) {
    truth(`${t} ${a} ${op} ${b} is ${expected[op]}`, `${a}:${t}, ${b}:${t} >> ${op} >> v`, expected[op]!);
  }
}

// --- bitwise and shifts ------------------------------------------------------

const widthOf = (t: string): number => Number(t.slice(1));
const isSigned = (t: string): boolean => t[0] === "i";

/** Decode a width-sized bit pattern back to the value the type denotes. */
function decode(t: string, bits: bigint): bigint {
  const w = BigInt(widthOf(t));
  const mask = (1n << w) - 1n;
  const x = bits & mask;
  return isSigned(t) && (x >> (w - 1n)) & 1n ? x - (1n << w) : x;
}

const BIT_PAIRS: [string, string, string][] = [
  ["u8", "200", "100"],
  ["u16", "60000", "12345"],
  ["u32", "4000000000", "123456789"],
  ["u64", "18446744073709551615", "123456789"],
  ["i8", "-16", "3"],
  ["i16", "-32768", "255"],
  ["i32", "-2147483648", "65535"],
  ["i64", "-1", "9223372036854775807"],
];

for (const [t, a, b] of BIT_PAIRS) {
  const av = BigInt(a);
  const bv = BigInt(b);
  const cases: [string, bigint][] = [
    ["and", av & bv],
    ["or", av | bv],
    ["xor", av ^ bv],
  ];
  for (const [op, bits] of cases) {
    value(`${t} ${op} ${a},${b}`, bin(a, b, t, op), decode(t, bits).toString(), t);
  }
}

interface ShiftCase {
  type: string;
  op: "shl" | "shr";
  value: string;
  count: string;
  expected: string;
}

const SHIFTS: ShiftCase[] = [
  { type: "u8", op: "shl", value: "1", count: "7", expected: "128" },
  { type: "u8", op: "shr", value: "200", count: "1", expected: "100" },
  { type: "u16", op: "shl", value: "1", count: "15", expected: "32768" },
  { type: "u16", op: "shr", value: "65535", count: "4", expected: "4095" },
  { type: "u32", op: "shl", value: "1", count: "31", expected: "2147483648" },
  { type: "u32", op: "shr", value: "4294967295", count: "8", expected: "16777215" },
  { type: "u64", op: "shl", value: "1", count: "63", expected: "9223372036854775808" },
  { type: "u64", op: "shr", value: "18446744073709551615", count: "1", expected: "9223372036854775807" },
  { type: "i8", op: "shl", value: "1", count: "6", expected: "64" },
  { type: "i8", op: "shr", value: "-128", count: "1", expected: "-64" },
  { type: "i16", op: "shl", value: "1", count: "14", expected: "16384" },
  { type: "i16", op: "shr", value: "-32768", count: "4", expected: "-2048" },
  { type: "i32", op: "shl", value: "1", count: "30", expected: "1073741824" },
  { type: "i32", op: "shr", value: "-2147483648", count: "8", expected: "-8388608" },
  { type: "i64", op: "shl", value: "1", count: "62", expected: "4611686018427387904" },
  { type: "i64", op: "shr", value: "-9223372036854775808", count: "1", expected: "-4611686018427387904" },
  { type: "u8", op: "shl", value: "0", count: "7", expected: "0" },
  { type: "i64", op: "shl", value: "-1", count: "1", expected: "-2" },
];

for (const s of SHIFTS) {
  value(`${s.type} ${s.op} ${s.value} by ${s.count}`, bin(s.value, s.count, s.type, s.op), s.expected, s.type);
}

// shl out of range for the type -> overflow (70)
const SHL_OVERFLOW: [string, string, string][] = [
  ["u8", "128", "1"],
  ["u16", "32768", "1"],
  ["u32", "2147483648", "1"],
  ["u64", "9223372036854775808", "1"],
  ["i8", "64", "1"],
  ["i16", "16384", "1"],
  ["i32", "1073741824", "1"],
  ["i64", "4611686018427387904", "1"],
];
for (const [t, v, n] of SHL_OVERFLOW) {
  runExit(`${t} shl ${v} by ${n} overflow -> ${OVERFLOW}`, `[[start]]
${v}:${t}, ${n}:${t} >> shl >> r
r, 0:${t} >> eq >> z
z >> status >> o
o >> !exit
[[end]]
`, OVERFLOW);
}

// a shift count at or past the width is a width error, not a silent mask
const SHIFT_COUNT: [string, string, string][] = [
  ["u8", "1", "8"],
  ["u8", "1", "200"],
  ["u16", "1", "16"],
  ["u32", "1", "32"],
  ["u64", "1", "64"],
  ["i8", "1", "8"],
  ["i16", "1", "16"],
  ["i32", "1", "32"],
  ["i64", "1", "64"],
];
for (const [t, v, n] of SHIFT_COUNT) {
  for (const op of ["shl", "shr"]) {
    runExit(`${t} ${op} by ${n} (width) -> ${SHIFT}`, `[[start]]
${v}:${t}, ${n}:${t} >> ${op} >> r
r, 0:${t} >> eq >> z
z >> status >> o
o >> !exit
[[end]]
`, SHIFT);
  }
}

// --- explicit conversions ----------------------------------------------------

// Widening: value preserved exactly, at every step.
const WIDEN: [string, string, string, string][] = [
  ["u8", "200", "zext", "u16"],
  ["u8", "255", "zext", "u32"],
  ["u8", "255", "zext", "u64"],
  ["u16", "65535", "zext", "u32"],
  ["u32", "4294967295", "zext", "u64"],
  ["u8", "200", "zext", "i16"],
  ["i8", "-1", "sext", "i16"],
  ["i8", "-128", "sext", "i32"],
  ["i16", "-32768", "sext", "i64"],
  ["i32", "-2147483648", "sext", "i64"],
  ["i8", "127", "sext", "i64"],
];
for (const [src, v, op, dst] of WIDEN) {
  value(`${op} ${v}:${src} -> ${dst}`, `${v}:${src} >> ${op} ${dst} >> v`, v, dst);
}

// Narrowing with trunc!: in range it converts, out of range it reports.
const TRUNC_OK: [string, string, string][] = [
  ["u16", "200", "u8"],
  ["u64", "255", "u8"],
  ["u64", "4294967295", "u32"],
  ["i16", "-100", "i8"],
  ["i64", "-128", "i8"],
  ["i32", "100", "i8"],
  ["u32", "2147483647", "i32"],
  ["u8", "127", "i8"],
  ["i8", "100", "u8"],
  ["i64", "0", "u64"],
  ["u64", "9223372036854775807", "i64"],
];
for (const [src, v, dst] of TRUNC_OK) {
  value(`trunc! ${v}:${src} -> ${dst}`, `${v}:${src} >> trunc! ${dst} >> v`, v, dst);
}

const TRUNC_RANGE: [string, string, string][] = [
  ["u16", "300", "u8"],
  ["u16", "65535", "u8"],
  ["u64", "4294967296", "u32"],
  ["i64", "-129", "i8"],
  ["i16", "32767", "i8"],
  ["u8", "128", "i8"],
  ["i8", "-1", "u8"],
  ["i64", "-1", "u64"],
  ["u64", "9223372036854775808", "i64"],
  ["u32", "2147483648", "i32"],
  ["i32", "-1", "u32"],
];
for (const [src, v, dst] of TRUNC_RANGE) {
  runExit(`trunc! ${v}:${src} -> ${dst} out of range -> ${CONVERT}`, `[[start]]
${v}:${src} >> trunc! ${dst} >> r
r, 0:${dst} >> eq >> z
z >> status >> o
o >> !exit
[[end]]
`, CONVERT);
}

// --- types flow through regions and reenter ---------------------------------

runExit(
  "u16 parameters and result through a region call",
  `[[start]]
[[region bump : (n:u16, step:u16) -> (m:u16) !none]]
  n, step >> add! >> m
[[end]]
60000:u16, 5000:u16 >> bump >> r
r, 65000:u16 >> eq >> ok
ok >> status >> out
out >> !exit
[[end]]
`,
  0,
);

runExit(
  "i32 loop through reenter (10 x +3 = 30)",
  `[[start]]
[[region climb : (n:i32, acc:i32) -> (out:i32) !none]]
  acc, 3:i32 >> add! >> acc2
  n, 1:i32 >> add! >> n2
  n2, 10:i32 >> lt >> more
  more >> fork >> loop, done
[[loop]]
  n2, acc2 >> reenter climb
[[end]]
[[done]]
  acc2 >> out
[[end]]
[[end]]
0:i32, 0:i32 >> climb >> total
total, 30:i32 >> eq >> ok
ok >> status >> res
res >> !exit
[[end]]
`,
  0,
);

runExit(
  "u8 region call overflows inside the region -> 70",
  `[[start]]
[[region add8 : (a:u8, b:u8) -> (s:u8) !none]]
  a, b >> add! >> s
[[end]]
200:u8, 100:u8 >> add8 >> r
r, 0:u8 >> eq >> z
z >> status >> out
out >> !exit
[[end]]
`,
  OVERFLOW,
);

runExit(
  "i8 comparison drives a fork",
  `[[start]]
-5:i8, 3:i8 >> lt >> below
below >> fork >> yes, no
[[yes]]
  1:i8 >> v
[[end]]
[[no]]
  0:i8 >> v
[[end]]
v, 1:i8 >> eq >> ok
ok >> status >> out
out >> !exit
[[end]]
`,
  0,
);

// --- negative tests: rejected at compile time --------------------------------

reject(
  "add! with two widths",
  `[[start]]
1:u8, 1:u16 >> add! >> v
v >> !exit
[[end]]
`,
  /add! needs two operands of the same type, got u8 and u16/,
);

reject(
  "sub! with two widths",
  `[[start]]
1:u32, 1:u64 >> sub! >> v
v >> !exit
[[end]]
`,
  /sub! needs two operands of the same type/,
);

reject(
  "mul! with two widths",
  `[[start]]
1:i8, 1:i16 >> mul! >> v
v >> !exit
[[end]]
`,
  /mul! needs two operands of the same type/,
);

reject(
  "div! with two widths",
  `[[start]]
1:i32, 1:i64 >> div! >> v
v >> !exit
[[end]]
`,
  /div! needs two operands of the same type/,
);

reject(
  "add! on bool operands",
  `[[start]]
1:u8, 2:u8 >> eq >> b
b, b >> add! >> x
x >> !exit
[[end]]
`,
  /add! needs two integer operands, got bool and bool/,
);

reject(
  "shl with a bool shift count",
  `[[start]]
1:u8, 2:u8 >> eq >> b
1:u8, b >> shl >> x
x >> !exit
[[end]]
`,
  /shl needs two integer operands/,
);

reject(
  "lt between two widths",
  `[[start]]
1:u8, 1:u16 >> lt >> v
v >> !exit
[[end]]
`,
  /lt needs two operands of the same type/,
);

reject(
  "eq between an integer and a bool",
  `[[start]]
1:u8, 2:u8 >> eq >> b
b, 1:u8 >> eq >> c
c >> !exit
[[end]]
`,
  /eq compares two values of the same type/,
);

reject(
  "zext from a signed value",
  `[[start]]
-1:i8 >> zext i16 >> v
v >> !exit
[[end]]
`,
  /zext widens an unsigned value/,
);

reject(
  "zext to the same width",
  `[[start]]
1:u8 >> zext u8 >> v
v >> !exit
[[end]]
`,
  /zext must widen/,
);

reject(
  "zext that narrows",
  `[[start]]
1:u32 >> zext u8 >> v
v >> !exit
[[end]]
`,
  /zext must widen/,
);

reject(
  "sext from an unsigned value",
  `[[start]]
1:u8 >> sext i16 >> v
v >> !exit
[[end]]
`,
  /sext widens a signed value/,
);

reject(
  "sext to an unsigned type",
  `[[start]]
1:i8 >> sext u16 >> v
v >> !exit
[[end]]
`,
  /sext must widen to a signed type/,
);

reject(
  "sext that narrows",
  `[[start]]
1:i32 >> sext i8 >> v
v >> !exit
[[end]]
`,
  /sext must widen to a signed type/,
);

reject(
  "trunc! that widens",
  `[[start]]
1:u8 >> trunc! u16 >> v
v >> !exit
[[end]]
`,
  /trunc! narrows/,
);

reject(
  "trunc! that changes nothing",
  `[[start]]
1:u8 >> trunc! u8 >> v
v >> !exit
[[end]]
`,
  /trunc! from u8 to u8 changes nothing/,
);

reject(
  "conversion without a target type",
  `[[start]]
1:u8 >> zext >> v
v >> !exit
[[end]]
`,
  /expected a target type after 'zext'/,
);

reject(
  "conversion to a non-integer type",
  `[[start]]
1:u8 >> zext f16 >> v
v >> !exit
[[end]]
`,
  /'f16' is not an integer type/,
);

reject(
  "literal 256 does not fit u8",
  `[[start]]
256:u8 >> !exit
[[end]]
`,
  /literal 256 does not fit in u8/,
);

reject(
  "negative literal does not fit an unsigned type",
  `[[start]]
-1:u8 >> !exit
[[end]]
`,
  /literal -1 does not fit in u8/,
);

reject(
  "literal 128 does not fit i8",
  `[[start]]
128:i8 >> !exit
[[end]]
`,
  /literal 128 does not fit in i8/,
);

reject(
  "literal -129 does not fit i8",
  `[[start]]
-129:i8 >> !exit
[[end]]
`,
  /literal -129 does not fit in i8/,
);

reject(
  "literal 4294967296 does not fit u32",
  `[[start]]
4294967296:u32 >> !exit
[[end]]
`,
  /literal 4294967296 does not fit in u32/,
);

reject(
  "literal 9223372036854775808 does not fit i64",
  `[[start]]
9223372036854775808:i64 >> !exit
[[end]]
`,
  /literal 9223372036854775808 does not fit in i64/,
);

reject(
  "literal with a bool type",
  `[[start]]
1:bool >> !exit
[[end]]
`,
  /expected an integer type after ':'/,
);

reject(
  "a type name cannot name a value",
  `[[start]]
1:u8 >> u16
u16 >> !exit
[[end]]
`,
  /'u16' is a type name and cannot name a value/,
);

reject(
  "a type name cannot name a value (u64)",
  `[[start]]
42:u64 >> bind >> u64
u64 >> !exit
[[end]]
`,
  /'u64' is a type name and cannot name a value/,
);

reject(
  "a type name cannot name a region",
  `[[start]]
[[region bool : (n:u64) -> (r:u64) !none]]
  n >> r
[[end]]
42:u64 >> !exit
[[end]]
`,
  /'bool' is a type name and cannot name a region/,
);

reject(
  "a type name cannot name an arm",
  `[[start]]
1:u64, 1:u64 >> eq >> b
b >> fork >> status, u8
[[status]]
  1:u64 >> bind >> x
[[end]]
[[u8]]
  1:u64 >> bind >> y
[[end]]
42:u64 >> !exit
[[end]]
`,
  /'status' is a type name and cannot name an arm/,
);

reject(
  "!exit message names the types it accepts",
  `[[start]]
1:u64, 1:u64 >> eq >> b
b >> !exit
[[end]]
`,
  /!exit expects a status value \(a 'status', or a u8 or u64 exit code\), got bool/,
);

reject(
  "status on an integer",
  `[[start]]
1:u8 >> status >> v
v >> !exit
[[end]]
`,
  /status turns a bool into an exit status, got u8/,
);

// --- raw profile: the same errors, no syscall anywhere ----------------------

const HARNESS = join(OUT, "raw-harness");
const gcc = Bun.spawnSync(["gcc", "-O2", "-Wall", "-Wextra", "-o", HARNESS, join(ROOT, "test/raw-harness.c")], {
  stdout: "pipe",
  stderr: "pipe",
});
if (gcc.exitCode !== 0) {
  bad("raw harness build", gcc.stderr.toString());
}

function runRaw(name: string, source: string, expectedResult: number): void {
  const safe = name.replace(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "");
  let image: Uint8Array;
  try {
    const result = compile(source, `${name}.argus`, "raw");
    if (result.elf !== null) throw new Error("raw profile produced an ELF");
    image = result.image!;
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
    return;
  }
  if (image.length === 0) {
    bad(name, "empty image");
    return;
  }
  for (let i = 0; i + 1 < image.length; i += 1) {
    if (image[i] === 0x0f && image[i + 1] === 0x05) {
      bad(name, `image contains syscall opcode 0f 05 at offset ${i}`);
      return;
    }
  }
  const path = join(OUT, `${safe}.raw`);
  writeFileSync(path, image);
  const proc = Bun.spawnSync([HARNESS, path], { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode !== 0) {
    bad(name, `harness failed (exit ${proc.exitCode}): ${proc.stderr.toString().trim()}`);
    return;
  }
  const match = /result=(-?\d+)/.exec(proc.stdout.toString());
  if (!match) {
    bad(name, `harness output unreadable: '${proc.stdout.toString().trim()}'`);
    return;
  }
  const got = Number(match[1]);
  if (got !== expectedResult) {
    bad(name, `expected ${expectedResult} in rax, harness observed ${got}`);
  } else {
    ok(name, `rax=${got}, ${image.length} bytes, no 0f 05`);
  }
}

const rawProgram = (expr: string, type: string): string => `[[start]]
${expr}
r, 0:${type} >> eq >> z
z >> status >> o
o >> !exit
[[end]]
`;

runRaw(`raw: u16 mul! overflow -> ${OVERFLOW}`, rawProgram("60000:u16, 60000:u16 >> mul! >> r", "u16"), OVERFLOW);
runRaw(`raw: i32 div! by zero -> ${DIVZERO}`, rawProgram("-5:i32, 0:i32 >> div! >> r", "i32"), DIVZERO);
runRaw(`raw: u64 shl by 64 -> ${SHIFT}`, rawProgram("1:u64, 64:u64 >> shl >> r", "u64"), SHIFT);
runRaw(`raw: trunc! 300:u16 -> u8 -> ${CONVERT}`, rawProgram("300:u16 >> trunc! u8 >> r", "u8"), CONVERT);

runRaw(
  "raw: sext i16 -300 to i64 compares equal",
  `[[start]]
-300:i16 >> sext i64 >> w
w, -300:i64 >> eq >> m
m >> status >> o
o >> !exit
[[end]]
`,
  0,
);

// --- regressions: the type of a name comes from the binding that reaches the
// use site, not from a flat per-region "first bind wins" map (FIX-P1 R1).
// Each program binds the same name in an arm that reenters (never reaching the
// use) and in the arm that falls through (the one that does).

const forkShape = (loopBind: string, doneBody: string, result: string, tail: string): string => `[[start]]
[[region spin : (n:u64) -> (${result}) !none]]
  n, 0:u64 >> gt >> more
  more >> fork >> loop, done
  [[loop]]
    ${loopBind}
    n, 1:u64 >> sub! >> next
    next >> reenter spin
  [[end]]
  [[done]]
    ${doneBody}
  [[end]]
[[end]]
1:u64 >> spin >> out
${tail}
[[end]]
`;

runExit(
  "R1: a reenter arm's u64 binding must not mask u8 overflow",
  forkShape("n >> x", "200:u8 >> x\n    x, 100:u8 >> add! >> r", "r:u8", "out >> !exit"),
  OVERFLOW,
);

runExit(
  "R1: a reenter arm's u8 binding must not narrow u64 arithmetic",
  forkShape(
    "7:u8 >> x",
    "300:u64 >> x\n    x, 0:u64 >> add! >> y\n    y, 300:u64 >> eq >> r",
    "r:bool",
    "out >> status >> code\ncode >> !exit",
  ),
  0,
);

runExit(
  "R1: u8 sub! underflow in the same fork shape traps",
  forkShape("-1:i64 >> x", "0:u8 >> x\n    x, 1:u8 >> sub! >> r", "r:u8", "out >> !exit"),
  OVERFLOW,
);

// --- regression: `!exit` inside a fork arm is rejected, never dropped
// silently (FIX-P1 R2).

reject(
  "R2: !exit inside a fork arm is rejected, not dropped",
  `[[start]]
1:u64, 0:u64 >> eq >> t
t >> fork >> a, b
[[a]]
  7:u64 >> !exit
[[end]]
[[b]]
  1:u64 >> code
[[end]]
code >> !exit
[[end]]
`,
  /5:12: error: !exit inside a fork arm is not supported yet/,
);

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
