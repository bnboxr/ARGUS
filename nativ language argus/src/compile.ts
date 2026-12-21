// ARGUS seed compiler — pipeline: source -> tokens -> AST -> checked -> output.
//
// Two output profiles (see codegen.ts):
//   "linux" — an x86-64 ELF executable (default).
//   "raw"   — a flat freestanding image: entry at offset 0, no ELF header, no
//             syscalls, no libc; the program returns its result in rax.

import { check } from "./checker";
import { generateX86_64, type Profile } from "./codegen";
import { buildElf64 } from "./elf";
import { CompileError, LocatedError } from "./diagnostics";
import { lex } from "./lexer";
import { parse } from "./parser";

export interface CompileResult {
  /** ELF executable bytes for the linux profile; null for raw. */
  elf: Uint8Array | null;
  /** Flat image bytes for the raw profile; null for linux. */
  image: Uint8Array | null;
  code: Uint8Array;
  profile: Profile;
}

export function compile(source: string, file: string, profile: Profile = "linux"): CompileResult {
  const tokens = lex(source, file);
  const program = parse(tokens, file);
  const checked = check(program, file);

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
