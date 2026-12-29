#!/usr/bin/env bun
// ARGUS — memory/MMIO stage C tests (variant 1): a loader-given window, buffers,
// `read`/`write`/`length`, effect `memory`, error 74.
//
//   bun run test/memory-c-tests.ts
//
// The loader contract is rdi = base, rsi = length, stored in entry slots 2 and
// 3. Every runtime proof runs the raw image under test/device-harness.c in its
// `window` mode: the page is filled with 0xA5 and armed PROT_NONE, the base is
// passed in rdi and the length in rsi, the handler journals every access
// (offset, size, direction) and fails if any byte touched lies at or beyond the
// length, and after the run no byte outside [base, base+len) may have changed.
//
// The rows of MEMORY-C-ATTACKS.md are covered by name:
//   A1 overflow of offset+width ........... "A1: ..."
//   A2 huge / negative length ............. "A2: ..."
//   A3 zero-length window ................. "A3: ..."
//   A4 unaligned handle / page end ........ "A4: ..."
//   A5 per-access check, not hoisted ...... "A5: ..."
//   A6 write path ......................... "A6: ..."
//   A7 runtime length, not a static limit . "A7: ..."
//   A8 device volatility unchanged ........ device-tests.ts and device-b-tests.ts
//                                           (reads=1, writes=1 / reads=16 / reads=2),
//                                           both part of `test:all`
//   A9 right code (74, not 70/71/73) ...... "A9: ...", plus BOUNDS: 74 and the
//                                           trap 74 case in conformance/

