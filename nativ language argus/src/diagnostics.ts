// ARGUS seed compiler — diagnostics.
//
// A diagnostic is `<file>:<line>:<col>: error: <message>`. Stage 4 (modules)
// adds two things and nothing else: the file part may name an imported file
// (the root file is printed as it was given), and a diagnostic may be a `note`
// that points at a declaration in another file:
//
//   main.argus:6:15: error: ...
//   uart.argus:14:1: note: 'send' declared here

export interface Diag {
  /** File the diagnostic belongs to; absent means the root file. */
  file?: string;
  line: number;
  col: number;
  severity?: "error" | "note";
  message: string;
}

export class CompileError extends Error {
  readonly file: string;
  readonly diags: Diag[];

  constructor(file: string, diags: Diag[]) {
    super(diags.map((d) => formatDiag(file, d)).join("\n"));
    this.name = "CompileError";
    this.file = file;
    this.diags = diags;
  }

  format(): string {
    return this.diags.map((d) => formatDiag(this.file, d)).join("\n");
  }
}

export function formatDiag(file: string, d: Diag): string {
  const where = d.file ?? file;
  const severity = d.severity ?? "error";
  return `${where}:${d.line}:${d.col}: ${severity}: ${d.message}`;
}

/**
 * A failure raised outside the checker that still knows where in the source it
 * happened. It reaches the user as a normal located diagnostic — the same
 * shape as any other error — never as a panic and never at 1:1.
 */
export class LocatedError extends Error {
  readonly line: number;
  readonly col: number;

  constructor(line: number, col: number, message: string) {
    super(message);
    this.name = "LocatedError";
    this.line = line;
    this.col = col;
  }
}
