#!/usr/bin/env bun
// ARGUS — memory/MMIO stage B tests: the device handle comes from the loader.
//
//   bun run test/device-b-tests.ts
//
// Stage B changes only where the address comes from: the `[[device]]` block has
// no `at`, the device becomes a nominal type, and the handle arrives as an
// entry port (`[[start (uart : uart)]]`) in rdi. The register lines are
// identical to stage A — proved here, and by `diff examples/uart-driver.argus
// examples/uart-driver-b.argus`.
//
// The execution proofs run the raw profile under test/device-harness.c at an
// address that is NOT the stage A one (0x2000_0000, 0x3000_0000): the image
// cannot be using a hard-coded address, because nothing is mapped there. The
// harness passes the page address in rdi and counts every access.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-device-b-"));
const HARNESS_SRC = join(ROOT, "test/device-harness.c");
const HARNESS = join(OUT, "device-harness");

// Addresses the source never names: only the loader knows them.
const DEV_B_ADDR = 536870912; // 0x2000_0000
const DEV_C_ADDR = 805306368; // 0x3000_0000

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
  console.error("cannot build device harness:\n" + gcc.stderr.toString());
  process.exit(2);
}

function fields(out: string): Map<string, string> {
  const map = new Map<string, string>();
  for (const tok of out.trim().split(/\s+/)) {
    const eq = tok.indexOf("=");
    if (eq > 0) map.set(tok.slice(0, eq), tok.slice(eq + 1));
  }
  return map;
}

interface Expect {
  result: number;
  reads: number;
  writes: number;
  data4: number;
}