import { mkdtempSync, readFileSync, writeFileSync, chmodSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-memory-c-"));
const HARNESS_SRC = join(ROOT, "test/device-harness.c");
const HARNESS = join(OUT, "device-harness");

const PAGE = 4096;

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

interface WinResult {
  result: number;
  reads: number;
  writes: number;
  journal: string;
  changed: number;
  outside: string;
  bytes: string;
  callee_saved: string;
}

interface WinExpect {
  result: number;
  reads?: number;
  writes?: number;
  journal?: string;
  changed?: number;
}

function compileRaw(name: string, source: string): Uint8Array | null {
  try {
    const r = compile(source, `${name}.argus`, "raw");
    if (r.elf !== null || !r.image) throw new Error("raw profile did not produce a flat image");
    return r.image;
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
    return null;
  }
}

let seq = 0;

/** Run a raw image under the window loader: rdi = base, rsi = length. */
function runWindow(
  name: string,
  source: string,
  opts: { len: number | bigint; delta?: number },
  exp: WinExpect,
): WinResult | null {
  const image = compileRaw(name, source);
  if (!image) return null;
  if (image[0] === 0x7f && image[1] === 0x45 && image[2] === 0x4c && image[3] === 0x46) {
    bad(name, "image starts with an ELF header");
    return null;
  }
  for (let i = 0; i + 1 < image.length; i += 1) {
    if (image[i] === 0x0f && image[i + 1] === 0x05) {
      bad(name, `syscall opcode 0f 05 at offset ${i}`);
      return null;
    }
  }
  if (image[image.length - 1] !== 0xc3) {
    bad(name, "image does not end in ret");
    return null;
  }
  seq += 1;
  const path = join(OUT, `win-${seq}.raw`);
  writeFileSync(path, image);
  const args = [HARNESS, "window", path, String(opts.len)];
  if (opts.delta !== undefined) args.push(String(opts.delta));
  const proc = Bun.spawnSync(args, { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode !== 0) {
    bad(name, `harness failed (exit ${proc.exitCode}): ${proc.stderr.toString().trim()}`);
    return null;
  }
  const f = fields(proc.stdout.toString());
  const got: WinResult = {
    result: Number(f.get("result")),
    reads: Number(f.get("reads")),
    writes: Number(f.get("writes")),
    journal: f.get("journal") ?? "?",
    changed: Number(f.get("changed")),
    outside: f.get("outside") ?? "?",
    bytes: f.get("bytes") ?? "?",
    callee_saved: f.get("callee_saved") ?? "?",
  };
  const problems: string[] = [];
  if (got.result !== exp.result) problems.push(`result: expected ${exp.result}, got ${got.result}`);
  if (exp.reads !== undefined && got.reads !== exp.reads) {
    problems.push(`reads: expected ${exp.reads}, got ${got.reads}`);
  }
  if (exp.writes !== undefined && got.writes !== exp.writes) {
    problems.push(`writes: expected ${exp.writes}, got ${got.writes}`);
  }
  if (exp.journal !== undefined && got.journal !== exp.journal) {
    problems.push(`journal: expected ${exp.journal}, got ${got.journal}`);
  }
  if (exp.changed !== undefined && got.changed !== exp.changed) {
    problems.push(`changed bytes: expected ${exp.changed}, got ${got.changed}`);
  }
  if (got.outside !== "ok") problems.push(`a byte outside the window changed (${got.outside})`);
  if (got.callee_saved !== "ok") problems.push(`callee-saved registers changed (${got.callee_saved})`);
  const codePerms = f.get("code_perms") ?? "?";
  if (codePerms.includes("w")) problems.push(`code page is writable (${codePerms})`);
  if (problems.length > 0) {
    bad(name, problems.join("; ") + `  [${proc.stdout.toString().trim()}]`);
    return got;
  }
  ok(
    name,
    `len=${opts.len}${opts.delta !== undefined ? `, base=page+${opts.delta}` : ""}, result=${got.result}, ` +
      `reads=${got.reads}, writes=${got.writes}, journal=${got.journal}, changed=${got.changed}`,
  );
  return got;
}

function expectByte(name: string, got: WinResult | null, position: number, value: number): void {
  if (!got) return;
  const parts = got.bytes.split(",");
  const b = parts[position];
  if (b === undefined || parseInt(b, 16) !== value) {
    bad(name, `byte at window offset ${position}: expected 0x${value.toString(16)}, got '${b}'`);
  }
}

// --- static surface ---------------------------------------------------------

const example = readFileSync(join(ROOT, "examples/window-indexed.argus"), "utf8");
{
  let okAll = true;
  for (const profile of ["raw", "linux"] as const) {
    try {
      compile(example, "window-indexed.argus", profile);
    } catch (err) {
      okAll = false;
      bad(`examples/window-indexed.argus compiles (${profile})`, (err as Error).message);
    }
  }
  if (okAll) ok("examples/window-indexed.argus compiles in both profiles (the spec's variant 1 example)");
}

function compileOk(name: string, source: string): void {
  try {
    compile(source, `${name}.argus`, "raw");
    ok(name);
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
  }
}

function reject(name: string, source: string, expected: RegExp): void {
  try {
    compile(source, `${name}.argus`, "raw");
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
    if (expected.test(text)) ok(name, text.split("\n")[0]);
    else bad(name, `error did not match ${expected}:\n     ${text.replace(/\n/g, "\n     ")}`);
  }
}

compileOk(
  "a window with a buffer compiles: [[window win : u8]] and [[buffer scratch : u8, 32:u64]]",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
[[buffer scratch : u8, 32:u64]]
win, 0:u64 >> read >> first
scratch, 0:u64, first >> write
scratch, 0:u64 >> read >> again
scratch >> length >> n
win >> length >> len
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "every element width compiles for a window and a buffer (u8, u16, u32, u64)",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u32]]
[[buffer b8 : u8, 4:u64]]
[[buffer b16 : u16, 4:u64]]
[[buffer b32 : u32, 4:u64]]
[[buffer b64 : u64, 4:u64]]
win, 0:u64 >> read >> a
win, 0:u64, 7:u32 >> write
b8, 0:u64 >> read >> x8
b8, 0:u64, 1:u8 >> write
b16, 0:u64 >> read >> x16
b16, 0:u64, 1:u16 >> write
b32, 0:u64 >> read >> x32
b32, 0:u64, 1:u32 >> write
b64, 0:u64 >> read >> x64
b64, 0:u64, 1:u64 >> write
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "a read-only window compiles for read and length",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8, read]]
win, 0:u64 >> read >> b
win >> length >> n
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "a region that declares !memory can read and write the window and the buffer",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
[[buffer scratch : u8, 8:u64]]
[[region poke : (i:u64, v:u8) -> (done:u8) !memory]]
  win, i, v >> write
  scratch, i, v >> write
  scratch, i >> read >> done
