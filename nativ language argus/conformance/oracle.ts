// ARGUS conformance oracle.
//
// Two bands, never mixed:
//   * runtime errors: 64..127 (70 overflow, 71 division by zero, 72 shift,
//     73 conversion, 74 memory bounds). A trap is a distinct, reserved result.
//   * ordinary results: biased above 1000 (strictly > 1000), so a raw rax
//     value can never be mistaken for a trap.
//
// A case whose expected value cannot tell a trap from a result is rejected
// before it runs. That includes an ordinary result in 64..127 and an ordinary
// result whose Linux exit status (raw & 0xff, the OS keeps only 8 bits) lands
// in the trap band.

import { chmodSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

export const ROOT = dirname(import.meta.dir);
export const OUT = mkdtempSync(join(tmpdir(), "argus-conformance-"));

export const TRAP_MIN = 64;
export const TRAP_MAX = 127;
export const BIAS_MIN = 1000;
export const TRAP = {
  OVERFLOW: 70,
  DIVZERO: 71,
  SHIFT: 72,
  CONVERT: 73,
  BOUNDS: 74,
} as const;

export const PASS_CODE = 1001;
export const FAIL_CODE = 1002;

export type ExpectedKind = "result" | "trap" | "status";

export function inTrapBand(n: number): boolean {
  return n >= TRAP_MIN && n <= TRAP_MAX;
}

/**
 * Returns null when `expected` is a legal expectation for `kind`, or a
 * sentence explaining why the case cannot distinguish a trap from a result.
 */
export function validateExpectation(kind: ExpectedKind, expected: number): string | null {
  if (!Number.isInteger(expected) || expected < 0) {
    return `expected value ${expected} is not a non-negative integer`;
  }
  if (!Number.isSafeInteger(expected)) {
    return `expected value ${expected} is outside the exact integer range of the oracle`;
  }
  if (kind === "trap") {
    if (!inTrapBand(expected)) {
      return `trap expectation ${expected} is outside the runtime-error band ${TRAP_MIN}..${TRAP_MAX}`;
    }
    return null;
  }
  if (kind === "status") {
    if (expected !== 0 && expected !== 1) {
      return `status expectation ${expected} is not 0 or 1`;
    }
    return null;
  }
  // kind === "result"
  if (inTrapBand(expected)) {
    return `ordinary result ${expected} lies in the runtime-error band ${TRAP_MIN}..${TRAP_MAX} — cannot distinguish a trap from a result`;
  }
  if (expected <= BIAS_MIN) {
    return `ordinary result ${expected} is not biased above ${BIAS_MIN}`;
  }
  const linuxExit = expected & 0xff;
  if (inTrapBand(linuxExit)) {
    return `ordinary result ${expected} has Linux exit status ${linuxExit}, inside the runtime-error band ${TRAP_MIN}..${TRAP_MAX} — the cross-check cannot distinguish a trap from a result`;
  }
  return null;
}

export interface RunOutcome {
  exitCode: number | null;
  signalCode: string | null;
  timedOut: boolean;
  stdout: string;
  stderr: string;
}

export function runProcess(cmd: string[], timeoutMs: number): RunOutcome {
  const proc = Bun.spawnSync(cmd, {
    stdout: "pipe",
    stderr: "pipe",
    timeout: timeoutMs,
  });
  return {
    exitCode: proc.exitCode,
    signalCode: proc.signalCode ?? null,
    timedOut: proc.exitedDueToTimeout === true,
    stdout: proc.stdout.toString(),
    stderr: proc.stderr.toString(),
  };
}

/** Structural checks every raw image must satisfy (SECURITY-BAR §3). */
export function checkRawImage(image: Uint8Array): string | null {
  if (image.length === 0) return "empty raw image";
  if (image.length >= 4 && image[0] === 0x7f && image[1] === 0x45 && image[2] === 0x4c && image[3] === 0x46) {
    return "raw image starts with an ELF header; entry must be at offset 0";
  }
  for (let i = 0; i + 1 < image.length; i += 1) {
    if (image[i] === 0x0f && image[i + 1] === 0x05) {
      return `raw image contains the syscall opcode 0f 05 at offset ${i}`;
    }
  }
  if (image[image.length - 1] !== 0xc3) {
    return `raw image does not end in ret (0xc3), last byte 0x${image[image.length - 1]!.toString(16).padStart(2, "0")}`;
  }
  return null;
}

/** Structural checks for the Linux ELF profile (magic + W^X). */
export function checkLinuxElf(elf: Uint8Array): string | null {
  if (elf.length < 72) return "ELF image is too short";
  if (!(elf[0] === 0x7f && elf[1] === 0x45 && elf[2] === 0x4c && elf[3] === 0x46)) {
    return "Linux profile did not produce an ELF image";
  }
  const flags = elf[68]! | (elf[69]! << 8) | (elf[70]! << 16) | (elf[71]! << 24);
  if ((flags & 0x2) !== 0) {
    return `PT_LOAD program header is writable (flags 0x${flags.toString(16)}) — W^X is required`;
  }
  return null;
}

let harnessPath: string | null = null;

export function rawHarness(): string {
  if (harnessPath !== null) return harnessPath;
  const bin = join(OUT, "raw-harness");
  const gcc = runProcess(
    ["gcc", "-O2", "-Wall", "-Wextra", "-o", bin, join(ROOT, "conformance/raw-harness.c")],
    30_000,
  );
  if (gcc.exitCode !== 0) {
    throw new Error(`cannot build the raw harness: ${gcc.stderr.trim()}`);
  }
  harnessPath = bin;
  return bin;
}

let seq = 0;

/** Run a raw image under the test-only C loader; returns the rax result. */
export function runRawImage(image: Uint8Array, timeoutMs = 5_000): { result?: number; error?: string; timedOut?: boolean } {
  const struct = checkRawImage(image);
  if (struct !== null) return { error: struct };
  seq += 1;
  const path = join(OUT, `raw-${seq}.bin`);
  writeFileSync(path, image);
  const proc = runProcess([rawHarness(), path], timeoutMs);
  if (proc.timedOut) return { error: `raw image did not finish within ${timeoutMs} ms`, timedOut: true };
  if (proc.signalCode) return { error: `raw harness died with signal ${proc.signalCode}` };
  if (proc.exitCode !== 0) {
    return { error: `raw harness exited ${proc.exitCode}: ${proc.stderr.trim() || proc.stdout.trim()}` };
  }
  const m = /result=(-?\d+)/.exec(proc.stdout);
  if (!m) return { error: `raw harness output unreadable: ${JSON.stringify(proc.stdout.trim())}` };
  return { result: Number(m[1]) };
}

/** Run a Linux ELF image; returns its process exit status. */
export function runLinuxElf(elf: Uint8Array, timeoutMs = 5_000): { exitCode?: number; error?: string; timedOut?: boolean } {
  const struct = checkLinuxElf(elf);
  if (struct !== null) return { error: struct };
  seq += 1;
  const path = join(OUT, `linux-${seq}.bin`);
  writeFileSync(path, elf);
  chmodSync(path, 0o755);
  const proc = runProcess([path], timeoutMs);
  if (proc.timedOut) return { error: `Linux binary did not finish within ${timeoutMs} ms`, timedOut: true };
  if (proc.signalCode) return { error: `Linux binary died with signal ${proc.signalCode}` };
  if (proc.exitCode === null) return { error: "Linux binary produced no exit status" };
  return { exitCode: proc.exitCode };
}

export interface CaseBase {
  name: string;
  source: string;
  kind: ExpectedKind;
  expected: number;
}

/** Validate a case declaration before running it. */
export function rejectUnbanded<T extends CaseBase>(cases: T[]): string[] {
  const problems: string[] = [];
  for (const c of cases) {
    const why = validateExpectation(c.kind, c.expected);
    if (why !== null) problems.push(`${c.name}: ${why}`);
  }
  return problems;
}

export const MAX_U64 = (1n << 64n) - 1n;
export const MAX_I64 = (1n << 63n) - 1n;

export function fitsType(value: bigint, type: string): boolean {
  if (type === "bool" || type === "status") return false;
  const signed = type[0] === "i";
  const width = BigInt(Number(type.slice(1)));
  if (signed) {
    const min = -(1n << (width - 1n));
    const max = (1n << (width - 1n)) - 1n;
    return value >= min && value <= max;
  }
  return value >= 0n && value <= (1n << width) - 1n;
}

export interface Biased {
  bias: bigint;
  expected: number;
}

/**
 * Pick a bias so that bias + value is a legal ordinary result: > 1000 and its
 * low byte (the Linux exit status) is outside 64..127. Returns null when the
 * value cannot be represented that way (e.g. u64 max or i64 min).
 */
export function biasedValue(value: bigint, signed: boolean): Biased | null {
  const base = signed ? 4096n : 1024n;
  for (const offset of [0n, 128n]) {
    const bias = base + offset;
    const expected = bias + value;
    if (expected <= BigInt(BIAS_MIN) || expected > (signed ? MAX_I64 : MAX_U64)) continue;
    if (!Number.isSafeInteger(Number(expected))) continue;
    if (validateExpectation("result", Number(expected)) !== null) continue;
    return { bias, expected: Number(expected) };
  }
  return null;
}
