// ARGUS seed compiler — pipeline: source -> tokens -> AST -> checked -> output.
//
// Two output profiles (see codegen.ts):
//   "linux" — an x86-64 ELF executable (default).
//   "raw"   — a flat freestanding image: entry at offset 0, no ELF header, no
//             syscalls, no libc; the program returns its result in rax.
//
// Stage 4 (modules): the root file's `[[takes "path"]]` lines are resolved
// through the host's resolver; every module is checked once and its regions
// are placed in the same image. `compileModule` checks a module on its own and
// returns the `.argusm` object (interface + checked body + source hash).

import { checkProject } from "./checker";
import { generateX86_64, type Profile } from "./codegen";
import { buildElf64 } from "./elf";
import { CompileError, LocatedError } from "./diagnostics";
import { loadProject, sourceHashOf, type ModuleResolver } from "./modules";
import { serializeModule } from "./module-file";

export interface CompileOptions {
  /** Where `[[takes "path"]]` finds its files. Absent: an import cannot be resolved. */
  resolve?: ModuleResolver;
}

export interface CompileResult {
  /** ELF executable bytes for the linux profile; null for raw. */
  elf: Uint8Array | null;
  /** Flat image bytes for the raw profile; null for linux. */
  image: Uint8Array | null;
  code: Uint8Array;
  profile: Profile;
}

export interface ModuleCompileResult {
  /** The `.argusm` object: interface, checked body and source hash. */
  object: string;
  sourceHash: string;
}

export function compile(
  source: string,
  file: string,
  profile: Profile = "linux",
  opts: CompileOptions = {},
): CompileResult {
  const project = loadProject(source, file, opts.resolve, "program");
  const checked = checkProject(project);
  const program = checked.program;

  let code: Uint8Array;
  try {
    code = generateX86_64(program, checked, profile).code;
  } catch (err) {
    // A checked program must always generate; anything else is a compiler bug.
    // Even a bug leaves the user with a located diagnostic, never a panic: a
    // failure that knows its source position is reported there, as a normal
    // error; only a failure with no position at all falls back to 1:1.
    if (err instanceof CompileError) throw err;
    if (err instanceof LocatedError) {
      throw new CompileError(file, [{ line: err.line, col: err.col, message: err.message }]);
    }
    throw new CompileError(file, [
      { line: 1, col: 1, message: `internal compiler error: ${(err as Error).message}` },
    ]);
  }

  if (profile === "raw") {
    // Entry is byte 0 of the image: the code is the whole image.
    return { elf: null, image: code, code, profile };
  }
  return { elf: buildElf64(code), image: null, code, profile };
}

/**
 * Compile one module on its own: check its declarations and bodies, then
 * write the interface, the checked body and the hash of its source into the
 * module object. A program that imports this module checks against the
 * interface and never re-reads or re-checks this source.
 */
export function compileModule(source: string, file: string, opts: CompileOptions = {}): ModuleCompileResult {
  const project = loadProject(source, file, opts.resolve, "module");
  const checked = checkProject(project);
  const ast = project.root.ast;
  if (ast.kind !== "module") {
    throw new CompileError(file, [
      { line: 1, col: 1, message: `internal: '${file}' was loaded as a module but is a program` },
    ]);
  }
  const sourceHash = sourceHashOf(source);
  return {
    object: serializeModule({ display: project.root.display, ast }, checked, sourceHash),
    sourceHash,
  };
}

export function hexdump(bytes: Uint8Array, base = 0, perLine = 16): string {
  const out: string[] = [];
  for (let i = 0; i < bytes.length; i += perLine) {
    const chunk = Array.from(bytes.slice(i, i + perLine));
    const hex = chunk.map((b) => b.toString(16).padStart(2, "0")).join(" ");
    const ascii = chunk.map((b) => (b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : ".")).join("");
    out.push(`${(base + i).toString(16).padStart(8, "0")}  ${hex.padEnd(perLine * 3 - 1)}  |${ascii}|`);
  }
  return out.join("\n");
}
