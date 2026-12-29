#!/usr/bin/env bun
// argusc — the ARGUS seed compiler CLI.
//
//   bun run src/cli.ts <input.argus> [-o output] [--hexdump] [--check] [--profile linux|raw]
//   bun run src/cli.ts --module <module.argus> [-o module.argusm] [--check]
//
// Compiles the [[start]] … [[end]] graph subset straight to machine code.
// No assembler, no linker, no translation to another language.
//
// --profile linux (default) writes an x86-64 ELF executable.
// --profile raw writes a flat freestanding image: entry at offset 0, no
// syscalls, no libc, result returned in rax.
//
// Stage 4: `[[takes "path"]]` is resolved relative to the importing file, and
// an existing `.argusm` next to the source is used in place of the source.
// --module checks one module on its own and writes its `.argusm` object.

import { chmodSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, resolve } from "node:path";
import { compile, compileModule, hexdump } from "./compile";
import type { Profile } from "./codegen";
import { CompileError } from "./diagnostics";
import type { ImportFiles, ModuleResolver } from "./modules";

function usage(): never {
  console.error(
    "usage: argusc <input.argus> [-o output] [--hexdump] [--check] [--profile linux|raw] [--module]",
  );
  process.exit(2);
}

const args = process.argv.slice(2);
let input: string | null = null;
let output: string | null = null;
let wantHexdump = false;
let checkOnly = false;
let moduleMode = false;
let profile: Profile = "linux";

for (let i = 0; i < args.length; i += 1) {
  const a = args[i]!;
  if (a === "-o" || a === "--output") {
    output = args[i + 1] ?? null;
    i += 1;
    if (!output) usage();
  } else if (a === "--hexdump") {
    wantHexdump = true;
  } else if (a === "--profile") {
    const value = args[i + 1] ?? "";
    i += 1;
    if (value !== "linux" && value !== "raw") {
      console.error(`argusc: --profile expects 'linux' or 'raw', got '${value}'`);
      usage();
    }
    profile = value;
  } else if (a === "--check") {
    checkOnly = true;
  } else if (a === "--module") {
    moduleMode = true;
  } else if (a === "-h" || a === "--help") {
    usage();
  } else if (a.startsWith("-")) {
    console.error(`argusc: unknown option '${a}'`);
    usage();
  } else if (!input) {
    input = a;
  } else {
    console.error(`argusc: unexpected argument '${a}'`);
    usage();
  }
}

if (!input) usage();

const source = (() => {
  try {
    return readFileSync(input, "utf8");
  } catch (err) {
    console.error(`argusc: cannot read '${input}': ${(err as Error).message}`);
    process.exit(1);
  }
})();

/** Reads imports from disk, relative to the importing file's directory. */
function fsResolver(rootDir: string): ModuleResolver {
  return (fromDisplay: string, spec: string): ImportFiles | null => {
    const importer = resolve(rootDir, fromDisplay);
    const target = resolve(dirname(importer), spec);
    const objectPath = target.endsWith(".argus")
      ? target.slice(0, -".argus".length) + ".argusm"
      : null;
    const out: ImportFiles = {};
    try {
      const st = statSync(target);
      if (st.isFile()) out.source = { text: readFileSync(target, "utf8"), mtimeMs: st.mtimeMs };
    } catch {
      // no source next to the object: the object alone is enough
    }
    if (objectPath) {
      try {
        const st = statSync(objectPath);
        if (st.isFile()) out.object = { text: readFileSync(objectPath, "utf8"), mtimeMs: st.mtimeMs };
      } catch {
        // no module object: compile the module from its source
      }
    }
    if (!out.source && !out.object) return null;
    return out;
  };
}

const opts = { resolve: fsResolver(dirname(resolve(input))) };

if (moduleMode) {
  let result: ReturnType<typeof compileModule>;
  try {
    result = compileModule(source, basename(input), opts);
  } catch (err) {
    if (err instanceof CompileError) {
      console.error(err.format());
      process.exit(1);
    }
    throw err;
  }
  if (checkOnly) {
    console.log(`${basename(input)}: module ok`);
    process.exit(0);
  }
  const outPath = resolve(output ?? basename(input).replace(/\.argus$/, ".argusm"));
  writeFileSync(outPath, result.object);
  console.log(
    `compiled module ${basename(input)} -> ${outPath} (${result.object.length} bytes, source ${result.sourceHash})`,
  );
  process.exit(0);
}

let result: ReturnType<typeof compile>;
try {
  result = compile(source, basename(input), profile, opts);
} catch (err) {
  if (err instanceof CompileError) {
    console.error(err.format());
    process.exit(1);
  }
  throw err;
}

if (checkOnly) {
  console.log(`${basename(input)}: ok`);
  process.exit(0);
}

const out = result.profile === "raw" ? result.image! : result.elf!;
const outPath = resolve(
  output ?? basename(input).replace(/\.argus$/, profile === "raw" ? ".raw" : ".bin"),
);
writeFileSync(outPath, out);
chmodSync(outPath, 0o755);

if (result.profile === "raw") {
  console.log(
    `compiled ${basename(input)} -> ${outPath} (${out.length} bytes freestanding image, entry at offset 0, no syscalls, result in rax)`,
  );
} else {
  console.log(
    `compiled ${basename(input)} -> ${outPath} (${out.length} bytes ELF, ${result.code.length} bytes x86-64 code)`,
  );
}

if (wantHexdump) {
  console.log(hexdump(result.code, result.profile === "raw" ? 0 : 0x400000 + 120));
}