[[end]]
0:u64, 65:u8 >> poke >> d
win, 0:u64 >> read >> x
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "a program with a buffer and no window needs no entry port",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 16:u64]]
scratch, 3:u64, 9:u8 >> write
scratch, 3:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
);

compileOk(
  "a buffer may be accessed through a non-constant index (checked at run time)",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 16:u64]]
3:u64 >> bind >> i
scratch, i >> read >> v
scratch, i, v >> write
0:u8 >> !exit
[[end]]
`,
);

// --- static rejections ------------------------------------------------------

const WINDOW_HEAD = `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
`;
const TAIL = `0:u8 >> !exit
[[end]]
`;

reject(
  "NEGATIVE: a window with no entry port of its type is never bound to the loader",
  `[[start]]
[[effects io, memory]]
[[window win : u8]]
${TAIL}`,
  /:3:10: error: window 'win' is never bound to the loader — declare \[\[start \(h : win\)\]\] so the base arrives in rdi and the length in rsi/,
);

reject(
  "NEGATIVE: at most one window per program",
  `${WINDOW_HEAD}[[window win2 : u8]]
${TAIL}`,
  /:4:10: error: more than one \[\[window\]\] — the loader passes one base in rdi and one length in rsi, so a program has at most one window/,
);

reject(
  "NEGATIVE: write on a read-only window",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8, read]]
win, 0:u64, 65:u8 >> write
${TAIL}`,
  /:4:1: error: window 'win' is read-only; it cannot be written/,
);

reject(
  "NEGATIVE: a window is not a value — win >> x",
  `${WINDOW_HEAD}win >> x
${TAIL}`,
  /:4:1: error: a window is not a value — access it as 'win, <index>'/,
);

reject(
  "NEGATIVE: a buffer is not a value — scratch >> x",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 8:u64]]
scratch >> x
${TAIL}`,
  /:4:1: error: a buffer is not a value — access it as 'scratch, <index>'/,
);

reject(
  "NEGATIVE: a window does not convert to an integer",
  `${WINDOW_HEAD}win >> zext u64 >> n
${TAIL}`,
  /error: a window is not a value/,
);

reject(
  "NEGATIVE: a constant index over a buffer's COUNT is refused at the read",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 32:u64]]
scratch, 32:u64 >> read >> v
${TAIL}`,
  /:4:10: error: index 32 is out of range for buffer 'scratch' — COUNT is 32, so a constant index must be less than 32/,
);

reject(
  "NEGATIVE: a constant index over a buffer's COUNT is refused at the write",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u16, 4:u64]]
scratch, 4:u64, 1:u16 >> write
${TAIL}`,
  /:4:10: error: index 4 is out of range for buffer 'scratch' — COUNT is 4, so a constant index must be less than 4/,
);

reject(
  "NEGATIVE: the index into a window must be u64",
  `${WINDOW_HEAD}win, 1:u8 >> read >> b
${TAIL}`,
  /:4:6: error: the index into window 'win' is u64, got u8/,
);

reject(
  "NEGATIVE: the index into a buffer must be u64",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 8:u64]]
1:u32 >> bind >> i
scratch, i >> read >> v
${TAIL}`,
  /:5:10: error: the index into buffer 'scratch' is u64, got u32/,
);

reject(
  "NEGATIVE: the value written is exactly WIDTH (no implicit conversion)",
  `${WINDOW_HEAD}win, 0:u64, 300:u16 >> write
${TAIL}`,
  /:4:13: error: write to window 'win' expects u8, got u16/,
);

reject(
  "NEGATIVE: read needs the memory effect on the graph",
  `[[start (w : win)]]
[[effects io]]
[[window win : u8]]
win, 0:u64 >> read >> b
${TAIL}`,
  /:4:1: error: reading window 'win' requires the 'memory' effect, which the graph does not declare/,
);

reject(
  "NEGATIVE: write needs the memory effect on the graph",
  `[[start (w : win)]]
[[effects io]]
[[window win : u8]]
win, 0:u64, 1:u8 >> write
${TAIL}`,
  /:4:21: error: writing window 'win' requires the 'memory' effect, which the graph does not declare/,
);

reject(
  "NEGATIVE: length needs the memory effect on the graph",
  `[[start (w : win)]]
[[effects io]]
[[window win : u8]]
win >> length >> n
${TAIL}`,
  /:4:1: error: 'length' of window 'win' requires the 'memory' effect, which the graph does not declare/,
);

