#!/usr/bin/env bun
// ARGUS — memory/MMIO variant A tests.
//
//   bun run test/device-tests.ts
//
// The execution proofs run the raw profile under test/device-harness.c, which
// maps the device page at 268435456 (0x1000_0000), never executable, and
// counts every access. Three cases: ready, timeout (exactly 16 reads, offset 4
// untouched) and re-read (STATUS 0 then 1 -> transmits on the second read with
// exactly 2 reads). The Linux profile compiles the same source but is not run:
// nothing maps the device page in that process.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-device-"));
const HARNESS_SRC = join(ROOT, "test/device-harness.c");
const HARNESS = join(OUT, "device-harness");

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

function hasSyscallOpcode(img: Uint8Array): number {
  for (let i = 0; i + 1 < img.length; i += 1) {
    if (img[i] === 0x0f && img[i + 1] === 0x05) return i;
  }
  return -1;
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

function runDevice(name: string, mode: string, image: Uint8Array, exp: Expect): void {
  const path = join(OUT, `${mode}.raw`);
  writeFileSync(path, image);
  const proc = Bun.spawnSync([HARNESS, mode, path], { stdout: "pipe", stderr: "pipe" });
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
    `result=${got.result}, reads=${got.reads}, writes=${got.writes}, byte@4=${got.data4}, code=${codePerms}, device=${devPerms}`,
  );
}

// --- the execution proofs (raw profile) -------------------------------------

const driverSource = readFileSync(join(ROOT, "examples/uart-driver.argus"), "utf8");

let rawImage: Uint8Array | null = null;
try {
  const r = compile(driverSource, "uart-driver.argus", "raw");
  if (r.elf !== null || !r.image) throw new Error("raw profile did not produce a flat image");
  rawImage = r.image;
  if (rawImage.length === 0) throw new Error("empty image");
  if (rawImage[0] === 0x7f && rawImage[1] === 0x45 && rawImage[2] === 0x4c && rawImage[3] === 0x46) {
    throw new Error("image starts with an ELF header");
  }
  const at = hasSyscallOpcode(rawImage);
  if (at >= 0) throw new Error(`image contains syscall opcode 0f 05 at offset ${at}`);
  if (rawImage[rawImage.length - 1] !== 0xc3) throw new Error("image does not end in ret");
  ok("uart-driver.argus raw image: flat, no 0f 05, ends in ret", `${rawImage.length} bytes`);
} catch (err) {
  bad("uart-driver.argus raw image", (err as Error).message);
}

if (rawImage) {
  runDevice("ready: STATUS bit 0 set -> exit 0, byte 65 written at offset 4", "ready", rawImage, {
    result: 0,
    reads: 1,
    writes: 1,
    data4: 65,
  });
  runDevice("timeout: STATUS 0 -> exit 1 after exactly 16 reads, offset 4 untouched", "timeout", rawImage, {
    result: 1,
    reads: 16,
    writes: 0,
    data4: 0,
  });
  runDevice("re-read: STATUS 0 then 1 -> exit 0 on the second read, exactly 2 reads", "reread", rawImage, {
    result: 0,
    reads: 2,
    writes: 1,
    data4: 65,
  });
}

// --- Linux profile: compiles, is not run ------------------------------------

try {
  const r = compile(driverSource, "uart-driver.argus", "linux");
  if (!r.elf || r.elf.length < 4 || r.elf[0] !== 0x7f || r.elf[1] !== 0x45) {
    throw new Error("linux profile did not produce an ELF");
  }
  ok("uart-driver.argus linux profile compiles (not run: nothing maps the device page there)");
} catch (err) {
  bad("uart-driver.argus linux profile compiles", (err as Error).message);
}

// --- positive: the register map does not depend on the address clause -------

function compileOk(name: string, source: string): void {
  try {
    compile(source, `${name}.argus`, "raw");
    ok(name);
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
  }
}

compileOk(
  "same register map with a different `at` address compiles",
  `[[start]]
[[effects io, device]]
[[device uart : at 536870912:u64, span 8:u64]]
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
  "all register widths compile (u8, u16, u32, u64)",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 32:u64]]
  [[register a : 0:u64, u8, read, volatile]]
  [[register b : 2:u64, u16, read, volatile]]
  [[register c : 4:u64, u32, read, volatile]]
  [[register d : 8:u64, u64, read, volatile]]
  [[register e : 16:u64, u64, write, volatile]]
[[end]]
uart.a >> read >> va
uart.b >> read >> vb
uart.c >> read >> vc
uart.d >> read >> vd
uart.e, vd >> write
0:u8 >> !exit
[[end]]
`,
);

// --- static checks: every invalid program is rejected with a location -------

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

const HEAD = `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
`;
const TAIL = `0:u8 >> !exit
[[end]]
`;

