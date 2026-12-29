// Stage 4 (modules, variant 1) — tests.
//
// The proof: the stage B UART driver, with its [[device]] block moved into
// uart.argus and one [[takes "uart.argus"]] line in main.argus, behaves
// exactly as uart-driver-b.argus does — byte 65 at offset 4, offset 4
// untouched on timeout, the same reads and writes, at two loader-chosen
// addresses — and its [[register …]] lines are character-for-character the
// same.
//
// Plus: the .argusm object (interface + checked body + source hash), an
// importer checked against the interface alone, staleness, conflicts, notes,
// diamonds, buffers and windows declared in modules.

import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, mkdtempSync, readFileSync, statSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { compile, compileModule } from "../src/compile";
import { CompileError } from "../src/diagnostics";
import type { ImportFiles, ModuleResolver } from "../src/modules";

const ROOT = join(dirname(import.meta.dir), ".");
const OUT = mkdtempSync(join(tmpdir(), "argus-modules-"));
const HARNESS_SRC = join(ROOT, "test/device-harness.c");
const HARNESS = join(OUT, "device-harness");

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

// --- in-memory project resolver ---------------------------------------------

interface MemObject {
  text: string;
  mtimeMs: number;
}

function memResolver(
  sources: Record<string, string>,
  objects: Record<string, MemObject> = {},
  mtimes: Record<string, number> = {},
): ModuleResolver {
  return (fromDisplay: string, spec: string): ImportFiles | null => {
    const display = spec.startsWith("/") ? spec : join(dirname(fromDisplay), spec).replace(/^\.\//, "");
    const out: ImportFiles = {};
    if (sources[display] !== undefined) {
      out.source = { text: sources[display]!, mtimeMs: mtimes[display] ?? 1000 };
    }
    if (objects[display] !== undefined) {
      out.object = objects[display]!;
    }
    if (!out.source && !out.object) return null;
    return out;
  };
}

function compileFiles(
  files: Record<string, string>,
  root = "main.argus",
  profile: "raw" | "linux" = "raw",
  objects: Record<string, MemObject> = {},
  mtimes: Record<string, number> = {},
) {
  return compile(files[root]!, root, profile, { resolve: memResolver(files, objects, mtimes) });
}

/** Compile and require a rejection; every regex must match the diagnostic text. */
function reject(
  name: string,
  files: Record<string, string>,
  expected: RegExp[],
  opts: { root?: string; objects?: Record<string, MemObject>; mtimes?: Record<string, number> } = {},
): void {
  const root = opts.root ?? "main.argus";
  try {
    compileFiles(files, root, "raw", opts.objects ?? {}, opts.mtimes ?? {});
    bad(name, "compiled successfully but should have been rejected");
  } catch (err) {
    if (!(err instanceof CompileError)) {
      bad(name, `wrong error type: ${(err as Error).message}`);
      return;
    }
    const text = err.format();
    if (!/:\d+:\d+: error: /.test(text)) {
      bad(name, `diagnostic has no file:line:col: ${text}`);
      return;
    }
    const missing = expected.filter((re) => !re.test(text));
    if (missing.length === 0) {
      ok(name, text.split("\n")[0]);
    } else {
      bad(name, `diagnostic did not match ${missing.map(String).join(" , ")}:\n     ${text.replace(/\n/g, "\n     ")}`);
    }
  }
}

// --- the two-file UART driver -----------------------------------------------

const bSource = readFileSync(join(ROOT, "examples/uart-driver-b.argus"), "utf8");
const modUart = readFileSync(join(ROOT, "examples/module/uart.argus"), "utf8");
const modMain = readFileSync(join(ROOT, "examples/module/main.argus"), "utf8");

{
  const regLines = (src: string): string[] => src.split("\n").filter((l) => l.includes("[[register"));
  const b = regLines(bSource);
  const m = regLines(modUart);
  if (b.length === 0) bad("register lines identical (B vs module)", "no [[register]] line in uart-driver-b.argus");
  else if (b.length !== m.length) bad("register lines identical (B vs module)", `${b.length} in B, ${m.length} in uart.argus`);
  else {
    const diff = b.map((l, i) => (l === m[i] ? null : `line ${i + 1}: B '${l}' vs module '${m[i]}'`)).filter(Boolean);
    if (diff.length > 0) bad("register lines identical (B vs module)", diff.join("; "));
    else ok("register lines are byte-identical between uart-driver-b.argus and uart.argus", `${b.length} lines`);
  }
}

// --- the execution proof (raw profile, handle in rdi) -----------------------

const moduleFiles = { "main.argus": modMain, "uart.argus": modUart };
let modImage: Uint8Array | null = null;
try {
  const r = compileFiles(moduleFiles, "main.argus", "raw");
  if (r.elf !== null || !r.image) throw new Error("raw profile did not produce a flat image");
  modImage = r.image;
  if (modImage.length === 0) throw new Error("empty image");
  if (modImage[0] === 0x7f && modImage[1] === 0x45 && modImage[2] === 0x4c && modImage[3] === 0x46) {
    throw new Error("image starts with an ELF header");
  }
  for (let i = 0; i + 1 < modImage.length; i += 1) {
    if (modImage[i] === 0x0f && modImage[i + 1] === 0x05) throw new Error(`syscall opcode 0f 05 at offset ${i}`);
  }
  if (modImage[modImage.length - 1] !== 0xc3) throw new Error("image does not end in ret");
  ok("two-file UART driver: raw image is flat, has no 0f 05, ends in ret", `${modImage.length} bytes`);
} catch (err) {
  bad("two-file UART driver raw image", (err as Error).message);
}

function fields(out: string): Map<string, string> {
  const map = new Map<string, string>();
  for (const tok of out.trim().split(/\s+/)) {
    const eq = tok.indexOf("=");
    if (eq > 0) map.set(tok.slice(0, eq), tok.slice(eq + 1));
  }
  return map;
}

interface DeviceExpect {
  result: number;
  reads: number;
  writes: number;
  data4: number;
}

let seq = 0;

function runDevice(
  name: string,
  mode: string,
  addr: number,
  image: Uint8Array,
  exp: DeviceExpect,
): void {
  seq += 1;
  const path = join(OUT, `${mode}-${seq}.raw`);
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

if (modImage) {
  runDevice("module ready: handle from rdi -> exit 0, byte 65 written at offset 4", "ready", DEV_B_ADDR, modImage, {
    result: 0,
    reads: 1,
    writes: 1,
    data4: 65,
  });
  runDevice("module timeout: STATUS 0 -> exit 1 after exactly 16 reads, offset 4 untouched", "timeout", DEV_B_ADDR, modImage, {
    result: 1,
    reads: 16,
    writes: 0,
    data4: 0,
  });
  runDevice("module re-read: STATUS 0 then 1 -> exit 0 on the second read, exactly 2 reads", "reread", DEV_B_ADDR, modImage, {
    result: 0,
    reads: 2,
    writes: 1,
    data4: 65,
  });
  runDevice("module ready at a second loader-chosen address (0x3000_0000)", "ready", DEV_C_ADDR, modImage, {
    result: 0,
    reads: 1,
    writes: 1,
    data4: 65,
  });
}

// The linux profile compiles the two-file program too.
try {
  const r = compileFiles(moduleFiles, "main.argus", "linux");
  if (!r.elf || r.elf[0] !== 0x7f || r.elf[1] !== 0x45) throw new Error("linux profile did not produce an ELF");
  ok("two-file UART driver linux profile compiles to an ELF");
} catch (err) {
  bad("two-file UART driver linux profile compiles", (err as Error).message);
}

// --- the .argusm module object ----------------------------------------------

const hashOf = (s: string) => "sha256:" + createHash("sha256").update(s, "utf8").digest("hex");
let objText = "";
try {
  const m = compileModule(modUart, "uart.argus", { resolve: memResolver(moduleFiles) });
  objText = m.object;
  if (m.sourceHash !== hashOf(modUart)) throw new Error("sourceHash is not the sha256 of the source");
  const obj = JSON.parse(objText) as {
    format: string;
    sourceHash: string;
    gives: { name: string }[];
    exports: { name: string; kind: string; span?: string; registers?: unknown[]; params?: unknown[]; results?: unknown[]; effects?: string[] }[];
    body: { devices: unknown[]; regions: unknown[] };
  };
  if (obj.format !== "argus-module/1") throw new Error(`format ${obj.format}`);
  if (obj.sourceHash !== m.sourceHash) throw new Error("object sourceHash differs");
  const kinds = obj.exports.map((e) => `${e.name}:${e.kind}`).join(",");
  if (kinds !== "uart:device,send:region,wait_ready:region") throw new Error(`exports are ${kinds}`);
  const dev = obj.exports.find((e) => e.kind === "device")!;
  if (dev.span !== "8" || !dev.registers || dev.registers.length !== 2) throw new Error("device interface is not span 8 with two registers");
  const send = obj.exports.find((e) => e.name === "send")!;
  if (!send.params || send.params.length !== 1 || !send.results || send.results.length !== 1) throw new Error("send interface ports are wrong");
  if (!send.effects || send.effects.join(",") !== "device") throw new Error("send effects are wrong");
  if (obj.body.regions.length !== 2) throw new Error("checked body does not hold both regions");
  ok("--module uart.argus: interface (uart:device, send, wait_ready) + checked body + source hash", m.sourceHash.slice(0, 19) + "…");
} catch (err) {
  bad("--module uart.argus produces the .argusm object", (err as Error).message);
}

// The importer uses the object and never reads the source: only the object is
// given to the resolver here.
try {
  const obj = JSON.parse(objText) as Record<string, unknown>;
  const r = compile(modMain, "main.argus", "raw", {
    resolve: memResolver({ "main.argus": modMain }, { "uart.argus": { text: objText, mtimeMs: 2000 } }),
  });
  if (!r.image) throw new Error("no raw image");
  if (modImage && r.image.length !== modImage.length) {
    throw new Error(`image from the object (${r.image.length} bytes) differs from the source-built image (${modImage.length} bytes)`);
  }
  runDevice("import checked against the .argusm interface alone (no source): same driver, byte 65 at offset 4", "ready", DEV_B_ADDR, r.image, {
    result: 0,
    reads: 1,
    writes: 1,
    data4: 65,
  });
  void obj;
} catch (err) {
  bad("importer checked against the .argusm interface alone", (err as Error).message);
}

// The importer does not re-check the module's body: an object whose hash
// matches a broken source still compiles, because the body in the object was
// checked when the module was built.
try {
  const broken = modUart.replace("0:u8 >> done", "true >> done");
  const obj = JSON.parse(objText) as Record<string, unknown>;
  obj.sourceHash = hashOf(broken);
  const r = compile(
    modMain,
    "main.argus",
    "raw",
    {
      resolve: memResolver(
        { "main.argus": modMain, "uart.argus": broken },
        { "uart.argus": { text: JSON.stringify(obj), mtimeMs: 2000 } },
        { "uart.argus": 1500 },
      ),
    },
  );
  if (!r.image) throw new Error("no raw image");
  ok("importer does not re-check the module body: a broken source under a matching object still compiles");
} catch (err) {
  bad("importer does not re-check the module body", (err as Error).message);
}

// Staleness: a source newer than its object is refused at the import line.
reject(
  "NEGATIVE: a source newer than its .argusm is refused at the import line",
  { "main.argus": modMain, "uart.argus": modUart },
  [
    /^main\.argus:2:10: error: 'uart\.argus' is newer than 'uart\.argusm' — recompile the module$/m,
  ],
  { objects: { "uart.argus": { text: objText, mtimeMs: 500 } }, mtimes: { "uart.argus": 900 } },
);

// A source edited without touching its timestamp is caught by the hash.
reject(
  "NEGATIVE: a source whose hash differs from the object's is refused",
  { "main.argus": modMain, "uart.argus": modUart.replace("0:u8 >> done", "1:u8 >> done") },
  [/^main\.argus:2:10: error: 'uart\.argus' is newer than 'uart\.argusm' — recompile the module$/m],
  { objects: { "uart.argus": { text: objText, mtimeMs: 2000 } }, mtimes: { "uart.argus": 1000 } },
);

reject(
  "NEGATIVE: an object that is not JSON is refused at the import line",
  { "main.argus": modMain },
  [/^main\.argus:2:10: error: 'uart\.argusm' is not a valid ARGUS module object: not JSON$/m],
  { objects: { "uart.argus": { text: "{not json", mtimeMs: 2000 } } },
);

reject(
  "NEGATIVE: an object with an unknown format is refused",
  { "main.argus": modMain },
  [/^main\.argus:2:10: error: 'uart\.argusm' is not a valid ARGUS module object: unknown format/m],
  { objects: { "uart.argus": { text: JSON.stringify({ format: "argus-module/99" }), mtimeMs: 2000 } } },
);

// --- cross-module checks: names, calls, effects, binding ---------------------

const UART_MOD = `[[gives uart, send, wait_ready]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]
[[region wait_ready : (tries:u64) -> (ok:bool) !device]]
  tries, 16:u64 >> lt >> pending
  pending >> fork >> attempt, expired
  [[attempt]]
    uart.status >> read >> seen
    seen, 1:u8 >> and >> bit
    bit, 0:u8 >> eq >> idle
    idle >> fork >> retry, ready
    [[retry]]
      tries, 1:u64 >> add! >> next
      next >> reenter wait_ready
    [[end]]
    [[ready]]
      bit, 1:u8 >> eq >> ok
    [[end]]
  [[end]]
  [[expired]]
    pending >> ok
  [[end]]
[[end]]
`;

// A name the module declares but does not give out.
reject(
  "NEGATIVE: a region a module does not give out -> error at the call, note at the declaration",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start]]
[[effects io, device]]
0:u64 >> helper >> x
x >> !exit
[[end]]
`,
    "uart.argus": `[[gives send]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
[[region helper : () -> (x:u64) !none]]
  0:u64 >> x
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]
`,
  },
  [
    /^main\.argus:4:1: error: 'helper' is not given out by 'uart\.argus' — add it to that module's \[\[gives\]\]$/m,
    /^uart\.argus:5:10: note: region 'helper' declared here, but not in \[\[gives\]\]$/m,
  ],
);

// A module's name that is not given and not used is fine.
try {
  compileFiles(
    {
      "main.argus": `[[takes "uart.argus"]]
[[start]]
[[effects io]]
0:u8 >> send >> v
v >> !exit
[[end]]
`,
      "uart.argus": `[[gives send]]
[[region helper : () -> (x:u64) !none]]
  0:u64 >> x
[[end]]
[[region send : (byte:u8) -> (done:u8) !none]]
  byte >> done
[[end]]
`,
    },
  );
  ok("a module's private region may go unused by the importer");
} catch (err) {
  bad("a module's private region may go unused by the importer", (err as Error).message);
}

// A device the module does not give out.
reject(
  "NEGATIVE: a device a module does not give out -> error at the register use, note at the device",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]
uart.status >> read >> seen
0:u8 >> !exit
[[end]]
`,
    "uart.argus": `[[gives send]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]
`,
  },
  [
    /^main\.argus:4:1: error: 'uart' is not given out by 'uart\.argus' — add it to that module's \[\[gives\]\]$/m,
    /^uart\.argus:2:10: note: device 'uart' declared here, but not in \[\[gives\]\]$/m,
  ],
);