reject(
  "NEGATIVE: a region that touches memory must declare !memory",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
[[region get : (i:u64) -> (v:u8) !none]]
  win, i >> read >> v
[[end]]
0:u64 >> get >> b
${TAIL}`,
  /:5:3: error: reading window 'win' requires the 'memory' effect, which region 'get' does not declare/,
);

reject(
  "NEGATIVE: a call to a !memory region needs memory on the graph",
  `[[start (w : win)]]
[[effects io]]
[[window win : u8]]
[[region get : (i:u64) -> (v:u8) !memory]]
  win, i >> read >> v
[[end]]
0:u64 >> get >> b
${TAIL}`,
  /region 'get' requires effect 'memory', which the graph does not declare/,
);

reject(
  "NEGATIVE: length on a device is refused (a device has no length value)",
  `[[start (uart : uart)]]
[[effects io, device]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
uart >> length >> n
${TAIL}`,
  /:6:1: error: length takes a window or a buffer name, not a device/,
);

reject(
  "NEGATIVE: read on a device with an index is refused",
  `[[start (uart : uart)]]
[[effects io, device]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
uart, 0:u64 >> read >> b
${TAIL}`,
  /:6:1: error: read takes a window or a buffer name, not a device/,
);

reject(
  "NEGATIVE: [[window]] must be declared before the regions",
  `[[start (w : win)]]
[[effects io, memory]]
[[region r : (i:u64) -> (v:u8) !memory]]
  win, i >> read >> v
[[end]]
[[window win : u8]]
0:u64 >> r >> b
${TAIL}`,
  /:6:1: error: \[\[window\]\] must be declared before the regions/,
);

reject(
  "NEGATIVE: [[buffer]] must be declared before the regions",
  `[[start]]
[[effects io, memory]]
[[region r : (i:u64) -> (v:u8) !none]]
  0:u8 >> v
[[end]]
[[buffer scratch : u8, 4:u64]]
0:u64 >> r >> b
${TAIL}`,
  /:6:1: error: \[\[buffer\]\] must be declared before the regions/,
);

reject(
  "NEGATIVE: a buffer with COUNT 0 is refused",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 0:u64]]
${TAIL}`,
  /:3:10: error: buffer 'scratch' has COUNT 0 — a buffer holds at least one element/,
);

reject(
  "NEGATIVE: a buffer larger than the stage limit is refused",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 70000:u64]]
${TAIL}`,
  /:3:10: error: buffer 'scratch' is 70000 bytes — a buffer is at most 65536 bytes in this stage/,
);

reject(
  "NEGATIVE: a device and a window cannot share a name",
  `[[start (uart : uart)]]
[[effects io, device, memory]]
[[window uart : u8]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
${TAIL}`,
  /:3:10: error: duplicate name 'uart' — a device, a window and a buffer share one namespace/,
);

reject(
  "NEGATIVE: an entry port of an undeclared type names the window clause too",
  `[[start (w : lcd)]]
[[effects io, memory]]
[[window win : u8]]
${TAIL}`,
  /:1:10: error: entry port 'w' has type 'lcd' — an entry port takes a device type declared with \[\[device\]\]: win, or a window declared with \[\[window\]\]/,
);

reject(
  "NEGATIVE: a window width must be u8, u16, u32 or u64",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : f32]]
${TAIL}`,
  /:3:16: error: window width must be one of u8, u16, u32, u64, got 'f32'/,
);

reject(
  "NEGATIVE: a buffer count must be u64",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 32:u32]]
${TAIL}`,
  /:3:27: error: a buffer count is u64, got 'u32'/,
);

reject(
  "NEGATIVE: the entry port's own name is not a value",
  `${WINDOW_HEAD}w, 0:u64 >> read >> b