reject(
  "negative device address",
  `[[start]]
[[effects io, device]]
[[device uart : at -268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /:3:20: error: device address cannot be negative: got -268435456/,
);

reject(
  "negative device span",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span -8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /:3:40: error: device span cannot be negative: got -8/,
);

reject(
  "negative register offset",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : -8:u64, u8, read, volatile]]
[[end]]
uart.status >> read >> seen
seen >> !exit
[[end]]
`,
  /:4:23: error: register offset cannot be negative: got -8/,
);

reject(
  "register beyond span",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 4:u64]]
  [[register status : 0:u64, u8, read, volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /:5:\d+: error: register 'uart\.data' \(offset 4, u8\) ends at 5, beyond device 'uart' span 4/,
);

reject(
  "overlapping registers",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u16, read, volatile]]
  [[register data   : 1:u64, u8, write, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /:5:\d+: error: register 'uart\.data' \(offset 1, u8\) overlaps register 'uart\.status'/,
);

reject(
  "misaligned offset",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
  [[register data   : 2:u64, u32, write, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /:5:\d+: error: register 'uart\.data' offset 2 is not aligned to its width u32/,
);

reject(
  "unknown register lists the declared registers with line and column",
  `${HEAD}uart.ctrl >> read >> seen
${TAIL}`,
  /:7:6: error: unknown register 'uart\.ctrl' — device 'uart' declares: status, data/,
);

reject(
  "unknown device",
  `${HEAD}lcd.status >> read >> seen
${TAIL}`,
  /:7:1: error: unknown device 'lcd' — declared devices: uart/,
);

reject(
  "read on a write-only register",
  `${HEAD}uart.data >> read >> seen
${TAIL}`,
  /:7:6: error: register 'uart\.data' is write-only; it cannot be read/,
);

reject(
  "write on a read-only register",
  `${HEAD}uart.status, 65:u8 >> write
${TAIL}`,
  /:7:6: error: register 'uart\.status' is read-only; it cannot be written/,
);

reject(
  "graph without the device effect naming a register",
  `[[start]]
[[effects io]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
uart.status >> read >> seen
${TAIL}`,
  /reading register 'uart\.status' requires the 'device' effect, which the graph does not declare/,
);

reject(
  "region without the device effect naming a register",
  `${HEAD}[[region poll : () -> (v:u8) !none]]
  uart.status >> read >> seen
  seen >> v
[[end]]
poll >> x
x >> !exit
[[end]]
`,
  /region 'poll' does not declare/,
);

reject(
  "region with !io but not !device naming a register",
  `${HEAD}[[region poll : () -> (v:u8) !io]]
  uart.status >> read >> seen
  seen >> v
[[end]]
poll >> x
x >> !exit
[[end]]
`,
  /reading register 'uart\.status' requires the 'device' effect, which region 'poll' does not declare/,
);

reject(
  "write value type must match the register width",
  `${HEAD}uart.data, 65:u64 >> write
${TAIL}`,
  /write to 'uart\.data' expects u8, got u64/,
);

reject(
  "a register is not a value",
  `${HEAD}uart.status >> bind >> x
${TAIL}`,
  /register 'uart\.status' is a device register — access it with 'read' or 'write', not as a value/,
);

reject(
  "no integer converts to a device address",
  `${HEAD}268435456:u64 >> read >> seen
${TAIL}`,
  /read takes a device register/,
);

reject(
  "write with no value",
  `${HEAD}uart.data >> write
${TAIL}`,
  /write takes a device register and a value, got 1 operand/,
);

reject(
  "register must be volatile",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register data : 4:u64, u8, write, mutable]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /must be declared volatile/,
);

reject(
  "device header needs a binding clause (`at ADDR:u64, span N:u64` or `span N:u64`)",
  `[[start]]
[[effects io, device]]
[[device uart : 268435456:u64, span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /:3:17: error: expected 'at ADDR:u64, span N:u64' or 'span N:u64'/,
);

reject(
  "device declared after the regions",
  `[[start]]
[[effects io, device]]
[[region poll : () -> (v:u8) !none]]
  0:u8 >> v
[[end]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
poll >> x
x >> !exit
[[end]]
`,
  /\[\[device\]\] must be declared before the regions/,
);

reject(
  "register outside a device block",
  `[[start]]
[[effects io, device]]
[[register status : 0:u64, u8, read, volatile]]
0:u8 >> !exit
[[end]]
`,
  /\[\[register\]\] must appear inside a \[\[device \.\.\.\]\] block/,
);

reject(
  "duplicate register in a device",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
  [[register status : 4:u64, u8, write, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /duplicate register 'status' in device 'uart'/,
);

reject(
  "span 0",
  `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 0:u64]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /device 'uart' has span 0/,
);

reject(
  "address + span overflows u64",
  `[[start]]
[[effects io, device]]
[[device uart : at 18446744073709551615:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
  /device 'uart': address \+ span exceeds u64/,
);

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