// Wrong argument count across the module boundary, with a note at the region.
reject(
  "NEGATIVE: a call with the wrong port count -> error at the call, note at the region in uart.argus",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]
65:u8, 1:u8 >> send >> sent
0:u8 >> !exit
[[end]]
`,
    "uart.argus": UART_MOD,
  },
  [
    /^main\.argus:4:1: error: region 'send' takes 1 argument\(s\), got 2$/m,
    /^uart\.argus:6:10: note: region 'send' declared here$/m,
  ],
);

reject(
  "NEGATIVE: a call with the wrong port type across modules -> error at the argument, note at the region",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]
1:u8, 1:u8 >> eq >> b
b >> send >> sent
0:u8 >> !exit
[[end]]
`,
    "uart.argus": UART_MOD,
  },
  [
    /^main\.argus:5:1: error: region 'send' parameter 'byte' is u8, got bool$/m,
    /^uart\.argus:6:10: note: region 'send' declared here$/m,
  ],
);

// The callee's effects must be in the caller's row, across the boundary.
reject(
  "NEGATIVE: a module region with !device called from a graph without the device effect",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io]]
65:u8 >> send >> sent
0:u8 >> !exit
[[end]]
`,
    "uart.argus": UART_MOD,
  },
  [
    /^main\.argus:4:1: error: region 'send' requires effect 'device', which the graph does not declare$/m,
    /^uart\.argus:6:10: note: region 'send' declared here$/m,
  ],
);

// Rule 8: a device a module region touches must be bound at the entry.
reject(
  "NEGATIVE: a module region touches uart but the entry does not bind it -> error at [[start]], note at the region",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start]]
[[effects io, device]]
65:u8 >> send >> sent
0:u8 >> !exit
[[end]]
`,
    "uart.argus": UART_MOD,
  },
  [
    /^main\.argus:2:1: error: region 'send' in uart\.argus accesses device 'uart', but the entry does not bind it — declare \[\[start \(h : uart\)\]\]$/m,
    /^uart\.argus:6:10: note: region 'send' declared here$/m,
  ],
);