${TAIL}`,
  /:4:1: error: read takes a window or a buffer name, not a device/,
);

// --- runtime: A1 ------------------------------------------------------------
// offset + width overflows; the classic `offset <= len - width` form wraps
// when len < width. len 4, u64 at 0 -> 74, zero accesses; again with len 7;
// positive next door: offset = len - width succeeds, len - width + 1 -> 74.

runWindow(
  "A1: len 4, u64 at index 0 (len < width) -> 74, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 4 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

runWindow(
  "A1: len 7, u64 at index 0 -> 74, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 7 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

runWindow(
  "A1: positive: len 16, u64 at index 1 (= len - width) succeeds, one read at offset 8",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 1:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 16 },
  { result: 0, reads: 1, writes: 0, journal: "8:8:R", changed: 0 },
);

runWindow(
  "A1: len 16, u64 at index 2 (= len - width + 1) -> 74, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 2:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 16 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

// --- runtime: A2 ------------------------------------------------------------
// Huge length from the loader: the comparison is unsigned on a u64 length.
// The length is read back unchanged (2^64-1, not -1), an in-window access is
// judged unsigned, and an index that would wrap the offset arithmetic is 70
// with zero accesses — never a wrapped address.

runWindow(
  "A2: len 2^64-1: length reads back as 2^64-1 and an in-window u64 read is judged unsigned",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win >> length >> n
n, 18446744073709551615:u64 >> eq >> big
big >> fork >> yes, no
[[yes]]
  0:u8 >> code
[[end]]
[[no]]
  1:u8 >> code
[[end]]
win, 0:u64 >> read >> v
code >> !exit
[[end]]
`,
  { len: 18446744073709551615n },
  { result: 0, reads: 1, writes: 0, journal: "0:8:R", changed: 0 },
);

