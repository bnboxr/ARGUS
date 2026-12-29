#!/usr/bin/env bun
// ARGUS seed compiler — freestanding (raw) profile tests.
//
//   bun run test/raw-tests.ts
//
// Compiles ARGUS source with --profile raw, asserts the image is flat (no ELF
// header, entry at offset 0) and contains no 0f 05 (syscall) byte, then loads
// it with a C harness (test-only, gcc) that maps the image, calls entry and
// reads the value returned in rax.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { compile } from "../src/compile";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-raw-"));
const HARNESS_SRC = join(ROOT, "test/raw-harness.c");
const HARNESS = join(OUT, "raw-harness");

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

const gcc = Bun.spawnSync(["gcc", "-O2", "-Wall", "-Wextra", "-o", HARNESS, HARNESS_SRC], {
  stdout: "pipe",
  stderr: "pipe",
});
if (gcc.exitCode !== 0) {
  console.error("cannot build test harness:\n" + gcc.stderr.toString());
  process.exit(2);
}

function hasSyscallOpcode(img: Uint8Array): number {
  for (let i = 0; i + 1 < img.length; i += 1) {
    if (img[i] === 0x0f && img[i + 1] === 0x05) return i;
  }
  return -1;
}

interface RawExpect {
  /** Device handle handed to the image in rdi (stage B); omitted = no handle. */
  handle?: number;
  /** Byte the image wrote at device offset 4 (only with a handle). */
  data4?: number;
}

function runRaw(name: string, source: string, expectedResult: number, extra: RawExpect = {}): void {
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

  if (image.length === 0) return bad(name, "empty image");
  if (image[0] === 0x7f && image[1] === 0x45 && image[2] === 0x4c && image[3] === 0x46) {
    return bad(name, "image starts with an ELF header; entry is not at offset 0");
  }
  const at = hasSyscallOpcode(image);
  if (at >= 0) return bad(name, `image contains syscall opcode 0f 05 at offset ${at}`);

  const path = join(OUT, `${safe}.raw`);
  writeFileSync(path, image);

  const args = extra.handle === undefined ? [HARNESS, path] : [HARNESS, path, String(extra.handle)];
  const proc = Bun.spawnSync(args, { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode !== 0) {
    return bad(name, `harness failed (exit ${proc.exitCode}): ${proc.stderr.toString().trim()}`);
  }
  const out = proc.stdout.toString().trim();
  const match = /result=(-?\d+)/.exec(out);
  if (!match) return bad(name, `harness output unreadable: '${out}'`);
  const got = Number(match[1]);
  if (got !== expectedResult) {
    return bad(name, `expected result ${expectedResult}, harness observed ${got}`);
  }
  // The loader's callee-saved registers must survive an ARGUS call: rbx, r12-r15
  // (and rbp) come back unchanged from the image.
  if (!/(^|\s)callee_saved=ok(\s|$)/.test(out)) {
    return bad(name, `callee-saved registers changed across the call: ${out}`);
  }
  if (extra.data4 !== undefined) {
    const d4 = /data4=(\d+)/.exec(out);
    if (!d4 || Number(d4[1]) !== extra.data4) {
      return bad(name, `expected byte ${extra.data4} at device offset 4, harness saw ${d4 ? d4[1] : "?"}`);
    }
  }
  ok(name, `rax=${got}, ${image.length} bytes, no 0f 05, rbx/r12-r15 unchanged`);
}

const firstSource = readFileSync(join(ROOT, "examples/first.argus"), "utf8");
runRaw("first.argus raw (20+22==42 -> status 0)", firstSource, 0);

runRaw(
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

runRaw(
  "u64 add overflow -> 70 in rax",
  `[[start]]
18446744073709551615:u64, 1:u64 >> add! >> total
total, 0:u64 >> eq >> iszero
iszero >> status >> outcome
outcome >> !exit
[[end]]
`,
  70,
);

runRaw(
  "u8 add overflow -> 70 in rax",
  `[[start]]
200:u8, 100:u8 >> add! >> sum
sum, 255:u8 >> eq >> fits
fits >> status >> outcome
outcome >> !exit
[[end]]
`,
  70,
);

runRaw(
  "u64 literal result -> 42 in rax",
  `[[start]]
42:u64 >> !exit
[[end]]
`,
  42,
);

runRaw(
  "chain (15 != 16 -> status 1)",
  `[[start]]
32:u64, 20:u64 >> sub! >> diff
diff >> bind >> copy
copy, 10:u64 >> xor >> x
x, 6:u64 >> and >> y
y, 9:u64 >> or >> z
z, 16:u64 >> eq >> isone
isone >> status >> outcome
outcome >> !exit
[[end]]
`,
  1,
);

// --- Variant A in the freestanding profile ----------------------------------

const variantA = readFileSync(join(ROOT, "examples/variant-a.argus"), "utf8");
runRaw("variant-a.argus raw (climb 0..9 -> status 0)", variantA, 0);

runRaw(
  "region with two parameters raw",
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

runRaw(
  "fork true arm raw",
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

runRaw(
  "fork false arm raw",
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

runRaw(
  "reenter loop 100000 iterations raw",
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

runRaw(
  "reenter loop sums 1..10 raw",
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

runRaw(
  "call chain raw",
  `[[start]]
[[region inc : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
[[region twice : (n:u64) -> (m:u64) !none]]
  n >> inc >> a
  a >> inc >> m
[[end]]
0:u64 >> twice >> v
v, 2:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
  0,
);

runRaw(
  "overflow inside a called region raw -> 70",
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

// --- the loader's callee-saved registers survive the call -------------------
// The entry frame reserves slot 1 ([rbp-8]) because that is where the prologue
// saves the loader's r15. Entry ports start at slot 2; without that reservation
// an entry port lands on the saved r15 and the raw epilogue's `pop r15` hands
// the device handle back to the loader instead of the loader's own r15. The
// harness fills rbx, r12-r15 (and rbp) with sentinels and compares them after
// the call, so every raw test above is already checked — these pin the cases
// down explicitly, with and without an entry port.

runRaw(
  "callee-saved registers unchanged: no entry port",
  `[[start]]
42:u64 >> !exit
[[end]]
`,
  42,
);

runRaw(
  "callee-saved registers unchanged: entry port, handle in rdi",
  `[[start (uart : uart)]]
[[effects io, device]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
uart.status >> read >> seen
seen, 1:u8 >> and >> bit
uart.data, bit >> write
7:u8 >> !exit
[[end]]
`,
  7,
  { handle: 0x20000000, data4: 1 },
);

runRaw(
  "callee-saved registers unchanged: stage B UART driver with a loader handle",
  readFileSync(join(ROOT, "examples/uart-driver-b.argus"), "utf8"),
  0,
  { handle: 0x20000000, data4: 65 },
);

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