reject(
  "NEGATIVE: an entry port whose type the module does not give out",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]
65:u8 >> send >> sent
0:u8 >> !exit
[[end]]
`,
    "uart.argus": `[[gives send]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]
`,
  },
  [
    /^main\.argus:2:10: error: entry port 'uart' has type 'uart' — 'uart' is not given out by 'uart\.argus'$/m,
    /^uart\.argus:2:10: note: device 'uart' declared here, but not in \[\[gives\]\]$/m,
  ],
);

// --- name conflicts across modules ------------------------------------------

const TWO_UARTS = `[[gives uart, send]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]
`;

reject(
  "NEGATIVE: two modules both declaring device 'uart' -> error at the second import, note at the first declaration",
  {
    "main.argus": `[[takes "uart.argus"]]
[[takes "uart2.argus"]]
[[start (uart : uart)]]
[[effects io, device]]
65:u8 >> send >> sent
0:u8 >> !exit
[[end]]
`,
    "uart.argus": TWO_UARTS,
    "uart2.argus": TWO_UARTS,
  },
  [
    /^main\.argus:2:10: error: device 'uart' is already declared in uart\.argus$/m,
    /^uart\.argus:2:10: note: device 'uart' declared here$/m,
  ],
);

reject(
  "NEGATIVE: a program declaration colliding with an imported name -> error at the local declaration, note at the module",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start]]
[[effects io]]
[[region send : (x:u8) -> (y:u8) !none]]
  x >> y
[[end]]
0:u8 >> !exit
[[end]]
`,
    "uart.argus": UART_MOD,
  },
  [
    /^main\.argus:4:10: error: region 'send' is already declared in uart\.argus$/m,
    /^uart\.argus:6:10: note: region 'send' declared here$/m,
  ],
);