runWindow(
  "A2: len 2^64-1, u64 at index len -> offset arithmetic would wrap -> 70, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win >> length >> n
win, n >> read >> past
0:u8 >> !exit
[[end]]
`,
  { len: 18446744073709551615n },
  { result: 70, reads: 0, writes: 0, journal: "-", changed: 0 },
);

runWindow(
  "A2: len 2^64-1, u8 at index 2^64-1 -> (i+1)*1 wraps to 0 -> 70, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 18446744073709551615:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 18446744073709551615n },
  { result: 70, reads: 0, writes: 0, journal: "-", changed: 0 },
);

// --- runtime: A3 ------------------------------------------------------------
// A zero-length window: nothing is in it.

runWindow(
  "A3: len 0, u8 at index 0 -> 74, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 0 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

const A3_EDGE = `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 0:u64 >> read >> v
win, 1:u64 >> read >> past
0:u8 >> !exit
[[end]]
`;

runWindow("A3: len 1, u8 at index 0 succeeds and the read at index 1 is 74", A3_EDGE, { len: 1 }, {
  result: 74,
  reads: 1,
  writes: 0,
  journal: "0:1:R",
  changed: 0,
});

runWindow("A3: len 2, the same image reads index 0 and index 1 (both in the window)", A3_EDGE, { len: 2 }, {
  result: 0,
  reads: 2,
  writes: 0,
  journal: "0:1:R|1:1:R",
  changed: 0,
});

// --- runtime: A4 ------------------------------------------------------------
// An unaligned handle, and a window that ends exactly at the page's end: the
// check must stop the access before it leaves the window, never fault outside
// the page.

runWindow(
  "A4: unaligned handle (base = page+1), len 7, u64 at index 0 -> 74, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 7, delta: 1 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

runWindow(
  "A4: unaligned handle 4 bytes before the page end, len 4, u64 at index 0 -> 74, no fault past the page",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 4, delta: PAGE - 4 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

runWindow(
  "A4: 8-byte window at the page end, u64 at index 1 -> 74, zero accesses",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 1:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 8, delta: PAGE - 8 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

runWindow(
  "A4: 8-byte window at the page end, u64 at index 0 succeeds inside the page",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 8, delta: PAGE - 8 },
  { result: 0, reads: 1, writes: 0, journal: "0:8:R", changed: 0 },
);

// --- runtime: A5 ------------------------------------------------------------
// The check is per access, not hoisted to the entry: the same image is run
// with two lengths, and the second access is judged against the length it was
// given.

const A5_SOURCE = `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 0:u64 >> read >> a
win, 4:u64 >> read >> b
0:u8 >> !exit
[[end]]
`;

runWindow("A5: len 4: first access ok, second access at 4 -> 74, exactly one read", A5_SOURCE, { len: 4 }, {
  result: 74,
  reads: 1,
  writes: 0,
  journal: "0:1:R",
  changed: 0,
});

runWindow("A5: the same image with len 8: both accesses checked and both succeed", A5_SOURCE, { len: 8 }, {
  result: 0,
  reads: 2,
  writes: 0,
  journal: "0:1:R|4:1:R",
  changed: 0,
});

runWindow("A5: the same image with len 0: the first access is already 74, zero accesses", A5_SOURCE, { len: 0 }, {
  result: 74,
  reads: 0,
  writes: 0,
  journal: "-",
  changed: 0,
});

// --- runtime: A6 ------------------------------------------------------------
// The write path has its own check, and a refused write changes no byte.

runWindow(
  "A6: len 4, u8 write at index 4 -> 74, writes=0, zero bytes changed",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 4:u64, 65:u8 >> write
0:u8 >> !exit
[[end]]
`,
  { len: 4 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

const A6_POS = `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 4:u64, 65:u8 >> write
0:u8 >> !exit
[[end]]
`;

{
  const got = runWindow("A6: positive: len 5, the write at index 4 happens exactly once", A6_POS, { len: 5 }, {
    result: 0,
    reads: 0,
    writes: 1,
    journal: "4:1:W",
    changed: 1,
  });
  expectByte("A6: the byte at offset 4 is 65", got, 4, 65);
}

runWindow(
  "A6: len 4, u64 write at index 0 (a partial write would run past the window) -> 74, zero bytes changed",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64, 66:u64 >> write
0:u8 >> !exit
[[end]]
`,
  { len: 4 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

// --- runtime: A7 ------------------------------------------------------------
// The check is against the length the loader gave, not a static limit: the
// same image, with the same constant index 4, is 74 at len 4 and succeeds at
// len 5.

const A7_SOURCE = `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
win, 4:u64 >> read >> v
0:u8 >> !exit
[[end]]
`;

runWindow("A7: len 4 at run time, access at 4 -> 74 (a static limit would pass it)", A7_SOURCE, { len: 4 }, {
  result: 74,
  reads: 0,
  writes: 0,
  journal: "-",
  changed: 0,
});

runWindow("A7: the same image at len 5: the access at 4 succeeds", A7_SOURCE, { len: 5 }, {
  result: 0,
  reads: 1,
  writes: 0,
  journal: "4:1:R",
  changed: 0,
});

// --- runtime: A9 ------------------------------------------------------------
// The right code: 74, not 70/71/73, and no trap. The case that would wrap:
// len 0, offset 0, width 8.

runWindow(
  "A9: len 0, u64 at index 0 (the wrapping case) -> 74, not 70",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u64]]
win, 0:u64 >> read >> v
0:u8 >> !exit
[[end]]
`,
  { len: 0 },
  { result: 74, reads: 0, writes: 0, journal: "-", changed: 0 },
);

// --- the spec's example, run -------------------------------------------------

runWindow(
  "window-indexed.argus: reads byte 0, writes it to the buffer, writes 66 at byte 1, then index len -> 74",
  example,
  { len: 4 },
  { result: 74, reads: 1, writes: 1, journal: "0:1:R|1:1:W", changed: 1 },
);

// --- buffers -----------------------------------------------------------------

function runRawResult(name: string, source: string, expected: number, profile: "raw" | "linux" = "raw"): void {
  let out: Uint8Array;
  try {
    const r = compile(source, `${name}.argus`, profile);
    out = (profile === "raw" ? r.image : r.elf)!;
    if (!out) throw new Error("no output");
  } catch (err) {
    bad(name, `unexpected compile error: ${(err as Error).message}`);
    return;
  }
  seq += 1;
  const path = join(OUT, `buf-${seq}.${profile === "raw" ? "raw" : "elf"}`);
  writeFileSync(path, out);
  chmodSync(path, 0o755);
  const proc =
    profile === "raw"
      ? Bun.spawnSync([HARNESS, "window", path, "0"], { stdout: "pipe", stderr: "pipe" })
      : Bun.spawnSync([path], { stdout: "pipe", stderr: "pipe" });
  if (profile === "raw") {
    if (proc.exitCode !== 0) {
      bad(name, `harness failed (exit ${proc.exitCode}): ${proc.stderr.toString().trim()}`);
      return;
    }
    const f = fields(proc.stdout.toString());
    const got = Number(f.get("result"));
    if (got !== expected) bad(name, `expected result ${expected}, harness observed ${got}`);
    else if (f.get("callee_saved") !== "ok") bad(name, "callee-saved registers changed");
    else if (f.get("reads") !== "0" || f.get("writes") !== "0") {
      bad(name, `a buffer access touched the window page (reads=${f.get("reads")}, writes=${f.get("writes")})`);
    } else ok(name, `result=${got}, no window access, callee-saved ok`);
    return;
  }
  if (proc.exitCode !== expected) {
    bad(name, `linux exit: expected ${expected}, observed ${proc.exitCode} (${proc.stderr.toString().trim()})`);
  } else {
    ok(name, `linux exit ${proc.exitCode}`);
  }
}

runRawResult(
  "buffer: starts at zero, write 66 at index 3, read it back, and length is COUNT*WIDTH = 32",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 32:u64]]
scratch, 0:u64 >> read >> zero
zero, 0:u8 >> eq >> iszero
iszero >> fork >> fresh, dirty
[[fresh]]
  0:u8 >> c0
[[end]]
[[dirty]]
  1:u8 >> c0
[[end]]
scratch, 3:u64, 66:u8 >> write
scratch, 3:u64 >> read >> got
got, 66:u8 >> eq >> wrote
scratch >> length >> n
n, 32:u64 >> eq >> lenok
wrote >> fork >> w1, w0
[[w1]]
  lenok >> fork >> all, badlen
  [[all]]
    0:u8 >> c1
  [[end]]
  [[badlen]]
    2:u8 >> c1
  [[end]]
[[end]]
[[w0]]
  3:u8 >> c1
[[end]]
c0, c1 >> or >> both
both >> !exit
[[end]]
`,
  0,
);

runRawResult(
  "buffer: the last element (index COUNT-1) is in range",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 8:u64]]
scratch, 7:u64, 9:u8 >> write
scratch, 7:u64 >> read >> v
v, 9:u8 >> eq >> ok
ok >> fork >> good, bad
[[good]]
  0:u8 >> c
[[end]]
[[bad]]
  1:u8 >> c
[[end]]
c >> !exit
[[end]]
`,
  0,
);

