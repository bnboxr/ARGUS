#!/usr/bin/env bun
// ARGUS seed compiler — test script.
//
//   bun run test/run-tests.ts
//
// Compiles ARGUS source to native x86-64 ELF, runs the produced binary on this
// machine and checks the real process exit code. Invalid programs must fail
// with a located error, never with a binary.

import { mkdtempSync, readFileSync, writeFileSync, chmodSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-test-"));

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

function run(name: string, source: string, expectedExit: number): void {
  const built = build(name, source);
  if (!built) return;

  const magic = Array.from(built.elf.slice(0, 4)).map((b) => b.toString(16).padStart(2, "0")).join(" ");
  if (magic !== "7f 45 4c 46") {
    bad(name, `output is not an ELF file (magic ${magic})`);
    return;
  }

  // W^X: the single PT_LOAD program header must not be writable.
  const flags = built.elf[68]! | (built.elf[69]! << 8) | (built.elf[70]! << 16) | (built.elf[71]! << 24);
  if ((flags & 0x2) !== 0) {
    bad(name, `program header is writable (flags 0x${flags.toString(16)}) — W^X is required`);
    return;
  }

  const proc = Bun.spawnSync([built.path], { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode === expectedExit) {
    ok(name, `exit ${proc.exitCode}, ${built.elf.length} bytes ELF`);
  } else {
    bad(name, `expected exit ${expectedExit}, got ${proc.exitCode} (signal ${proc.signalCode ?? "none"})`);
  }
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
    if (expected.test(text)) {
      ok(name, text.split("\n")[0]);
    } else {
      bad(name, `error did not match ${expected}:\n     ${text.replace(/\n/g, "\n     ")}`);
    }
  }
}

// --- programs that must run --------------------------------------------------

// §2 of the architecture, verbatim.
const firstSource = readFileSync(join(ROOT, "examples/first.argus"), "utf8");
run("first.argus (§2 example)", firstSource, 0);

run(
  "eq false -> status 1",
  `[[start]]
20:u64, 22:u64 >> add! >> total
total, 43:u64 >> eq >> verified
verified >> status >> outcome
outcome >> !exit
[[end]]
`,
  1,
);

run(
  "u64 add overflow -> 70",
  `[[start]]
18446744073709551615:u64, 1:u64 >> add! >> total
total, 0:u64 >> eq >> iszero
iszero >> status >> outcome
outcome >> !exit
[[end]]
`,
  70,
);

run(
  "u64 sub underflow -> 70",
  `[[start]]
1:u64, 2:u64 >> sub! >> diff
diff, 0:u64 >> eq >> iszero
iszero >> status >> outcome
outcome >> !exit
[[end]]
`,
  70,
);

run(
  "u8 add overflow -> 70",
  `[[start]]
200:u8, 100:u8 >> add! >> sum
sum, 255:u8 >> eq >> fits
fits >> status >> outcome
outcome >> !exit
[[end]]
`,
  70,
);

run(
  "u8 arithmetic without overflow -> 0",
  `[[start]]
200:u8, 55:u8 >> add! >> sum
sum, 255:u8 >> eq >> fits
fits >> status >> outcome
outcome >> !exit
[[end]]
`,
  0,
);

const results: [string, string, number][] = [
  // [name, expression producing a value, expected value]
  ["sub! in range (42-20)", `42:u64, 20:u64 >> sub! >> v`, 22],
  ["xor (12^10)", `12:u64, 10:u64 >> xor >> v`, 6],
  ["and (28&6)", `28:u64, 6:u64 >> and >> v`, 4],
  ["or (6|9)", `6:u64, 9:u64 >> or >> v`, 15],
];

for (const [name, expr, expected] of results) {
  run(
    name,
    `[[start]]
${expr}
v, ${expected}:u64 >> eq >> match
match >> status >> outcome
outcome >> !exit
[[end]]
`,
    0,
  );
}

run(
  "bind passes a value through",
  `[[start]]
42:u64 >> bind >> copy
copy, 42:u64 >> eq >> same
same >> status >> outcome
outcome >> !exit
[[end]]
`,
  0,
);

run(
  "chain of all operations",
  `[[start]]
32:u64, 20:u64 >> sub! >> diff
diff >> bind >> copy
copy, 10:u64 >> xor >> x
x, 6:u64 >> and >> y
y, 9:u64 >> or >> z
z, 15:u64 >> eq >> isfifteen
isfifteen >> status >> outcome
outcome >> !exit
[[end]]
`,
  0,
);

run(
  "literal exit code passes through",
  `[[start]]
7:u8 >> !exit
[[end]]
`,
  7,
);

run(
  "no nodes, u64 literal exit",
  `[[start]]
42:u64 >> !exit
[[end]]
`,
  42,
);

run(
  "comments and blank lines",
  `[[start]]
// 20 + 22 = 42
20:u64, 22:u64 >> add! >> total   // the sum
total, 42:u64 >> eq >> verified

verified >> status >> outcome
outcome >> !exit
[[end]]
`,
  0,
);

// --- programs that must be rejected -----------------------------------------

reject(
  "unknown reference",
  `[[start]]
total, 42:u64 >> eq >> verified
verified >> status >> outcome
outcome >> !exit
[[end]]
`,
  /unknown name 'total'/,
);

reject(
  "forward reference",
  `[[start]]
a, 1:u64 >> add! >> sum
1:u64, 2:u64 >> add! >> a
sum, 3:u64 >> eq >> e
e >> status >> o
o >> !exit
[[end]]
`,
  /unknown name 'a'/,
);

reject(
  "duplicate name",
  `[[start]]
1:u64, 2:u64 >> add! >> x
1:u64, 2:u64 >> add! >> x
x >> !exit
[[end]]
`,
  /duplicate value name 'x'/,
);

reject(
  "add! on bool",
  `[[start]]
1:u64, 1:u64 >> eq >> b
b, b >> add! >> n
n >> !exit
[[end]]
`,
  /add! needs two integer operands, got bool and bool/,
);

reject(
  "mixed integer widths",
  `[[start]]
1:u8, 2:u64 >> add! >> s
s >> !exit
[[end]]
`,
  /add! needs two operands of the same type, got u8 and u64/,
);

reject(
  "literal out of u8 range",
  `[[start]]
300:u8, 1:u8 >> add! >> s
s >> !exit
[[end]]
`,
  /literal 300 does not fit in u8/,
);

reject(
  "literal without type",
  `[[start]]
20, 22 >> add! >> total
total >> !exit
[[end]]
`,
  /a literal needs a type annotation/,
);

reject(
  "wrong arity",
  `[[start]]
1:u64 >> add! >> s
s >> !exit
[[end]]
`,
  /add! takes 2 operands, got 1/,
);

reject(
  "status on u64",
  `[[start]]
42:u64 >> status >> outcome
outcome >> !exit
[[end]]
`,
  /status turns a bool into an exit status, got u64/,
);

reject(
  "!exit on bool",
  `[[start]]
1:u64, 1:u64 >> eq >> b
b >> !exit
[[end]]
`,
  /!exit expects a status value/,
);

reject(
  "missing [[end]]",
  `[[start]]
42:u64 >> !exit
`,
  /missing \[\[end\]\]/,
);

reject(
  "missing !exit",
  `[[start]]
42:u64 >> bind >> x
[[end]]
`,
  /missing !exit/,
);

reject(
  "unknown operation",
  `[[start]]
1:u64, 2:u64 >> mod! >> p
p >> !exit
[[end]]
`,
  /unknown operation 'mod!'/,
);

reject(
  "missing [[start]]",
  `20:u64, 22:u64 >> add! >> total
total >> !exit
[[end]]
`,
  /a program starts with \[\[start\]\]/,
);

// --- Variant A: regions with typed ports ------------------------------------

// The proposal's own example, verbatim, run on this machine.
const variantA = readFileSync(join(ROOT, "examples/variant-a.argus"), "utf8");
run("variant-a.argus (proposal example: climb 0..9)", variantA, 0);

run(
  "region with two parameters",
  `[[start]]
[[region add2 : (a:u64, b:u64) -> (s:u64) !none]]
  a, b >> add! >> s
[[end]]
40:u64, 2:u64 >> add2 >> total
total, 42:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "region with no parameters",
  `[[start]]
[[region answer : () -> (v:u64) !none]]
  42:u64 >> v
[[end]]
>> answer >> total
total, 42:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "region returning bool (lt)",
  `[[start]]
[[region below10 : (v:u64) -> (r:bool) !none]]
  v, 10:u64 >> lt >> r
[[end]]
3:u64 >> below10 >> small
small >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "call chain of three regions",
  `[[start]]
[[region inc : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
[[region twice : (n:u64) -> (m:u64) !none]]
  n >> inc >> a
  a >> inc >> m
[[end]]
[[region four : (n:u64) -> (m:u64) !none]]
  n >> twice >> a
  a >> twice >> m
[[end]]
0:u64 >> four >> v
v, 4:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "same region called twice",
  `[[start]]
[[region inc : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
0:u64 >> inc >> a
a >> inc >> b
b, 2:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "region result feeds a fork",
  `[[start]]
[[region same : (n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
5:u64 >> same >> v
v, 5:u64 >> eq >> yes
yes >> fork >> take, skip
[[take]]
  7:u64 >> r
[[end]]
[[skip]]
  9:u64 >> r
[[end]]
r, 7:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "overflow inside a called region -> 70",
  `[[start]]
[[region bump : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
18446744073709551615:u64 >> bump >> v
v, 0:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  70,
);

// --- Variant A: fork (branches) --------------------------------------------

run(
  "fork takes the true arm",
  `[[start]]
1:u64, 1:u64 >> eq >> yes
yes >> fork >> take, skip
[[take]]
  10:u64 >> v
[[end]]
[[skip]]
  20:u64 >> v
[[end]]
v, 10:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "fork takes the false arm",
  `[[start]]
1:u64, 2:u64 >> eq >> yes
yes >> fork >> take, skip
[[take]]
  10:u64 >> v
[[end]]
[[skip]]
  20:u64 >> v
[[end]]
v, 20:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "fork inside a region, nested fork in an arm",
  `[[start]]
[[region classify : (v:u64) -> (r:u64) !none]]
  v, 10:u64 >> lt >> small
  small >> fork >> low, high
  [[low]]
    v, 5:u64 >> lt >> tiny
    tiny >> fork >> tinyArm, smallArm
    [[tinyArm]]
      1:u64 >> r
    [[end]]
    [[smallArm]]
      2:u64 >> r
    [[end]]
  [[end]]
  [[high]]
    3:u64 >> r
  [[end]]
[[end]]
3:u64 >> classify >> got
got, 1:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "fork at graph level, one arm binds the junction name",
  `[[start]]
0:u64, 1:u64 >> lt >> yes
yes >> fork >> a, b
[[a]]
  5:u64 >> x
[[end]]
[[b]]
  6:u64 >> x
[[end]]
x, 5:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

// --- Variant A: reenter (loops) --------------------------------------------

run(
  "reenter loop sums 1..10 (two loop parameters)",
  `[[start]]
[[region sumto : (i:u64, acc:u64) -> (total:u64) !none]]
  i, 11:u64 >> lt >> more
  more >> fork >> step, stop
  [[step]]
    acc, i >> add! >> acc2
    i, 1:u64 >> add! >> i2
    i2, acc2 >> reenter sumto
  [[end]]
  [[stop]]
    acc >> total
  [[end]]
[[end]]
1:u64, 0:u64 >> sumto >> total
total, 55:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "reenter loop 100000 iterations (constant stack)",
  `[[start]]
[[region count : (i:u64) -> (n:u64) !none]]
  i, 100000:u64 >> lt >> more
  more >> fork >> step, stop
  [[step]]
    i, 1:u64 >> add! >> i2
    i2 >> reenter count
  [[end]]
  [[stop]]
    i >> n
  [[end]]
[[end]]
0:u64 >> count >> total
total, 100000:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

run(
  "reenter loop over u8",
  `[[start]]
[[region count8 : (n:u8) -> (r:u8) !none]]
  n, 255:u8 >> lt >> more
  more >> fork >> step, stop
  [[step]]
    n, 1:u8 >> add! >> n2
    n2 >> reenter count8
  [[end]]
  [[stop]]
    n >> r
  [[end]]
[[end]]
0:u8 >> count8 >> v
v, 255:u8 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

// --- Variant A: effects -----------------------------------------------------

run(
  "region declaring !io may call another !io region",
  `[[start]]
[[effects io]]
[[region inner : (n:u64) -> (m:u64) !io]]
  n, 1:u64 >> add! >> m
[[end]]
[[region outer : (n:u64) -> (m:u64) !io]]
  n >> inner >> m
[[end]]
41:u64 >> outer >> v
v, 42:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

// --- programs that must be rejected (Variant A) -----------------------------

reject(
  "call to an unknown region",
  `[[start]]
1:u64 >> nosuch >> v
v >> !exit
[[end]]
`,
  /unknown operation 'nosuch'/,
);

reject(
  "call with the wrong argument count",
  `[[start]]
[[region add2 : (a:u64, b:u64) -> (s:u64) !none]]
  a, b >> add! >> s
[[end]]
1:u64 >> add2 >> v
v >> !exit
[[end]]
`,
  /region 'add2' takes 2 argument\(s\), got 1/,
);

reject(
  "call with the wrong argument type",
  `[[start]]
[[region add2 : (a:u64, b:u64) -> (s:u64) !none]]
  a, b >> add! >> s
[[end]]
1:u64, 1:u64 >> eq >> b
b, 2:u64 >> add2 >> v
v >> !exit
[[end]]
`,
  /region 'add2' parameter 'a' is u64, got bool/,
);

reject(
  "call to a region that never returns",
  `[[start]]
[[region spin : (n:u64) -> (r:u64) !none]]
  n, 1:u64 >> add! >> n2
  n2 >> reenter spin
[[end]]
0:u64 >> spin >> v
v >> !exit
[[end]]
`,
  /never returns \(every path reenters\), so it cannot be called/,
);

// R3: a region whose every path reenters never produces its result port. The
// generator used to emit a fall-through return for it and the compiler answered
// with "1:1: internal compiler error"; it is a located diagnostic at the region.
expectLocatedRejection(
  "R3: a region that never returns and never binds its result port",
  `[[start]]
[[effects io]]
[[region idle : (n:u64) -> (r:u64) !none]]
  n >> reenter idle
[[end]]
1:u64, 1:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  /:3:10: error: region 'idle' never returns \(every path reenters\), so its result port 'r' is never bound$/,
);

reject(
  "region call missing the result name",
  `[[start]]
[[region inc : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
0:u64 >> inc
[[end]]
`,
  /region 'inc' returns a result — name it after '>>'/,
);

reject(
  "effect leak: !none region calls an !io region",
  `[[start]]
[[effects io]]
[[region ioFn : (n:u64) -> (m:u64) !io]]
  n, 1:u64 >> add! >> m
[[end]]
[[region pureFn : (n:u64) -> (m:u64) !none]]
  n >> ioFn >> m
[[end]]
1:u64 >> pureFn >> v
v >> !exit
[[end]]
`,
  /region 'ioFn' requires effect 'io', which region 'pureFn' does not declare/,
);

reject(
  "graph row without io cannot use !exit",
  `[[start]]
[[effects none]]
42:u64 >> !exit
[[end]]
`,
  /!exit requires the 'io' effect, which the graph does not declare/,
);

reject(
  "reenter followed by another statement",
  `[[start]]
[[region loop : (n:u64) -> (r:u64) !none]]
  n, 1:u64 >> add! >> n2
  n2 >> reenter loop
  n2 >> r
[[end]]
0:u64 >> loop >> v
v >> !exit
[[end]]
`,
  /reenter is the last operation of its arm — nothing may follow it/,
);

reject(
  "reenter targeting another region",
  `[[start]]
[[region other : (n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
[[region loop : (n:u64) -> (r:u64) !none]]
  n >> other >> m
  m >> reenter other
[[end]]
0:u64 >> loop >> v
v >> !exit
[[end]]
`,
  /reenter targets 'other', but the enclosing region is 'loop'/,
);

reject(
  "reenter with the wrong argument type",
  `[[start]]
[[region loop : (n:u64) -> (r:u64) !none]]
  n, 1:u64 >> eq >> b
  b, 1:u64 >> eq >> c
  c >> fork >> again, stop
  [[again]]
    b >> reenter loop
  [[end]]
  [[stop]]
    n >> r
  [[end]]
[[end]]
0:u64 >> loop >> v
v >> !exit
[[end]]
`,
  /reenter 'loop' parameter 'n' is u64, got bool/,
);

reject(
  "reenter at graph level",
  `[[start]]
1:u64 >> reenter graph
[[end]]
`,
  /reenter targets a region; the graph body is not a region/,
);

reject(
  "fork with one arm",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> only
[[only]]
  1:u64 >> v
[[end]]
v >> !exit
[[end]]
`,
  /fork opens exactly two arms \(true, false\), got 1/,
);

reject(
  "fork with three arms",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, b, d
[[a]]
  1:u64 >> v
[[end]]
[[b]]
  2:u64 >> v
[[end]]
[[d]]
  3:u64 >> v
[[end]]
v >> !exit
[[end]]
`,
  /fork opens exactly two arms \(true, false\), got 3/,
);

reject(
  "fork on a non-bool",
  `[[start]]
1:u64 >> fork >> a, b
[[a]]
  1:u64 >> v
[[end]]
[[b]]
  2:u64 >> v
[[end]]
v >> !exit
[[end]]
`,
  /fork needs a bool operand, got u64/,
);

reject(
  "a name bound in only one arm is not visible after the fork",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, b
[[a]]
  1:u64 >> x
[[end]]
[[b]]
  2:u64 >> y
[[end]]
x >> !exit
[[end]]
`,
  /unknown name 'x'/,
);

reject(
  "arms bind the same name with different types",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, b
[[a]]
  1:u64 >> v
[[end]]
[[b]]
  1:u64, 1:u64 >> eq >> v
[[end]]
v >> !exit
[[end]]
`,
  /arm 'b' binds 'v' as bool, another arm binds it as u64/,
);

reject(
  "region does not bind its result port",
  `[[start]]
[[region bad : (n:u64) -> (r:u64) !none]]
  n, 1:u64 >> add! >> other
[[end]]
0:u64 >> bad >> v
v >> !exit
[[end]]
`,
  /region 'bad' does not bind its result port 'r'/,
);

reject(
  "result port bound with the wrong type",
  `[[start]]
[[region bad : (n:u64) -> (r:u64) !none]]
  n, 1:u64 >> eq >> r
[[end]]
0:u64 >> bad >> v
v >> !exit
[[end]]
`,
  /result port 'r' is u64, but the region binds it as bool/,
);

reject(
  "duplicate region name",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
1:u64 >> f >> v
v >> !exit
[[end]]
`,
  /duplicate region 'f'/,
);

reject(
  "region named like an operation",
  `[[start]]
[[region add! : (n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
1:u64 >> !exit
[[end]]
`,
  /'add!' is reserved and cannot name a region/,
);

reject(
  "reserved word cannot name a value (P1.3)",
  `[[start]]
1:u64 >> bind >> fork
fork >> !exit
[[end]]
`,
  /:2:18: error: 'fork' is reserved and cannot name a value/,
);

reject(
  "unknown sigil",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !magic]]
  n >> m
[[end]]
1:u64 >> !exit
[[end]]
`,
  /unknown sigil '!magic'/,
);

reject(
  "unknown effect in the graph row",
  `[[start]]
[[effects filesystem]]
42:u64 >> !exit
[[end]]
`,
  /unknown effect 'filesystem'/,
);

reject(
  "region calls itself (recursion)",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> f >> m
[[end]]
1:u64 >> f >> v
v >> !exit
[[end]]
`,
  /closes a recursion cycle \(f -> f\)/,
);

reject(
  "mutual recursion between regions",
  `[[start]]
[[region a : (n:u64) -> (m:u64) !none]]
  n >> b >> m
[[end]]
[[region b : (n:u64) -> (m:u64) !none]]
  n >> a >> m
[[end]]
1:u64 >> a >> v
v >> !exit
[[end]]
`,
  /closes a recursion cycle \(a -> b -> a\)/,
);

reject(
  "unknown port type",
  `[[start]]
[[region f : (n:f16) -> (m:u64) !none]]
  n >> m
[[end]]
1:u64 >> !exit
[[end]]
`,
  /unknown type 'f16'/,
);

reject(
  "!exit inside a region",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> m
  m >> !exit
[[end]]
1:u64 >> !exit
[[end]]
`,
  /!exit terminates the graph; a region returns through its result ports/,
);

reject(
  "missing [[end]] for a region",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> m
`,
  /missing \[\[end\]\] for region 'f'/,
);

reject(
  "fork without its arms",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, b
[[end]]
`,
  /missing arm \[\[a\]\] for the fork above/,
);

reject(
  "duplicate value name inside a region",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> x
  n, 2:u64 >> add! >> x
  x >> m
[[end]]
1:u64 >> f >> v
v >> !exit
[[end]]
`,
  /duplicate value name 'x' in this region/,
);

reject(
  "arm tags out of order",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, b
[[a]]
  1:u64 >> v
[[end]]
[[other]]
  2:u64 >> v
[[end]]
v >> !exit
[[end]]
`,
  /expected arm \[\[b\]\], found \[\[other\]\]/,
);

reject(
  "region with two result ports",
  `[[start]]
[[region f : (n:u64) -> (a:u64, b:u64) !none]]
  n >> a
[[end]]
1:u64 >> f >> v
v >> !exit
[[end]]
`,
  /declares 2 result ports — a region returns exactly one/,
);

reject(
  "region with no result port",
  `[[start]]
[[region f : (n:u64) -> () !none]]
  n >> m
[[end]]
1:u64 >> f >> v
v >> !exit
[[end]]
`,
  /declares no result port — a region returns exactly one/,
);

reject(
  "one region cannot see another region's values",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> k
  k >> m
[[end]]
[[region g : (n:u64) -> (m:u64) !none]]
  k >> m
[[end]]
1:u64 >> g >> v
v >> !exit
[[end]]
`,
  /unknown name 'k'/,
);

reject(
  "graph cannot see region values",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none]]
  n >> k
  k >> m
[[end]]
1:u64 >> f >> v
k >> !exit
[[end]]
`,
  /unknown name 'k'/,
);

reject(
  "region header without the result arrow",
  `[[start]]
[[region f : (n:u64) (m:u64) !none]]
  n >> m
[[end]]
1:u64 >> !exit
[[end]]
`,
  /expected '->' between the parameter and result ports/,
);

reject(
  "arm tag with trailing tokens",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, b
[[a]] extra
  1:u64 >> v
[[end]]
[[b]]
  2:u64 >> v
[[end]]
v >> !exit
[[end]]
`,
  /arm tag \[\[a\]\] must be alone on its line/,
);

reject(
  "unreachable statement after a fork where both arms reenter",
  `[[start]]
[[region loop : (n:u64) -> (r:u64) !none]]
  n, 1:u64 >> add! >> n2
  n2, 3:u64 >> lt >> c
  c >> fork >> a, b
  [[a]]
    n2 >> reenter loop
  [[end]]
  [[b]]
    n2 >> reenter loop
  [[end]]
  n2 >> r
[[end]]
0:u64 >> loop >> v
v >> !exit
[[end]]
`,
  /unreachable statement — every arm of the fork above reenters/,
);

reject(
  "bind with two operands",
  `[[start]]
1:u64, 2:u64 >> x
x >> !exit
[[end]]
`,
  /a bind takes one operand, got 2/,
);

reject(
  "fork with duplicate arm names",
  `[[start]]
1:u64, 1:u64 >> eq >> c
c >> fork >> a, a
[[a]]
  1:u64 >> v
[[end]]
v >> !exit
[[end]]
`,
  /fork arm names must differ/,
);

reject(
  "duplicate port name",
  `[[start]]
[[region f : (n:u64, n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
1:u64 >> !exit
[[end]]
`,
  /duplicate port name 'n' in region 'f'/,
);

reject(
  "!none combined with !io",
  `[[start]]
[[region f : (n:u64) -> (m:u64) !none, !io]]
  n >> m
[[end]]
1:u64 >> !exit
[[end]]
`,
  /'!none' cannot be combined with other effects/,
);

// A deep but acyclic call chain: frames are per region and bounded by the
// program's structure, which is what makes "no silent stack exhaustion" true.
{
  const depth = 60;
  let src = "[[start]]\n";
  for (let i = 0; i < depth; i += 1) {
    src += `[[region r${i} : (n:u64) -> (m:u64) !none]]\n`;
    src += i === depth - 1 ? "  n >> m\n" : `  n >> r${i + 1} >> m\n`;
    src += "[[end]]\n";
  }
  src += `1:u64 >> r0 >> v\nv, 1:u64 >> eq >> ok\nok >> status >> code\ncode >> !exit\n[[end]]\n`;
  run("call chain 60 regions deep", src, 0);
}

// --- security bar: hostile input --------------------------------------------

function expectLocatedRejection(name: string, source: string, expected: RegExp): void {
  try {
    compile(source, `${name}.argus`);
    bad(name, "compiled successfully but should have been rejected");
  } catch (err) {
    if (!(err instanceof CompileError)) {
      bad(name, `not a diagnostic: ${(err as Error).name}: ${(err as Error).message}`);
      return;
    }
    const text = err.format();
    if (!expected.test(text)) {
      bad(name, `error did not match ${expected}:\n     ${text.replace(/\n/g, "\n     ")}`);
      return;
    }
    for (const d of err.diags) {
      if (!(d.line >= 1 && d.col >= 1)) {
        bad(name, `diagnostic without a location: ${JSON.stringify(d)}`);
        return;
      }
    }
    ok(name, text.split("\n")[0]);
  }
}

// Deeply nested blocks must be a diagnostic, never a host stack overflow.
{
  const levels = 400;
  let src = "[[start]]\n1:u64, 1:u64 >> eq >> c\n";
  src += "c >> fork >> a0, b0\n";
  for (let d = 0; d < levels; d += 1) {
    src += `[[a${d}]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a${d + 1}, b${d + 1}\n`;
  }
  src += "[[a" + levels + "]]\n1:u64 >> v\n[[end]]\n";
  for (let d = levels; d >= 0; d -= 1) {
    src += "[[end]]\n[[b" + d + "]]\n1:u64 >> v\n[[end]]\n";
  }
  src += "v >> !exit\n[[end]]\n";
  expectLocatedRejection("blocks nested too deeply", src, /nest deeper than 256/);
}

// More regions than the compiler accepts must be a diagnostic.
{
  let src = "[[start]]\n";
  for (let r = 0; r < 1025; r += 1) {
    src += `[[region r${r} : (n:u64) -> (m:u64) !none]]\n  n >> m\n[[end]]\n`;
  }
  src += "1:u64 >> r0 >> v\nv >> !exit\n[[end]]\n";
  expectLocatedRejection("too many regions", src, /more than 1024 regions/);
}

// Fuzzing: random and mutated input must end in a diagnostic or a compiled
// program — never an uncaught exception, never a hang.
{
  const pieces = [
    "[[start]]", "[[end]]", "[[region", "[[effects", "[[", "]]", ">>", "!exit", "!none", "!io",
    "fork", "reenter", "region", "effects", "u64", "u8", "bool", "status", ":", ",", "(", ")",
    "->", "0:u64", "42", "x", "y", "add!", "lt", "eq", "status", "bind", "\n", " ", "//c\n",
  ];
  let seed = 0x2545f491;
  const rnd = (): number => {
    seed ^= seed << 13;
    seed >>>= 0;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    seed >>>= 0;
    return seed;
  };
  const valid = variantA;
  let crashes = 0;
  let compiled = 0;
  const started = Date.now();
  for (let iter = 0; iter < 400; iter += 1) {
    let src: string;
    if (iter % 2 === 0) {
      let s = "";
      const n = 1 + (rnd() % 40);
      for (let k = 0; k < n; k += 1) s += pieces[rnd() % pieces.length]!;
      src = s;
    } else {
      const bytes = Array.from(valid);
      const edits = 1 + (rnd() % 6);
      for (let k = 0; k < edits; k += 1) {
        const at = rnd() % bytes.length;
        const op = rnd() % 3;
        if (op === 0) bytes.splice(at, 1);
        else if (op === 1) bytes.splice(at, 0, pieces[rnd() % pieces.length]!);
        else bytes[at] = pieces[rnd() % pieces.length]!;
      }
      src = bytes.join("");
    }
    try {
      compile(src, "fuzz.argus");
      compiled += 1;
    } catch (err) {
      if (!(err instanceof CompileError)) {
        crashes += 1;
        bad(
          `fuzz iteration ${iter}`,
          `uncaught ${(err as Error).name}: ${(err as Error).message}\n     input: ${JSON.stringify(src)}`,
        );
      }
    }
  }
  const ms = Date.now() - started;
  if (crashes === 0 && ms < 15000) {
    ok("fuzz: 400 hostile inputs give diagnostics, not crashes", `${compiled} compiled, ${ms} ms`);
  } else if (crashes === 0) {
    bad("fuzz: 400 hostile inputs give diagnostics, not crashes", `took ${ms} ms — too slow`);
  }
}

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);

