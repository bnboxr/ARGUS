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