runRawResult(
  "buffer: a non-constant index out of range -> 74 before any access",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 4:u64]]
4:u64 >> bind >> i
scratch, i >> read >> v
0:u8 >> !exit
[[end]]
`,
  74,
);

runRawResult(
  "buffer: a non-constant index out of range on the write path -> 74",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 4:u64]]
9:u64 >> bind >> i
scratch, i, 1:u8 >> write
0:u8 >> !exit
[[end]]
`,
  74,
);

runRawResult(
  "buffer: a non-constant index in range works, and the write is visible to the read",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 8:u64]]
2:u64 >> bind >> i
scratch, i, 55:u8 >> write
scratch, i >> read >> v
v, 55:u8 >> eq >> ok
ok >> fork >> good, bad
[[good]]
  0:u8 >> c
[[end]]
[[bad]]
  1:u8 >> c
[[end]]
c >> !exit
[[end]]
`,
  0,
);

runRawResult(
  "buffer: u16, u32 and u64 elements round-trip at their own widths",
  `[[start]]
[[effects io, memory]]
[[buffer b16 : u16, 4:u64]]
[[buffer b32 : u32, 4:u64]]
[[buffer b64 : u64, 4:u64]]
b16, 2:u64, 4097:u16 >> write
b32, 2:u64, 70000:u32 >> write
b64, 2:u64, 4294967297:u64 >> write
b16, 2:u64 >> read >> v16
b32, 2:u64 >> read >> v32
b64, 2:u64 >> read >> v64
v16, 4097:u16 >> eq >> e16
v32, 70000:u32 >> eq >> e32
v64, 4294967297:u64 >> eq >> e64
e16 >> fork >> t1, bad
[[t1]]
  e32 >> fork >> t2, bad
  [[t2]]
    e64 >> fork >> good, bad
    [[good]]
      0:u8 >> c
    [[end]]
    [[bad]]
      1:u8 >> c
    [[end]]
  [[end]]
  [[bad]]
    1:u8 >> c
  [[end]]
[[end]]
[[bad]]
  1:u8 >> c
