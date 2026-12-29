// ARGUS seed compiler — stage 4: loading a program and its modules.
//
// A file is a program (it has [[start]]) or a module (declarations only). A
// program's `[[takes "path"]]` lines name the module files it imports; a
// module's `[[takes …]]` lines do the same. Paths are relative to the importing
// file's directory, a path is never absolute, no path is imported twice in one
// file and imports never form a cycle.
//
// Each import resolves to a module object (`.argusm`) when one exists next to
// the source, and to the source otherwise. An object older than its source is
// refused at the import line instead of being used silently. A module reached
// twice (a diamond) is loaded once.

import { createHash } from "node:crypto";
import { posix } from "node:path";
import { CompileError, type Diag } from "./diagnostics";
import { lex } from "./lexer";
import { deserializeModule, type ModuleAnnotations } from "./module-file";
import {
  parseHeader,
  parseUnit,
  type GivesDecl,
  type ImportDecl,
  type UnitAst,
} from "./parser";

/** What the host found for one import path. Either part may be missing. */
export interface ImportFiles {
  source?: { text: string; mtimeMs: number };
  object?: { text: string; mtimeMs: number };
}

/**
 * Reads files for the compiler. `fromDisplay` is the importing file as printed
 * in diagnostics; `spec` is the path exactly as written in [[takes]]. Returns
 * null when neither the source nor a module object exists.
 */
export type ModuleResolver = (fromDisplay: string, spec: string) => ImportFiles | null;

export interface ProjectUnit {
  /** The file as printed in diagnostics (relative to the root file's directory). */
  display: string;
  ast: UnitAst;
  imports: { decl: ImportDecl; unit: ProjectUnit }[];
  gives: GivesDecl | null;
  /** Set when the body came from a `.argusm`: the body was checked already. */
  prechecked?: ModuleAnnotations;
  fromObject: boolean;
}

export interface Project {
  mode: "program" | "module";
  root: ProjectUnit;
  /** Root first, then every module in the order its import line first appears. */
  units: ProjectUnit[];
}

interface Note {
  file: string;
  line: number;
  col: number;
  message: string;
}

function fail(file: string, line: number, col: number, message: string, note?: Note): never {
  const diags: Diag[] = [{ file, line, col, message }];
  if (note) diags.push({ file: note.file, line: note.line, col: note.col, severity: "note", message: note.message });
  throw new CompileError(file, diags);
}

export function sourceHashOf(source: string): string {
  return "sha256:" + createHash("sha256").update(source, "utf8").digest("hex");
}

