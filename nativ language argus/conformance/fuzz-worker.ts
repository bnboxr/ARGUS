// Compiles one source in both profiles inside its own process so the parent
// can enforce a hard timeout: a hang or crash in the compiler is observed as a
// failed subprocess, never as a hung conformance run.

import { readFileSync, writeFileSync } from "node:fs";
import { compile } from "../src/compile";
import { CompileError } from "../src/diagnostics";

const [sourcePath, rawOut, linuxOut, fileLabel] = process.argv.slice(2);
if (!sourcePath || !rawOut || !linuxOut || !fileLabel) {
  console.error("usage: fuzz-worker <source> <raw-out> <elf-out> <file-label>");
  process.exit(2);
}

const source = readFileSync(sourcePath, "utf8");

type ProfileReport =
  | { ok: true; bytes: number }
  | {
      ok: false;
      error:
        | { kind: "CompileError"; diags: { line: number; col: number; message: string }[]; format: string }
        | { kind: "other"; name: string; message: string };
    };

function attempt(profile: "raw" | "linux", outPath: string): ProfileReport {
  try {
    const result = compile(source, fileLabel, profile);
    if (profile === "raw") {
      if (result.image === null) return { ok: false, error: { kind: "other", name: "NoImage", message: "raw profile returned no image" } };
      writeFileSync(outPath, result.image);
      return { ok: true, bytes: result.image.length };
    }
    if (result.elf === null) return { ok: false, error: { kind: "other", name: "NoElf", message: "linux profile returned no ELF" } };
    writeFileSync(outPath, result.elf);
    return { ok: true, bytes: result.elf.length };
  } catch (err) {
    if (err instanceof CompileError) {
      return {
        ok: false,
        error: {
          kind: "CompileError",
          diags: err.diags.map((d) => ({ line: d.line, col: d.col, message: d.message })),
          format: err.format(),
        },
      };
    }
    const e = err as Error;
    return {
      ok: false,
      error: { kind: "other", name: e?.name ?? "Error", message: String(e?.message ?? err) },
    };
  }
}

const report = {
  raw: attempt("raw", rawOut),
  linux: attempt("linux", linuxOut),
};
process.stdout.write(JSON.stringify(report));