[[end]]
c >> !exit
[[end]]
`,
  0,
);

runRawResult(
  "buffer: a region with !memory reaches the buffer through the entry anchor",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
[[buffer scratch : u8, 16:u64]]
[[region fetch : (i:u64) -> (v:u8) !memory]]
  scratch, i >> read >> v
[[end]]
[[region put : (i:u64, v:u8) -> (done:u8) !memory]]
  scratch, i, v >> write
  0:u8 >> done
[[end]]
7:u64, 77:u8 >> put >> d
7:u64 >> fetch >> got
got, 77:u8 >> eq >> ok
ok >> fork >> good, bad
[[good]]
  0:u8 >> c
[[end]]
[[bad]]
  1:u8 >> c
[[end]]
c >> !exit
[[end]]
`,
  0,
);

runRawResult(
  "buffer: out of range inside a region -> 74",
  `[[start (w : win)]]
[[effects io, memory]]
[[window win : u8]]
[[buffer scratch : u8, 4:u64]]
[[region fetch : (i:u64) -> (v:u8) !memory]]
  scratch, i >> read >> v
[[end]]
7:u64 >> fetch >> got
0:u8 >> !exit
[[end]]
`,
  74,
);

// The buffer needs no loader, so it runs in the Linux profile too.
runRawResult(
  "buffer: the same program in the Linux profile: write, read back, exit 0",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 32:u64]]
scratch, 5:u64, 42:u8 >> write
scratch, 5:u64 >> read >> v
v, 42:u8 >> eq >> ok
ok >> fork >> good, bad
[[good]]
  0:u8 >> c
[[end]]
[[bad]]
  1:u8 >> c
[[end]]
c >> !exit
[[end]]
`,
  0,
  "linux",
);

runRawResult(
  "buffer: out-of-range trap 74 in the Linux profile",
  `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 4:u64]]
9:u64 >> bind >> i
scratch, i >> read >> v
0:u8 >> !exit
[[end]]
`,
  74,
  "linux",
);

// --- the device surface is untouched ----------------------------------------
// Proof 6 of MEMORY-C-OPTIONS: the `[[register …]]` lines stay byte-for-byte
// identical in A, B and the stage C driver.

{
  const regLines = (src: string): string[] => src.split("\n").filter((l) => l.includes("[[register"));
  const a = regLines(readFileSync(join(ROOT, "examples/uart-driver.argus"), "utf8"));
  const b = regLines(readFileSync(join(ROOT, "examples/uart-driver-b.argus"), "utf8"));
  const c = regLines(readFileSync(join(ROOT, "examples/uart-driver-c.argus"), "utf8"));
  if (a.length === 0) bad("register lines are identical in A, B and C", "no [[register]] line found");
  else if (a.length !== b.length || a.length !== c.length) {
    bad("register lines are identical in A, B and C", `${a.length} lines in A, ${b.length} in B, ${c.length} in C`);
  } else {
    const diff = a
      .map((l, i) => (l === b[i] && l === c[i] ? null : `line ${i + 1}: A '${l}' / B '${b[i]}' / C '${c[i]}'`))
      .filter(Boolean);
    if (diff.length > 0) bad("register lines are identical in A, B and C", diff.join("; "));
    else ok("register lines are byte-identical in A, B and the stage C driver", `${a.length} lines, character for character`);
  }
}

{
  const cSource = readFileSync(join(ROOT, "examples/uart-driver-c.argus"), "utf8");
  let okAll = true;
  for (const profile of ["raw", "linux"] as const) {
    try {
      compile(cSource, "uart-driver-c.argus", profile);
    } catch (err) {
      okAll = false;
      bad(`uart-driver-c.argus compiles (${profile})`, (err as Error).message);
    }
  }
  if (okAll) ok("uart-driver-c.argus compiles: the device registers and a memory window in one program");
}

// The stage A and B drivers still compile unchanged (stage C is additive).
for (const [file, extra] of [
  ["examples/uart-driver.argus", []],
  ["examples/uart-driver-b.argus", []],
] as const) {
  const src = readFileSync(join(ROOT, file), "utf8");
  try {
    compile(src, file, "raw");
    ok(`${file} still compiles unchanged`);
  } catch (err) {
    bad(`${file} still compiles unchanged`, (err as Error).message);
  }
}

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