export function loadProject(
  rootSource: string,
  rootDisplay: string,
  resolver: ModuleResolver | undefined,
  mode: "program" | "module",
): Project {
  const units: ProjectUnit[] = [];
  const byDisplay = new Map<string, ProjectUnit>();
  const stack: string[] = [];

  const resolveImport = (unit: ProjectUnit, decl: ImportDecl, seen: Map<string, ImportDecl>): ProjectUnit => {
    const spec = decl.path;
    const atFile = unit.display;
    const atLine = decl.pathLine;
    const atCol = decl.pathCol;
    if (spec.startsWith("/")) {
      fail(atFile, atLine, atCol, `an import path must be relative, got '${spec}' — a path is relative to the importing file`);
    }
    const norm = posix.normalize(spec);
    const first = seen.get(norm);
    if (first) {
      fail(atFile, atLine, atCol, `'${spec}' is imported twice — one [[takes]] brings a module's names in once`, {
        file: atFile,
        line: first.pathLine,
        col: first.pathCol,
        message: `'${spec}' first imported here`,
      });
    }
    seen.set(norm, decl);

    const display = posix.normalize(posix.join(posix.dirname(unit.display), spec));
    if (display === "." || display === ".." || display.endsWith("/")) {
      fail(atFile, atLine, atCol, `'${spec}' does not name a file`);
    }
    if (stack.includes(display)) {
      const i = stack.indexOf(display);
      const cycle = [...stack.slice(i), display].join(" -> ");
      fail(atFile, atLine, atCol, `import cycle: ${cycle}`);
    }
    const existing = byDisplay.get(display);
    if (existing) return existing;

    const files = resolver ? resolver(unit.display, spec) : null;
    if (!files || (!files.source && !files.object)) {
      fail(atFile, atLine, atCol, `cannot read '${display}' — no such file`);
    }
    if (files.object) return buildFromObject(display, files, { file: atFile, line: atLine, col: atCol });
    return buildFromSource(display, files.source!.text, false, { file: atFile, line: atLine, col: atCol });
  };

  const buildFromObject = (
    display: string,
    files: ImportFiles,
    at: { file: string; line: number; col: number },
  ): ProjectUnit => {
    const objectDisplay = display.replace(/\.argus$/, ".argusm");
    let raw: unknown;
    try {
      raw = JSON.parse(files.object!.text);
    } catch {
      fail(at.file, at.line, at.col, `'${objectDisplay}' is not a valid ARGUS module object: not JSON`);
    }
    let ast: Extract<UnitAst, { kind: "module" }>;
    let annotations: ModuleAnnotations;
    try {
      ({ ast, annotations } = deserializeModule(raw, display));
    } catch (err) {
      fail(
        at.file,
        at.line,
        at.col,
        `'${objectDisplay}' is not a valid ARGUS module object: ${(err as Error).message}`,
      );
    }
    // An object older than its source is refused, never used silently. The
    // hash catches a source edited back to an older timestamp.
    if (files.source) {
      const hash = sourceHashOf(files.source.text);
      const objHash = (raw as { sourceHash?: unknown }).sourceHash;
      if (files.source.mtimeMs > files.object!.mtimeMs || hash !== objHash) {
        fail(at.file, at.line, at.col, `'${display}' is newer than '${objectDisplay}' — recompile the module`);
      }
    }
    stack.push(display);
    const unit: ProjectUnit = {
      display,
      ast,
      imports: [],
      gives: ast.gives,
      prechecked: annotations,
      fromObject: true,
    };
    byDisplay.set(display, unit);
    units.push(unit);
    const seen = new Map<string, ImportDecl>();
    for (const decl of ast.imports) {
      unit.imports.push({ decl, unit: resolveImport(unit, decl, seen) });
    }
    stack.pop();
    return unit;
  };

  const buildFromSource = (
    display: string,
    source: string,
    isRoot: boolean,
    at: { file: string; line: number; col: number } | null,
  ): ProjectUnit => {
    if (stack.includes(display)) {
      const i = stack.indexOf(display);
      fail(at?.file ?? display, at?.line ?? 1, at?.col ?? 1, `import cycle: ${[...stack.slice(i), display].join(" -> ")}`);
    }
    const tokens = lex(source, display);
    const header = parseHeader(tokens, display);
    if (!isRoot && header.startsProgram) {
      fail(at!.file, at!.line, at!.col, `'${display}' is a program (it has [[start]]) and cannot be imported`);
    }
    stack.push(display);
    const unit: ProjectUnit = {
      display,
      ast: null as unknown as UnitAst,
      imports: [],
      gives: header.gives,
      fromObject: false,
    };
    byDisplay.set(display, unit);
    units.push(unit);

    // Imported modules first: the parser needs every region name an imported
    // module declares to read `x >> send >> done` as a call. Whether the name
    // is actually given out (or visible at all) is the checker's decision —
    // that is where "not given out by uart.argus" is reported, at the use.
    const externalRegions = new Set<string>();
    const seen = new Map<string, ImportDecl>();
    for (const decl of header.imports) {
      const target = resolveImport(unit, decl, seen);
      unit.imports.push({ decl, unit: target });
      for (const r of target.ast.regions) externalRegions.add(r.name);
    }
    const ast = parseUnit(tokens, display, externalRegions);
    unit.ast = ast;
    unit.gives = ast.gives;
    stack.pop();
    return unit;
  };

  const root = buildFromSource(rootDisplay, rootSource, true, null);

  if (mode === "program" && root.ast.kind !== "program") {
    fail(
      rootDisplay,
      1,
      1,
      `'${rootDisplay}' is a module, not a program — a module has no [[start]]; compile it with --module, or import it from a program`,
    );
  }
  if (mode === "module" && root.ast.kind !== "module") {
    const p = root.ast;
    fail(
      rootDisplay,
      p.startLine,
      p.startCol,
      `'${rootDisplay}' is a program (it has [[start]]) — --module compiles a module, which is declarations only`,
    );
  }

  return { mode, root, units };
}
