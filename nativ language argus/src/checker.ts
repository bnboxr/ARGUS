// ARGUS seed compiler — static checks: names, types, ports, effects, control.
//
// Every value is immutable, has one type and one unique name in its region,
// and may only be referenced by an earlier statement on the same path.
//
// Variant A rules enforced here:
//   * a region's parameters are its input ports, its result port(s) its output;
//   * a call must pass one value per parameter, of the declared type, and may
//     only require effects the caller declares;
//   * a fork takes a bool and opens exactly two arms; every arm that falls
//     through must bind the same names with the same types (the junction);
//   * reenter targets the enclosing region, matches its parameters, and is the
//     last operation of its arm (tail position, checked by the parser);
//   * region calls must be acyclic — loops are reenter, never recursion, so no
//     input can exhaust the stack through calls;
//   * every path that reaches the end of a region binds its result ports.
//
// All errors are collected so a single run reports everything it can.

import { CompileError, type Diag } from "./diagnostics";
import { INT_TYPES, isIntType, isSigned, widthOf } from "./types";
import type {
  ForkStmt,
  NodeStmt,
  Operand,
  Port,
  Program,
  RegionDef,
  Stmt,
  Type,
} from "./parser";

const INTEGRAL: Type[] = [...INT_TYPES];

function isIntegral(t: Type): boolean {
  return INTEGRAL.includes(t);
}

export interface RegionCheck {
  def: RegionDef;
  /** False when every path reenters, i.e. the region never returns. */
  returns: boolean;
}

export interface CheckResult {
  regions: Map<string, RegionCheck>;
  /**
   * The type of every operand at the point where it is used, resolved on the
   * path that actually reaches that use. This — not a per-name map — is what
   * code generation reads: a name may be bound with different types on
   * different paths (an arm that reenters versus one that falls through), and
   * only the binding that reaches the use may decide the overflow test.
   */
  operandTypes: Map<Operand, Type>;
}

interface Ctx {
  regionName: string | null;
  effects: Set<string>;
}

/** Does this statement list reach the end of its block? */
function fallsThrough(stmts: Stmt[]): boolean {
  for (const s of stmts) {
    if (s.kind === "reenter") return false;
    if (s.kind === "fork" && !s.arms.some((a) => fallsThrough(a.body))) return false;
  }
  return true;
}