// --- import lines: path rules, cycles, programs ------------------------------

reject(
  "NEGATIVE: a missing module file -> error at the import path",
  {
    "main.argus": `[[takes "nothere.argus"]]
[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
  },
  [/^main\.argus:1:10: error: cannot read 'nothere\.argus' — no such file$/m],
);

reject(
  "NEGATIVE: an absolute import path is refused",
  {
    "main.argus": `[[takes "/etc/uart.argus"]]
[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
  },
  [/^main\.argus:1:10: error: an import path must be relative, got '\/etc\/uart\.argus' — a path is relative to the importing file$/m],
);

reject(
  "NEGATIVE: the same path imported twice -> error at the second line, note at the first",
  {
    "main.argus": `[[takes "uart.argus"]]
[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]
0:u8 >> !exit
[[end]]
`,
    "uart.argus": UART_MOD,
  },
  [
    /^main\.argus:2:10: error: 'uart\.argus' is imported twice — one \[\[takes\]\] brings a module's names in once$/m,
    /^main\.argus:1:10: note: 'uart\.argus' first imported here$/m,
  ],
);

reject(
  "NEGATIVE: an import cycle -> error at the import that closes it, listing the cycle",
  {
    "main.argus": `[[takes "a.argus"]]
[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
    "a.argus": `[[takes "b.argus"]]
[[region ra : () -> (x:u8) !none]]
  0:u8 >> x
[[end]]
`,
    "b.argus": `[[takes "a.argus"]]
[[region rb : () -> (x:u8) !none]]
  0:u8 >> x
[[end]]
`,
  },
  [/^b\.argus:1:10: error: import cycle: a\.argus -> b\.argus -> a\.argus$/m],
);

reject(
  "NEGATIVE: importing a program -> error at the import line",
  {
    "main.argus": `[[takes "other.argus"]]
[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
    "other.argus": `[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
  },
  [/^main\.argus:1:10: error: 'other\.argus' is a program \(it has \[\[start\]\]\) and cannot be imported$/m],
);

// --- [[gives]] and the file's kind ------------------------------------------

reject(
  "NEGATIVE: [[gives]] naming something that is not a declaration",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
    "uart.argus": `[[gives uart, nothing]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
`,
  },
  [/^uart\.argus:1:15: error: 'nothing' is not a declaration of this file — \[\[gives\]\] names a \[\[device\]\], \[\[region\]\], \[\[window\]\] or \[\[buffer\]\] declared here$/m],
);

reject(
  "NEGATIVE: a name listed twice in [[gives]]",
  {
    "main.argus": `[[takes "uart.argus"]]
[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
    "uart.argus": `[[gives uart, uart]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
`,
  },
  [/^uart\.argus:1:15: error: 'uart' appears twice in \[\[gives\]\]$/m],
);

reject(
  "NEGATIVE: a module file compiled as a program",
  {
    "main.argus": `[[gives send]]
[[region send : (byte:u8) -> (done:u8) !none]]
  byte >> done
[[end]]
`,
  },
  [/^main\.argus:1:1: error: 'main\.argus' is a module, not a program — a module has no \[\[start\]\]; compile it with --module, or import it from a program$/m],
);

try {
  compileModule(
    `[[start]]
[[effects io]]
0:u8 >> !exit
[[end]]
`,
    "main.argus",
  );
  bad("NEGATIVE: --module on a program", "compiled successfully but should have been rejected");
} catch (err) {
  const text = err instanceof CompileError ? err.format() : (err as Error).message;
  if (/^main\.argus:1:1: error: 'main\.argus' is a program \(it has \[\[start\]\]\) — --module compiles a module, which is declarations only$/m.test(text)) {
    ok("NEGATIVE: --module on a program -> error at [[start]]", text.split("\n")[0]);
  } else {
    bad("NEGATIVE: --module on a program", text);
  }
}

// A module's body is checked when the module is compiled on its own, at the
// declaration in the module's own file.
try {
  compileModule(
    `[[gives send]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  1:u16 >> done
[[end]]
`,
    "uart.argus",
  );
  bad("NEGATIVE: --module checks the module body", "compiled successfully but should have been rejected");
} catch (err) {
  const text = err instanceof CompileError ? err.format() : (err as Error).message;
  if (/^uart\.argus:5:10: error: result port 'done' is u8, but the region binds it as u16$/m.test(text)) {
    ok("NEGATIVE: --module checks the body, error located in uart.argus", text.split("\n")[0]);
  } else {
    bad("NEGATIVE: --module checks the module body", text);
  }
}

// --- a module compiled alone may leave its device to the program ------------

try {
  const m = compileModule(
    `[[gives send]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]
`,
    "uart.argus",
  );
  // Its object records the device base as "the program's entry decides".
  const obj = JSON.parse(m.object) as { body: { regions: { body: { operands: { base?: { kind: string } }[] }[] }[] } };
  const base = obj.body.regions[0]!.body[0]!.operands[0]!.base!;
  if (base.kind !== "device") throw new Error(`base kind is ${base.kind}`);
  ok("--module: a device the module does not bind is recorded as a 'device' base for the program to resolve");
} catch (err) {
  bad("--module: device base recorded for the program", (err as Error).message);
}

// --- diamond, cross-module calls, buffer and window in a module -------------

// m is imported by a and by b, both imported by main: m appears once, and a
// region in a may call a region in b? No — a calls m, b calls m, main calls
// both. The arithmetic proves the chain: twice(1) = 3, thrice(3) = 6.
try {
  const files = {
    "main.argus": `[[takes "a.argus"]]
[[takes "b.argus"]]
[[start]]
[[effects io]]
1:u8 >> twice >> t
t, 3:u8 >> eq >> ok1
3:u8 >> thrice >> th
ok1 >> fork >> good, stop
[[good]]
  th >> code
[[end]]
[[stop]]
  99:u8 >> code
[[end]]
code >> !exit
[[end]]
`,
    "a.argus": `[[takes "m.argus"]]
[[gives twice]]
[[region twice : (x:u8) -> (y:u8) !none]]
  x >> inc >> once
  once >> inc >> y
[[end]]
`,
    "b.argus": `[[takes "m.argus"]]
[[gives thrice]]
[[region thrice : (x:u8) -> (y:u8) !none]]
  x >> inc >> one
  one >> inc >> two
  two >> inc >> y
[[end]]
`,
    "m.argus": `[[gives inc]]
[[region inc : (x:u8) -> (y:u8) !none]]
  x, 1:u8 >> add! >> y
[[end]]
`,
  };
  const r = compileFiles(files, "main.argus", "linux");
  if (!r.elf) throw new Error("no ELF");
  const p = join(OUT, "diamond.bin");
  writeFileSync(p, r.elf);
  chmodSync(p, 0o755);
  const proc = Bun.spawnSync([p], { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode !== 6) throw new Error(`expected exit 6, got ${proc.exitCode}`);
  ok("diamond import (m used by a and b): m appears once, cross-module calls chain, exit 6");
} catch (err) {
  bad("diamond import and cross-module calls", (err as Error).message);
}

// A buffer declared in a module lives on the program's entry frame (slot 4
// after the device handle in slot 2 and the reserved length in slot 3).
try {
  const files = {
    "main.argus": `[[takes "m.argus"]]
[[start (uart : uart)]]
[[effects io, device, memory]]
65:u8 >> put >> p
>> get >> v
v >> !exit
[[end]]
`,
    "m.argus": `[[gives uart, b, put, get]]
[[device uart : span 8:u64]]
  [[register data : 4:u64, u8, write, volatile]]
[[end]]
[[buffer b : u8, 8:u64]]
[[region put : (v:u8) -> (ok:u8) !memory]]
  b, 0:u64, v >> write
  1:u8 >> ok
[[end]]
[[region get : () -> (v:u8) !memory]]
  b, 0:u64 >> read >> v
[[end]]
`,
  };
  const r = compileFiles(files, "main.argus", "linux");
  if (!r.elf) throw new Error("no ELF");
  const p = join(OUT, "module-buffer.bin");
  writeFileSync(p, r.elf);
  chmodSync(p, 0o755);
  const proc = Bun.spawnSync([p], { stdout: "pipe", stderr: "pipe" });
  if (proc.exitCode !== 65) throw new Error(`expected exit 65 (the byte written through the module's buffer), got ${proc.exitCode}`);
  ok("a module's buffer lives on the program's entry frame: write 65, read it back, exit 65");
} catch (err) {
  bad("buffer declared in a module", (err as Error).message);
}

// A window declared in a module is bound by the program's entry port, and its
// region reads through the loader's base (rdi) and length (rsi).
{
  const files = {
    "main.argus": `[[takes "win.argus"]]
[[start (w : win)]]
[[effects io, memory]]
>> first >> v
v >> !exit
[[end]]
`,
    "win.argus": `[[gives win, first]]
[[window win : u8]]
[[region first : () -> (v:u8) !memory]]
  win, 0:u64 >> read >> v
[[end]]
`,
  };
  try {
    const r = compileFiles(files, "main.argus", "raw");
    if (!r.image) throw new Error("no raw image");
    seq += 1;
    const path = join(OUT, `modwin-${seq}.raw`);
    writeFileSync(path, r.image);
    const proc = Bun.spawnSync([HARNESS, "window", path, "4"], { stdout: "pipe", stderr: "pipe" });
    if (proc.exitCode !== 0) throw new Error(`harness failed (exit ${proc.exitCode}): ${proc.stderr.toString().trim()}`);
    const f = fields(proc.stdout.toString());
    const got = `result=${f.get("result")} reads=${f.get("reads")} journal=${f.get("journal")} callee_saved=${f.get("callee_saved")}`;
    if (f.get("result") !== "165" || f.get("reads") !== "1" || f.get("journal") !== "0:1:R" || f.get("callee_saved") !== "ok") {
      throw new Error(`unexpected: ${got}`);
    }
    ok("a module's window is bound by the program's entry port: read index 0 (0xA5=165), one read, callee-saved ok", got);
  } catch (err) {
    bad("window declared in a module", (err as Error).message);
  }
}

reject(
  "NEGATIVE: a module's window the entry never binds -> error at [[start]], note at the declaration",
  {
    "main.argus": `[[takes "win.argus"]]
[[start]]
[[effects io, memory]]
>> first >> v
v >> !exit
[[end]]
`,
    "win.argus": `[[gives win, first]]
[[window win : u8]]
[[region first : () -> (v:u8) !memory]]
  win, 0:u64 >> read >> v
[[end]]
`,
  },
  [
    /^main\.argus:2:1: error: window 'win' is never bound to the loader — declare \[\[start \(h : win\)\]\] so the base arrives in rdi and the length in rsi$/m,
    /^win\.argus:2:10: note: window 'win' declared here$/m,
  ],
);

// --- the CLI: --module writes the object, the program uses it ----------------

{
  const dir = mkdtempSync(join(OUT, "cli-"));
  copyFileSync(join(ROOT, "examples/module/uart.argus"), join(dir, "uart.argus"));
  copyFileSync(join(ROOT, "examples/module/main.argus"), join(dir, "main.argus"));
  const cli = join(ROOT, "src/cli.ts");
  const mod = Bun.spawnSync(["bun", "run", cli, "--module", "uart.argus", "-o", "uart.argusm"], {
    cwd: dir,
    stdout: "pipe",
    stderr: "pipe",
  });
  if (mod.exitCode !== 0) {
    bad("CLI --module uart.argus -o uart.argusm", mod.stderr.toString().trim());
  } else {
    let objHash = "";
    try {
      objHash = (JSON.parse(readFileSync(join(dir, "uart.argusm"), "utf8")) as { sourceHash: string }).sourceHash;
    } catch {
      // reported below
    }
    const out = mod.stdout.toString().trim();
    if (objHash !== hashOf(modUart) || !out.includes(objHash)) {
      bad("CLI --module uart.argus -o uart.argusm", `object hash ${objHash}, output: ${out}`);
    } else {
      ok("CLI --module uart.argus -o uart.argusm writes the object with the source hash", out.split("\n")[0]);
    }
    // The program compiles from the object next to the source (equal or newer).
    const prog = Bun.spawnSync(["bun", "run", cli, "main.argus", "--profile", "raw", "-o", "main.raw"], {
      cwd: dir,
      stdout: "pipe",
      stderr: "pipe",
    });
    if (prog.exitCode !== 0) {
      bad("CLI: main.argus compiles using uart.argusm", prog.stderr.toString().trim());
    } else {
      ok("CLI: main.argus compiles using the uart.argusm next to the source");
    }
    // Touch the source after the object: the stale object is refused.
    const future = new Date(Date.now() + 5000);
    utimesSync(join(dir, "uart.argus"), future, future);
    const stale = Bun.spawnSync(["bun", "run", cli, "main.argus", "--profile", "raw", "-o", "main.raw"], {
      cwd: dir,
      stdout: "pipe",
      stderr: "pipe",
    });
    const errText = stale.stderr.toString();
    if (stale.exitCode !== 0 && /^main\.argus:2:10: error: 'uart\.argus' is newer than 'uart\.argusm' — recompile the module$/m.test(errText)) {
      ok("CLI: a source newer than its .argusm is refused at the import line");
    } else {
      bad("CLI: stale object refused", `exit ${stale.exitCode}: ${errText.trim()}`);
    }
    // Delete the source: the object alone still builds the program.
    const rm = Bun.spawnSync(["rm", join(dir, "uart.argus")]);
    void rm;
    const objOnly = Bun.spawnSync(["bun", "run", cli, "main.argus", "--profile", "raw", "-o", "main.raw"], {
      cwd: dir,
      stdout: "pipe",
      stderr: "pipe",
    });
    if (objOnly.exitCode === 0) {
      const st = statSync(join(dir, "main.raw"));
      if (st.size > 0) ok("CLI: with the source deleted, main.argus builds from uart.argusm alone");
      else bad("CLI: main.argus from uart.argusm alone", "empty image");
    } else {
      bad("CLI: main.argus from uart.argusm alone", objOnly.stderr.toString().trim());
    }
  }
}

console.log(`\n${passed} passed, ${failed} failed`);
if (failed > 0) process.exit(1);
