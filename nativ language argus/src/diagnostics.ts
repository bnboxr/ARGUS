// ARGUS seed compiler — diagnostics.

export interface Diag {
  line: number;
  col: number;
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
  return `${file}:${d.line}:${d.col}: error: ${d.message}`;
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