export function check(prog: Program, file: string): CheckResult {
  const diags: Diag[] = [];
  const err = (line: number, col: number, message: string) => {
    diags.push({ line, col, message });
  };

  // --- region table --------------------------------------------------------
  const regions = new Map<string, RegionCheck>();
  for (const def of prog.regions) {
    if (regions.has(def.name)) {
      err(def.line, def.col, `duplicate region '${def.name}'`);
      continue;
    }
    const seen = new Set<string>();
    for (const p of [...def.params, ...def.results]) {
      if (seen.has(p.name)) {
        err(p.line, p.col, `duplicate port name '${p.name}' in region '${def.name}'`);
      }
      seen.add(p.name);
    }
    if (def.results.length !== 1) {
      err(
        def.line,
        def.col,
        def.results.length === 0
          ? `region '${def.name}' declares no result port — a region returns exactly one result in this seed`
          : `region '${def.name}' declares ${def.results.length} result ports — a region returns exactly one in this seed`,
      );
    }
    regions.set(def.name, { def, returns: fallsThrough(def.body) });
  }

  // --- recursion: region calls must be acyclic -----------------------------
  type Edge = { from: string; to: string; line: number; col: number };
  const edges: Edge[] = [];
  const collectCalls = (stmts: Stmt[], from: string) => {
    for (const s of stmts) {
      if (s.kind === "call") edges.push({ from, to: s.region, line: s.line, col: s.col });
      if (s.kind === "fork") for (const a of s.arms) collectCalls(a.body, from);
    }
  };
  for (const def of prog.regions) collectCalls(def.body, def.name);
  collectCalls(prog.body, "<graph>");

  const adjacency = new Map<string, Edge[]>();
  for (const e of edges) {
    const list = adjacency.get(e.from) ?? [];
    list.push(e);
    adjacency.set(e.from, list);
  }
  const state = new Map<string, "visiting" | "done">();
  const stack: string[] = [];
  const visit = (node: string): void => {
    state.set(node, "visiting");
    stack.push(node);
    for (const e of adjacency.get(node) ?? []) {
      const s = state.get(e.to);
      if (s === "visiting") {
        const at = stack.indexOf(e.to);
        const cycle = [...stack.slice(at >= 0 ? at : 0), e.to].join(" -> ");
        err(e.line, e.col, `call to '${e.to}' closes a recursion cycle (${cycle}) — region calls must not recurse; use reenter for loops`);
        continue;
      }
      if (s === undefined) visit(e.to);
    }
    stack.pop();
    state.set(node, "done");
  };
  for (const name of regions.keys()) {
    if (state.get(name) === undefined) visit(name);
  }

  // --- bodies --------------------------------------------------------------
  const operandTypes = new Map<Operand, Type>();
  const resolve = (o: Operand, env: Map<string, Type>): Type => {
    let t: Type;
    if (o.kind === "literal") {
      t = o.type;
    } else {
      const bound = env.get(o.name);
      if (bound === undefined) {
        err(o.line, o.col, `unknown name '${o.name}' — a value must be defined earlier in this region`);
        t = "unknown";
      } else {
        t = bound;
      }
    }
    operandTypes.set(o, t);
    return t;
  };

  const bind = (name: string, ty: Type, at: { line: number; col: number }, env: Map<string, Type>) => {
    if (env.has(name)) {
      err(at.line, at.col, `duplicate value name '${name}' in this region`);
      return;
    }
    env.set(name, ty);
  };

  const checkArgs = (
    operands: Operand[],
    ports: Port[],
    env: Map<string, Type>,
    at: { line: number; col: number },
    what: string,
  ) => {
    if (operands.length !== ports.length) {
      err(at.line, at.col, `${what} takes ${ports.length} argument(s), got ${operands.length}`);
      return;
    }
    for (let i = 0; i < ports.length; i += 1) {
      const o = operands[i]!;
      const got = resolve(o, env);
      if (got !== "unknown" && got !== ports[i]!.type) {
        err(o.line, o.col, `${what} parameter '${ports[i]!.name}' is ${ports[i]!.type}, got ${got}`);
      }
    }
  };

  const checkOperation = (node: NodeStmt, ts: Type[]): Type => {
    const { op, operands } = node;
    const fail = (message: string) => err(node.line, node.col, message);
    const arity = (n: number): boolean => {
      if (operands.length !== n) {
        fail(`${op} takes ${n} operand${n === 1 ? "" : "s"}, got ${operands.length}`);
        return false;
      }
      return true;
    };
    const poisoned = ts.some((t) => t === "unknown");

    /** Two integer operands of one and the same type; returns that type. */
    const sameInt = (): Type => {
      const [a, b] = ts as [Type, Type];
      if (!isIntType(a) || !isIntType(b)) {
        fail(`${op} needs two integer operands, got ${a} and ${b}`);
        return "unknown";
      }
      if (a !== b) {
        fail(`${op} needs two operands of the same type, got ${a} and ${b}`);
        return "unknown";
      }
      return a;
    };

    /** One integer operand, plus the target type the source names. */
    const conversion = (): Type => {
      const src = ts[0]!;
      const dst = node.targetType;
      if (dst === undefined) {
        fail(`internal: ${op} has no target type`);
        return "unknown";
      }
      if (!isIntType(src)) {
        fail(`${op} converts an integer, got ${src}`);
        return "unknown";
      }
      if (op === "zext") {
        if (isSigned(src)) {
          fail(`zext widens an unsigned value; ${src} is signed — use sext`);
          return "unknown";
        }
        if (widthOf(dst) <= widthOf(src)) {
          fail(`zext must widen, but ${src} -> ${dst} would lose information — trunc! narrows explicitly`);
          return "unknown";
        }
      } else if (op === "sext") {
        if (!isSigned(src)) {
          fail(`sext widens a signed value; ${src} is unsigned — use zext`);
          return "unknown";
        }
        if (!isSigned(dst) || widthOf(dst) <= widthOf(src)) {
          fail(`sext must widen to a signed type, but ${src} -> ${dst} is not a wider signed type`);
          return "unknown";
        }
      } else {
        // trunc!: narrower, or the same width with the other signedness.
        if (widthOf(dst) > widthOf(src)) {
          fail(`trunc! narrows, but ${src} -> ${dst} widens — use zext or sext`);
          return "unknown";
        }
        if (widthOf(dst) === widthOf(src) && isSigned(dst) === isSigned(src)) {
          fail(`trunc! from ${src} to ${dst} changes nothing`);
          return "unknown";
        }
      }
      return dst;
    };

    switch (op) {
      case "bind": {
        if (!arity(1)) return "unknown";
        return ts[0]!;
      }

      case "add!":
      case "sub!":
      case "mul!":
      case "div!":
      case "and":
      case "or":
      case "xor":
      case "shl":
      case "shr": {
        if (!arity(2)) return "unknown";
        if (poisoned) return "unknown";
        return sameInt();
      }

      case "eq": {
        if (!arity(2)) return "unknown";
        const [a, b] = ts as [Type, Type];
        if (poisoned) return "unknown";
        if (a !== b) {
          fail(`eq compares two values of the same type, got ${a} and ${b}`);
          return "unknown";
        }
        if (!isIntType(a) && a !== "bool") {
          fail(`eq compares two integers or two bools, got ${a}`);
          return "unknown";
        }
        return "bool";
      }

      case "lt":
      case "le":
      case "gt":
      case "ge": {
        if (!arity(2)) return "unknown";
        if (poisoned) return "unknown";
        const t = sameInt();
        return t === "unknown" ? "unknown" : "bool";
      }

      case "zext":
      case "sext":
      case "trunc!": {
        if (!arity(1)) return "unknown";
        if (poisoned) return "unknown";
        return conversion();
      }

      case "status": {
        if (!arity(1)) return "unknown";
        const a = ts[0]!;
        if (a === "unknown") return "unknown";
        if (a !== "bool") {
          fail(`status turns a bool into an exit status, got ${a}`);
          return "unknown";
        }
        return "status";
      }

      default:
        fail(`unknown operation '${op}'`);
        return "unknown";
    }
  };

  const checkBody = (stmts: Stmt[], env: Map<string, Type>, ctx: Ctx): boolean => {
    for (let idx = 0; idx < stmts.length; idx += 1) {
      const s = stmts[idx]!;

      switch (s.kind) {
        case "node": {
          const ts = s.operands.map((o) => resolve(o, env));
          const rt = checkOperation(s, ts);
          bind(s.target, rt, s, env);
          break;
        }

        case "bind": {
          const t = resolve(s.operand, env);
          bind(s.target, t, s, env);
          break;
        }

        case "call": {
          const info = regions.get(s.region);
          if (!info) {
            err(s.line, s.col, `unknown region '${s.region}'`);
            break;
          }
          checkArgs(s.operands, info.def.params, env, s, `region '${s.region}'`);
          const caller = ctx.regionName === null ? "the graph" : `region '${ctx.regionName}'`;
          for (const e of info.def.effects) {
            if (!ctx.effects.has(e)) {
              err(s.line, s.col, `region '${s.region}' requires effect '${e}', which ${caller} does not declare`);
            }
          }
          if (!info.returns) {
            err(s.line, s.col, `region '${s.region}' never returns (every path reenters), so it cannot be called`);
          }
          if (s.targets.length !== info.def.results.length) {
            err(s.line, s.col, `region '${s.region}' returns ${info.def.results.length} result(s), but ${s.targets.length} name(s) were given`);
          } else {
            s.targets.forEach((t, k) => bind(t, info.def.results[k]!.type, s, env));
          }
          break;
        }

        case "reenter": {
          if (ctx.regionName === null) {
            err(s.line, s.col, "reenter is only valid inside a region");
            return false;
          }
          if (s.region !== ctx.regionName) {
            err(s.line, s.col, `reenter targets '${s.region}', but the enclosing region is '${ctx.regionName}'`);
          }
          const info = regions.get(ctx.regionName);
          if (info) checkArgs(s.operands, info.def.params, env, s, `reenter '${info.def.name}'`);
          return false;
        }

        case "fork": {
          const ty = resolve(s.operand, env);
          if (ty !== "unknown" && ty !== "bool") {
            err(s.line, s.col, `fork needs a bool operand, got ${ty}`);
          }
          const arms = s.arms.map((a) => ({ arm: a, env: new Map(env), falls: false }));
          for (const ar of arms) {
            ar.falls = checkBody(ar.arm.body, ar.env, ctx);
          }
          const falling = arms.filter((a) => a.falls);
          if (falling.length === 0) {
            if (idx + 1 < stmts.length) {
              const next = stmts[idx + 1]!;
              err(next.line, next.col, "unreachable statement — every arm of the fork above reenters");
            }
            return false;
          }

          // A name is visible after the fork only when every arm that falls
          // through binds it, with the same type: that is the junction. Names
          // bound in some arms only stay local to those arms.
          const junction = new Map<string, Type>();
          for (const [name, t] of falling[0]!.env) {
            if (!env.has(name)) junction.set(name, t);
          }
          for (const f of falling) {
            for (const name of [...junction.keys()]) {
              const t = f.env.get(name);
              if (t === undefined) {
                junction.delete(name);
                continue;
              }
              const prev = junction.get(name)!;
              if (prev !== t) {
                err(f.arm.line, f.arm.col, `arm '${f.arm.name}' binds '${name}' as ${t}, another arm binds it as ${prev}`);
              }
            }
          }
          for (const [name, t] of junction) env.set(name, t);
          break;
        }
      }
    }
    return true;
  };

  // --- regions -------------------------------------------------------------
  for (const info of regions.values()) {
    const env = new Map<string, Type>();
    for (const p of info.def.params) {
      env.set(p.name, p.type);
    }
    const ctx: Ctx = {
      regionName: info.def.name,
      effects: info.def.effects,
    };
    const falls = checkBody(info.def.body, env, ctx);
    if (!falls) {
      // No path reaches the end of the region, so the result port is never
      // produced. That is a diagnostic at the region, not a code generator
      // surprise: there is no value to return and nothing to fall through to.
      for (const rp of info.def.results) {
        if (!env.has(rp.name)) {
          err(
            info.def.line,
            info.def.col,
            `region '${info.def.name}' never returns (every path reenters), so its result port '${rp.name}' is never bound`,
          );
        }
      }
    } else {
      for (const rp of info.def.results) {
        const t = env.get(rp.name);
        if (t === undefined) {
          err(
            info.def.line,
            info.def.col,
            `region '${info.def.name}' does not bind its result port '${rp.name}' on the path that reaches the end`,
          );
        } else if (t !== rp.type) {
          err(
            info.def.line,
            info.def.col,
            `result port '${rp.name}' is ${rp.type}, but the region binds it as ${t}`,
          );
        }
      }
    }
  }

  // --- graph body ----------------------------------------------------------
  const graphEnv = new Map<string, Type>();
  const graphCtx: Ctx = { regionName: null, effects: prog.effects };
  const graphFalls = checkBody(prog.body, graphEnv, graphCtx);
  if (!graphFalls) {
    err(prog.exit.line, prog.exit.col, "the graph body never reaches !exit — every path reenters");
  }

  const exitType = resolve(prog.exit.operand, graphEnv);
  if (exitType !== "unknown" && exitType !== "status" && !isIntegral(exitType)) {
    err(
      prog.exit.line,
      prog.exit.col,
      `!exit expects a status value (a 'status', or a u8 or u64 exit code), got ${exitType}`,
    );
  }
  if (!prog.effects.has("io")) {
    err(prog.exit.line, prog.exit.col, "!exit requires the 'io' effect, which the graph does not declare");
  }

  if (diags.length > 0) throw new CompileError(file, diags);
  return { regions, operandTypes };
}