function runDevice(
  name: string,
  mode: string,
  addr: number,
  image: Uint8Array,
  exp: Expect,
): void {
  const path = join(OUT, `${mode}-${addr}.raw`);
  writeFileSync(path, image);
  const proc = Bun.spawnSync([HARNESS, mode, path, String(addr)], { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode !== 0) {
    bad(name, `harness failed (exit ${proc.exitCode}): ${proc.stderr.toString().trim()}`);
    return;
  }
  const f = fields(proc.stdout.toString());
  const got = {
    result: Number(f.get("result")),
    reads: Number(f.get("reads")),
    writes: Number(f.get("writes")),
    data4: Number(f.get("data4")),
  };
  const problems: string[] = [];
  for (const k of ["result", "reads", "writes", "data4"] as const) {
    if (got[k] !== exp[k]) problems.push(`${k}: expected ${exp[k]}, got ${got[k]}`);
  }
  if (f.get("dev_addr") !== addr.toString(16)) {
    problems.push(`device page was not at 0x${addr.toString(16)}: ${f.get("dev_addr")}`);
  }
  const codePerms = f.get("code_perms") ?? "?";
  const devPerms = f.get("dev_perms") ?? "?";
  if (codePerms.includes("w")) problems.push(`code page is writable (${codePerms})`);
  if (devPerms.includes("x")) problems.push(`device page is executable (${devPerms})`);
  if (problems.length > 0) {
    bad(name, problems.join("; ") + `  [${proc.stdout.toString().trim()}]`);
    return;
  }
  ok(
    name,
    `handle in rdi=0x${addr.toString(16)}, result=${got.result}, reads=${got.reads}, writes=${got.writes}, byte@4=${got.data4}`,
  );
}

// --- the register lines are byte-identical to stage A ------------------------

const aSource = readFileSync(join(ROOT, "examples/uart-driver.argus"), "utf8");
const bSource = readFileSync(join(ROOT, "examples/uart-driver-b.argus"), "utf8");
const regLines = (src: string): string[] => src.split("\n").filter((l) => l.includes("[[register"));

{
  const a = regLines(aSource);
  const b = regLines(bSource);
  if (a.length === 0) bad("register lines are identical in A and B", "no [[register]] line found in the A driver");
  else if (a.length !== b.length) bad("register lines are identical in A and B", `${a.length} lines in A, ${b.length} in B`);
  else {
    const diff = a.map((l, i) => (l === b[i] ? null : `line ${i + 1}: A '${l}' vs B '${b[i]}'`)).filter(Boolean);
    if (diff.length > 0) bad("register lines are identical in A and B", diff.join("; "));
    else ok("register lines are byte-identical in A and B", `${a.length} lines, character for character`);
  }
}

{
  // Only the `[[start …]]` line and the `at` clause may differ.
  const a = aSource.split("\n");
  const b = bSource.split("\n");
  const changed = a.map((l, i) => (l === b[i] ? null : i + 1)).filter((x) => x !== null);
  if (a.length !== b.length) bad("A and B drivers differ only in [[start]] and the at clause", "line counts differ");
  else if (changed.length === 2 && changed[0] === 1 && changed[1] === 7) {
    ok("A and B drivers differ only in line 1 ([[start …]]) and line 7 (the at clause)", `lines ${changed.join(", ")}`);
  } else {
    bad("A and B drivers differ only in [[start]] and the at clause", `changed lines: ${changed.join(", ")}`);
  }
}

// --- the execution proofs (raw profile, handle in rdi) -----------------------

let bImage: Uint8Array | null = null;
try {
  const r = compile(bSource, "uart-driver-b.argus", "raw");
  if (r.elf !== null || !r.image) throw new Error("raw profile did not produce a flat image");
  bImage = r.image;
  if (bImage.length === 0) throw new Error("empty image");
  if (bImage[0] === 0x7f && bImage[1] === 0x45 && bImage[2] === 0x4c && bImage[3] === 0x46) {
    throw new Error("image starts with an ELF header");
  }
  for (let i = 0; i + 1 < bImage.length; i += 1) {
    if (bImage[i] === 0x0f && bImage[i + 1] === 0x05) throw new Error(`syscall opcode 0f 05 at offset ${i}`);
  }
  if (bImage[bImage.length - 1] !== 0xc3) throw new Error("image does not end in ret");
  ok("uart-driver-b.argus raw image: flat, no 0f 05, ends in ret", `${bImage.length} bytes`);
} catch (err) {
  bad("uart-driver-b.argus raw image", (err as Error).message);
}

if (bImage) {
  runDevice("B ready: handle from rdi -> exit 0, byte 65 written at offset 4", "ready", DEV_B_ADDR, bImage, {
    result: 0,
    reads: 1,
    writes: 1,
    data4: 65,
  });
  runDevice("B timeout: STATUS 0 -> exit 1 after exactly 16 reads, offset 4 untouched", "timeout", DEV_B_ADDR, bImage, {
    result: 1,
    reads: 16,
    writes: 0,
    data4: 0,
  });
  runDevice("B re-read: STATUS 0 then 1 -> exit 0 on the second read, exactly 2 reads", "reread", DEV_B_ADDR, bImage, {
    result: 0,
    reads: 2,
    writes: 1,
    data4: 65,
  });
  // The same image at a second address: nothing in it can be hard-coded.
  runDevice("B ready at a second loader-chosen address (0x3000_0000)", "ready", DEV_C_ADDR, bImage, {
    result: 0,
    reads: 1,
    writes: 1,
    data4: 65,
  });
}

// --- the handle beats the `at` clause when both are present ------------------

{
  const src = `[[start (uart : uart)]]
[[effects io, device]]
[[device uart : at 0:u64, span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
uart.status >> read >> seen
seen, 1:u8 >> and >> bit
bit, 1:u8 >> eq >> ok
ok >> fork >> go, stop
[[go]]
  uart.data, 65:u8 >> write
  0:u8 >> code
[[end]]
[[stop]]
  1:u8 >> code
[[end]]
code >> !exit
[[end]]
`;
  try {
    const r = compile(src, "handle-beats-at.argus", "raw");
    if (!r.image) throw new Error("no raw image");
    // The `at` address is 0 and nothing is mapped there: if the image used it,
    // the harness would see a fault outside the device page and fail.
    runDevice("a handle takes precedence over the `at` clause", "ready", DEV_B_ADDR, r.image, {
      result: 0,
      reads: 1,
      writes: 1,
      data4: 65,
    });
  } catch (err) {
    bad("a handle takes precedence over the `at` clause", (err as Error).message);
  }
}

// --- Linux profile: compiles, is not run ------------------------------------

try {
  const r = compile(bSource, "uart-driver-b.argus", "linux");
  if (!r.elf || r.elf[0] !== 0x7f || r.elf[1] !== 0x45) throw new Error("linux profile did not produce an ELF");
  ok("uart-driver-b.argus linux profile compiles (not run: a Linux ELF entry gets no ARGUS handle in rdi)");
} catch (err) {
  bad("uart-driver-b.argus linux profile compiles", (err as Error).message);
}

// --- positive: the entry port and the nominal type ---------------------------

function compileOk(name: string, source: string): void {
  try {
    compile(source, `${name}.argus`, "raw");
    ok(name);
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
  }
}

compileOk(
  "the stage B surface from the spec compiles: [[start (dev : uart)]] and dev.status",
  `[[start (dev : uart)]]
[[effects io, device]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
dev.status >> read >> seen
seen, 1:u8 >> and >> bit
dev.data, bit >> write
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "a device without `at` and with no port is fine as long as no register is named",
  `[[start]]
[[effects io, device]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "stage A still compiles: [[start]] with a device that has `at`",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
uart.status >> read >> seen
seen, 1:u8 >> and >> bit
uart.data, bit >> write
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "a device with `at` and an entry port of its type compiles",
  `[[start (uart : uart)]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
uart.status >> read >> seen
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "the handle is usable inside a region that declares !device",
  `[[start (dev : uart)]]
[[effects io, device]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
[[region poll : () -> (v:u8) !device]]
  dev.status >> read >> seen
  seen >> v
[[end]]
>> poll >> x
x >> !exit
[[end]]
`,
);

// --- static checks: a program without a handle cannot name a register --------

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
    if (!/:\d+:\d+: error: /.test(text)) {
      bad(name, `diagnostic has no line:col: ${text}`);
      return;
    }
    if (expected.test(text)) {
      ok(name, text.split("\n")[0]);
    } else {
      bad(name, `error did not match ${expected}:\n     ${text.replace(/\n/g, "\n     ")}`);
    }
  }
}

const NO_AT = `[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
`;
const TAIL = `0:u8 >> !exit
[[end]]
`;

reject(
  "NEGATIVE: no entry port of the type -> the register cannot be named",
  `[[start]]
[[effects io, device]]
${NO_AT}uart.status >> read >> seen
${TAIL}`,
  /:7:1: error: cannot name register 'uart\.status': device 'uart' has no 'at' address and the graph has no entry port of type 'uart'/,
);

reject(
  "NEGATIVE: a port of another device type does not unlock this device's register",
  `[[start (scr : lcd)]]
[[effects io, device]]
[[device lcd : span 8:u64]]
  [[register on : 0:u64, u8, write, volatile]]
[[end]]
${NO_AT}uart.status >> read >> seen
${TAIL}`,
  /:10:1: error: cannot name register 'uart\.status': device 'uart' has no 'at' address and the graph has no entry port of type 'uart'/,
);

reject(
  "NEGATIVE: a write through a handle-less device is refused too",
  `[[start]]
[[effects io, device]]
${NO_AT}uart.data, 65:u8 >> write
${TAIL}`,
  /:7:1: error: cannot name register 'uart\.data': device 'uart' has no 'at' address and the graph has no entry port of type 'uart'/,
);

reject(
  "NEGATIVE: a handle cannot be read as a value",
  `[[start (dev : uart)]]
[[effects io, device]]
${NO_AT}dev >> bind >> h
${TAIL}`,
  /:7:1: error: 'dev' is a device handle, not a value — access its registers as 'dev\.<register>'/,
);

reject(
  "NEGATIVE: an entry port must name a declared device type",
  `[[start (dev : u64)]]
[[effects io, device]]
${NO_AT}${TAIL}`,
  /:1:10: error: entry port 'dev' has type 'u64' — an entry port takes a device type declared with \[\[device\]\]: uart/,
);

reject(
  "NEGATIVE: an entry port of an undeclared device type",
  `[[start (dev : lcd)]]
[[effects io, device]]
${NO_AT}${TAIL}`,
  /:1:10: error: entry port 'dev' has type 'lcd' — an entry port takes a device type declared with \[\[device\]\]: uart/,
);

reject(
  "NEGATIVE: at most one entry port (one handle in rdi)",
  `[[start (dev : uart, scr : uart)]]
[[effects io, device]]
${NO_AT}dev.status >> read >> seen
${TAIL}`,
  /:1:22: error: the entry has 2 ports — the loader passes one device handle in rdi, so at most one entry port is supported/,
);

reject(
  "NEGATIVE: an unknown register through a handle lists the declared ones",
  `[[start (dev : uart)]]
[[effects io, device]]
${NO_AT}dev.ctrl >> read >> seen
${TAIL}`,
  /:7:5: error: unknown register 'dev\.ctrl' — device 'uart' declares: status, data/,
);

reject(
  "NEGATIVE: a region cannot take a device handle as a parameter yet",
  `[[start (dev : uart)]]
[[effects io, device]]
${NO_AT}[[region poll : (d : uart) -> (v:u8) !device]]
  d.status >> read >> v
[[end]]
[[poll]] >> x
x >> !exit
[[end]]
`,
  /:7:22: error: unknown type 'uart' — the seed knows u8, u16, u32, u64, i8, i16, i32, i64, bool, status/,
);

reject(
  "NEGATIVE: no integer converts to a handle (read still takes a register)",
  `[[start (dev : uart)]]
[[effects io, device]]
${NO_AT}536870912:u64 >> read >> seen
${TAIL}`,
  /:7:1: error: read takes a device register/,
);

reject(
  "NEGATIVE: the handle does not convert to an integer",
  `[[start (dev : uart)]]
[[effects io, device]]
${NO_AT}dev >> zext u64 >> n
${TAIL}`,
  /error: zext converts an integer, got unknown|:7:1: error:/,
);

reject(
  "NEGATIVE: the effect rule still holds through a handle",
  `[[start (dev : uart)]]
[[effects io]]
${NO_AT}dev.status >> read >> seen
${TAIL}`,
  /reading register 'dev\.status' requires the 'device' effect, which the graph does not declare/,
);

reject(
  "NEGATIVE: a device header with no binding clause at all is refused",
  `[[start]]
[[effects io, device]]
[[device uart : 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
${TAIL}`,
  /:3:17: error: expected 'at ADDR:u64, span N:u64' or 'span N:u64'/,
);

reject(
  "NEGATIVE: stage B keeps the A checks — register beyond span",
  `[[start (dev : uart)]]
[[effects io, device]]
[[device uart : span 4:u64]]
  [[register status : 0:u64, u8, read, volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
${TAIL}`,
  /:5:\d+: error: register 'uart\.data' \(offset 4, u8\) ends at 5, beyond device 'uart' span 4/,
);

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
