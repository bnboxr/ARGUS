// Negative conformance cases: invalid programs rejected with a diagnostic at
// an exact line and column. The runner checks both line and col exactly and
// requires every diagnostic the compiler emits to be located inside the source.

export interface NegativeCase {
  name: string;
  source: string;
  line: number;
  col: number;
  message: string;
  /** Known open compiler defect this case exposes, if any. */
  knownOpen?: string;
}

const N = (
  name: string,
  source: string,
  line: number,
  col: number,
  message: string,
  knownOpen?: string,
): NegativeCase => ({ name, source, line, col, message, knownOpen });

export function negativeCases(): NegativeCase[] {
  return [
    // --- lexer -----------------------------------------------------------------
    N("lexer: single '[' is not a tag", `[[start]]\n1:u64 >> v\n[not a tag]\n[[end]]\n`, 3, 1, "unexpected character '[' — tags are written [[name]]"),
    N("lexer: empty tag [[]]", `[[start]]\n[[]]\n[[end]]\n`, 2, 1, "empty tag '[[]]' — a tag needs a name"),
    N("lexer: stray ']'", `[[start]]\n1:u64 >> v ]\n[[end]]\n`, 2, 12, "unexpected character ']' — tags close with ']]'"),
    N("lexer: single '>'", `[[start]]\n1:u64 > v\n[[end]]\n`, 2, 7, "unexpected character '>' — the graph arrow is '>>'"),
    N("lexer: negative literal for unsigned type", `[[start]]\n-1:u8 >> v\n[[end]]\n`, 2, 1, "literal -1 does not fit in u8 (range 0..255)"),
    N("lexer: literal above i64 max", `[[start]]\n9223372036854775808:i64 >> v\n[[end]]\n`, 2, 1, "literal 9223372036854775808 does not fit in i64"),
    N("lexer: unknown sigil", `[[start]]\n1:u64 >> !magic\n[[end]]\n`, 2, 10, "unknown sigil '!magic'"),
    N("lexer: literal above u64 max", `[[start]]\n18446744073709551616:u64 >> v\n[[end]]\n`, 2, 1, "integer literal 18446744073709551616 does not fit in u64"),
    N("lexer: unexpected character @", `[[start]]\n1:u64 >> v @\n[[end]]\n`, 2, 12, "unexpected character '@'"),
    N("lexer: arm tag must not start with a space", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b\n[[ a]]\n1:u64 >> v\n[[end]]\n[[b]]\n2:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 4, 1, "empty tag '[[]]' — a tag needs a name"),

    // --- parser: program and node shapes ---------------------------------------
    N("parser: program must start with [[start]]", `1:u64 >> !exit\n`, 1, 1, "a program starts with [[start]]"),
    N("parser: literal needs a type annotation", `[[start]]\n42 >> v\n[[end]]\n`, 2, 4, "a literal needs a type annotation, e.g. 42:u64"),
    N("parser: unknown type annotation", `[[start]]\n42:f16 >> v\n[[end]]\n`, 2, 4, "expected an integer type after ':'"),
    N("parser: reference takes no type annotation", `[[start]]\n1:u64 >> v\nv:u64 >> !exit\n[[end]]\n`, 3, 2, "a reference takes no type annotation — write the name alone"),
    N("parser: bind takes one operand", `[[start]]\n1:u64, 2:u64 >> bind >> v\nv >> !exit\n[[end]]\n`, 2, 1, "bind takes 1 operand, got 2"),
    N("parser: unknown operation", `[[start]]\n1:u64 >> nosuch >> v\nv >> !exit\n[[end]]\n`, 2, 10, "unknown operation 'nosuch'"),
    N("parser: fork opens exactly two arms (got 1)", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> only\n[[only]]\n1:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 3, 6, "fork opens exactly two arms (true, false), got 1"),
    N("parser: fork opens exactly two arms (got 3)", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b, d\n[[a]]\n1:u64 >> v\n[[end]]\n[[b]]\n2:u64 >> v\n[[end]]\n[[d]]\n3:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 3, 6, "fork opens exactly two arms (true, false), got 3"),
    N("parser: fork arm names must differ", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, a\n[[a]]\n1:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 3, 6, "fork arm names must differ, both are 'a'"),
    N("parser: missing arm after fork", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b\n[[end]]\n`, 4, 1, "missing arm [[a]] for the fork above"),
    N("parser: arm tags must follow fork order", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b\n[[a]]\n1:u64 >> v\n[[end]]\n[[other]]\n2:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 7, 1, "expected arm [[b]], found [[other]]"),
    N("parser: arm tag must be alone on its line", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b\n[[a]] extra\n1:u64 >> v\n[[end]]\n[[b]]\n2:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 4, 4, "the arm tag [[a]] must be alone on its line"),
    N("parser: fork arm cannot be named start", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> start, end\n[[start]]\n1:u64 >> v\n[[end]]\n[[end]]\n2:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 4, 1, "expected the arm tag [[start]] after the fork"),
    N("parser: !exit must be the last graph statement", `[[start]]\n42:u64 >> !exit\n1:u64 >> v\n[[end]]\n`, 3, 1, "!exit must be the last statement of the graph"),
    N("parser: graph needs !exit", `[[start]]\n1:u64 >> v\n[[end]]\n`, 3, 1, "missing !exit — the graph must terminate"),

    // --- parser: regions and effects -------------------------------------------
    N("parser: region missing [[end]]", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> m\n`, 3, 1, "missing [[end]] for region 'f'"),
    N("parser: region header missing arrow", `[[start]]\n[[region f : (n:u64) (m:u64) !none]]\nn >> m\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 2, 22, "expected '->' between the parameter and result ports"),
    N("parser: unknown port type", `[[start]]\n[[region f : (n:f16) -> (m:u64) !none]]\nn >> m\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 2, 17, "unknown type 'f16'"),
    N("parser: region declares two result ports", `[[start]]\n[[region f : (n:u64) -> (a:u64, b:u64) !none]]\nn >> a\n[[end]]\n1:u64 >> f >> v\nv >> !exit\n[[end]]\n`, 2, 10, "region 'f' declares 2 result ports"),
    N("parser: region declares no result port", `[[start]]\n[[region f : (n:u64) -> () !none]]\nn >> m\n[[end]]\n1:u64 >> f >> v\nv >> !exit\n[[end]]\n`, 2, 10, "region 'f' declares no result port"),
    N("parser: duplicate port name", `[[start]]\n[[region f : (n:u64, n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 2, 22, "duplicate port name 'n' in region 'f'"),
    N("parser: reserved operation cannot name a region", `[[start]]\n[[region add! : (n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 2, 10, "'add!' is reserved and cannot name a region"),
    N("parser: reserved word cannot name a region", `[[start]]\n[[region bind : (n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 2, 10, "'bind' is reserved and cannot name a region"),
    N("parser: region call must name its result", `[[start]]\n[[region inc : (n:u64) -> (m:u64) !none]]\nn, 1:u64 >> add! >> m\n[[end]]\n0:u64 >> inc\n[[end]]\n`, 5, 10, "region 'inc' returns a result — name it after '>>'"),
    N("parser: !exit inside a region", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> m\nm >> !exit\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 4, 6, "!exit terminates the graph; a region returns through its result ports"),
    N("parser: unknown effect in graph row", `[[start]]\n[[effects filesystem]]\n42:u64 >> !exit\n[[end]]\n`, 2, 11, "unknown effect 'filesystem'"),
    N("parser: none combined with another effect in graph row", `[[start]]\n[[effects none, io]]\n42:u64 >> !exit\n[[end]]\n`, 2, 11, "'none' cannot be combined with other effects in the graph row"),
    N("parser: none combined with another effect on region", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none, !io]]\nn >> m\n[[end]]\n1:u64 >> !exit\n[[end]]\n`, 2, 33, "'!none' cannot be combined with other effects"),
    N("parser: reenter at graph level", `[[start]]\n1:u64 >> reenter graph\n[[end]]\n`, 2, 10, "reenter targets a region; the graph body is not a region"),
    N("parser: reenter must target enclosing region", `[[start]]\n[[region other : (n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]\n[[region loop : (n:u64) -> (r:u64) !none]]\nn >> other >> m\nm >> reenter other\n[[end]]\n0:u64 >> loop >> v\nv >> !exit\n[[end]]\n`, 7, 6, "reenter targets 'other', but the enclosing region is 'loop'"),
    N("parser: reenter must be last in its arm", `[[start]]\n[[region loop : (n:u64) -> (r:u64) !none]]\nn, 1:u64 >> add! >> n2\nn2 >> reenter loop\nn2 >> r\n[[end]]\n0:u64 >> loop >> v\nv >> !exit\n[[end]]\n`, 5, 1, "reenter is the last operation of its arm — nothing may follow it"),
    N("parser: unreachable statement after both arms reenter", `[[start]]\n[[region loop : (n:u64) -> (r:u64) !none]]\nn, 1:u64 >> add! >> n2\nn2, 3:u64 >> lt >> c\nc >> fork >> a, b\n[[a]]\nn2 >> reenter loop\n[[end]]\n[[b]]\nn2 >> reenter loop\n[[end]]\nn2 >> r\n[[end]]\n0:u64 >> loop >> v\nv >> !exit\n[[end]]\n`, 12, 1, "unreachable statement — every arm of the fork above reenters"),
    N("parser: duplicate value name in region", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn, 1:u64 >> add! >> x\nn, 2:u64 >> add! >> x\nx >> m\n[[end]]\n1:u64 >> f >> v\nv >> !exit\n[[end]]\n`, 4, 1, "duplicate value name 'x' in this region"),
    N("parser: conversion needs a target type", `[[start]]\n1:u8 >> zext >> v\nv >> !exit\n[[end]]\n`, 2, 14, "expected a target type after 'zext', e.g. 'zext u32'"),
    N("parser: conversion target must be an integer type", `[[start]]\n1:u8 >> zext bool >> v\nv >> !exit\n[[end]]\n`, 2, 14, "'bool' is not an integer type"),
    N("parser: type name cannot name a value", `[[start]]\n1:u8 >> u16\nu16 >> !exit\n[[end]]\n`, 2, 9, "'u16' is a type name and cannot name a value"),
    N("parser: type name cannot name a value (bind target)", `[[start]]\n42:u64 >> bind >> u64\nu64 >> !exit\n[[end]]\n`, 2, 19, "'u64' is a type name and cannot name a value"),
    N("parser: type name cannot name a region", `[[start]]\n[[region bool : (n:u64) -> (r:u64) !none]]\n  n >> r\n[[end]]\n42:u64 >> !exit\n[[end]]\n`, 2, 10, "'bool' is a type name and cannot name a region"),
    N("parser: type name cannot name an arm", `[[start]]\n1:u64, 1:u64 >> eq >> b\nb >> fork >> status, u8\n[[status]]\n  1:u64 >> bind >> x\n[[end]]\n[[u8]]\n  2:u64 >> bind >> x\n[[end]]\nx >> !exit\n[[end]]\n`, 3, 14, "'status' is a type name and cannot name an arm"),
    N(
      "parser: reserved word cannot name a value (P1.3)",
      `[[start]]\n1:u64 >> bind >> fork\nfork >> !exit\n[[end]]\n`,
      2,
      18,
      "'fork' is reserved and cannot name a value",
      "P1.3: reserved words applied inconsistently",
    ),
    N("parser: !exit in a fork arm is rejected, not dropped (R2)", `[[start]]\n1:u64, 0:u64 >> eq >> t\nt >> fork >> a, b\n[[a]]\n  7:u64 >> !exit\n[[end]]\n[[b]]\n  1:u64 >> code\n[[end]]\ncode >> !exit\n[[end]]\n`, 5, 12, "!exit inside a fork arm is not supported yet"),
    N("parser: !exit in a fork arm (unindented) is rejected", `[[start]]\n1:u64, 0:u64 >> eq >> t\nt >> fork >> a, b\n[[a]]\n7:u64 >> !exit\n[[end]]\n[[b]]\n1:u64 >> code\n[[end]]\ncode >> !exit\n[[end]]\n`, 5, 10, "!exit inside a fork arm is not supported yet"),

    // --- checker: names, joins, regions, effects --------------------------------
    N("checker: duplicate region", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> m\n[[end]]\n1:u64 >> f >> v\nv >> !exit\n[[end]]\n`, 5, 10, "duplicate region 'f'"),
    N("checker: name bound in only one arm is not visible after fork", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b\n[[a]]\n1:u64 >> x\n[[end]]\n[[b]]\n2:u64 >> y\n[[end]]\nx >> !exit\n[[end]]\n`, 10, 1, "unknown name 'x'"),
    N("checker: arms bind the same name with different types", `[[start]]\n1:u64, 1:u64 >> eq >> c\nc >> fork >> a, b\n[[a]]\n1:u64 >> v\n[[end]]\n[[b]]\n1:u64, 1:u64 >> eq >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 7, 1, "arm 'b' binds 'v' as bool, another arm binds it as u64"),
    N("checker: region that never returns cannot be called", `[[start]]\n[[region spin : (n:u64) -> (r:u64) !none]]\nn, 1:u64 >> add! >> n2\nn2 >> reenter spin\n[[end]]\n0:u64 >> spin >> v\nv >> !exit\n[[end]]\n`, 6, 1, "region 'spin' never returns (every path reenters), so it cannot be called"),
    N("checker: R3 region that never returns does not bind its result (located, not ICE)", `[[start]]\n[[effects io]]\n[[region idle : (n:u64) -> (r:u64) !none]]\nn >> reenter idle\n[[end]]\n1:u64, 1:u64 >> eq >> ok\nok >> status >> code\ncode >> !exit\n[[end]]\n`, 3, 10, "region 'idle' never returns (every path reenters), so its result port 'r' is never bound"),
    N("checker: region does not bind its result port", `[[start]]\n[[region bad : (n:u64) -> (r:u64) !none]]\nn, 1:u64 >> add! >> other\n[[end]]\n0:u64 >> bad >> v\nv >> !exit\n[[end]]\n`, 2, 10, "region 'bad' does not bind its result port 'r' on the path that reaches the end"),
    N("checker: result port bound with the wrong type", `[[start]]\n[[region bad : (n:u64) -> (r:u64) !none]]\nn, 1:u64 >> eq >> r\n[[end]]\n0:u64 >> bad >> v\nv >> !exit\n[[end]]\n`, 2, 10, "result port 'r' is u64, but the region binds it as bool"),
    N("checker: call with the wrong argument count", `[[start]]\n[[region add2 : (a:u64, b:u64) -> (s:u64) !none]]\na, b >> add! >> s\n[[end]]\n1:u64 >> add2 >> v\nv >> !exit\n[[end]]\n`, 5, 1, "region 'add2' takes 2 argument(s), got 1"),
    N("checker: call with the wrong argument type", `[[start]]\n[[region add2 : (a:u64, b:u64) -> (s:u64) !none]]\na, b >> add! >> s\n[[end]]\n1:u64, 1:u64 >> eq >> b\nb, 2:u64 >> add2 >> v\nv >> !exit\n[[end]]\n`, 6, 1, "region 'add2' parameter 'a' is u64, got bool"),
    N("checker: fork needs a bool operand", `[[start]]\n1:u64 >> fork >> a, b\n[[a]]\n1:u64 >> v\n[[end]]\n[[b]]\n2:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 2, 10, "fork needs a bool operand, got u64"),
    N("checker: effect leak from !none region to !io region", `[[start]]\n[[effects io]]\n[[region ioFn : (n:u64) -> (m:u64) !io]]\nn, 1:u64 >> add! >> m\n[[end]]\n[[region pureFn : (n:u64) -> (m:u64) !none]]\nn >> ioFn >> m\n[[end]]\n1:u64 >> pureFn >> v\nv >> !exit\n[[end]]\n`, 7, 1, "region 'ioFn' requires effect 'io', which region 'pureFn' does not declare"),
    N("checker: !exit requires the io effect", `[[start]]\n[[effects none]]\n42:u64 >> !exit\n[[end]]\n`, 3, 11, "!exit requires the 'io' effect, which the graph does not declare"),
    N("checker: reenter with the wrong argument type", `[[start]]\n[[region loop : (n:u64) -> (r:u64) !none]]\nn, 1:u64 >> eq >> b\nb, 1:u64 >> eq >> c\nc >> fork >> again, stop\n[[again]]\nb >> reenter loop\n[[end]]\n[[stop]]\nn >> r\n[[end]]\n[[end]]\n0:u64 >> loop >> v\nv >> !exit\n[[end]]\n`, 7, 1, "reenter 'loop' parameter 'n' is u64, got bool"),
    N("checker: direct recursion is rejected", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> f >> m\n[[end]]\n1:u64 >> f >> v\nv >> !exit\n[[end]]\n`, 3, 1, "call to 'f' closes a recursion cycle (f -> f)"),
    N("checker: mutual recursion is rejected", `[[start]]\n[[region a : (n:u64) -> (m:u64) !none]]\nn >> b >> m\n[[end]]\n[[region b : (n:u64) -> (m:u64) !none]]\nn >> a >> m\n[[end]]\n1:u64 >> a >> v\nv >> !exit\n[[end]]\n`, 6, 1, "call to 'a' closes a recursion cycle (a -> b -> a)"),
    N("checker: a region cannot see another region's values", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> k\nk >> m\n[[end]]\n[[region g : (n:u64) -> (m:u64) !none]]\nk >> m\n[[end]]\n1:u64 >> g >> v\nv >> !exit\n[[end]]\n`, 7, 1, "unknown name 'k'"),
    N("checker: the graph cannot see region values", `[[start]]\n[[region f : (n:u64) -> (m:u64) !none]]\nn >> k\nk >> m\n[[end]]\n1:u64 >> f >> v\nk >> !exit\n[[end]]\n`, 7, 1, "unknown name 'k'"),
    N("checker: status turns a bool into a status", `[[start]]\n1:u64 >> status >> s\ns >> !exit\n[[end]]\n`, 2, 1, "status turns a bool into an exit status, got u64"),
    N("checker: status is not a bool", `[[start]]\n1:u64, 1:u64 >> eq >> b\nb >> status >> s\ns >> fork >> a, z\n[[a]]\n1:u64 >> v\n[[end]]\n[[z]]\n2:u64 >> v\n[[end]]\nv >> !exit\n[[end]]\n`, 4, 6, "fork needs a bool operand, got status"),
    N("checker: !exit rejects bool", `[[start]]\n1:u64, 1:u64 >> eq >> b\nb >> !exit\n[[end]]\n`, 3, 6, "!exit expects a status value (a 'status', or a u8 or u64 exit code), got bool"),
    N("checker: read needs a device register", `[[start]]\n1:u64 >> read >> v\nv >> !exit\n[[end]]\n`, 2, 1, "read takes a device register"),

    // --- checker: integer surface ------------------------------------------------
    N("checker: add! with two widths", `[[start]]\n1:u8, 1:u16 >> add! >> v\nv >> !exit\n[[end]]\n`, 2, 1, "add! needs two operands of the same type, got u8 and u16"),
    N("checker: sub! with two widths", `[[start]]\n1:u8, 1:u16 >> sub! >> v\nv >> !exit\n[[end]]\n`, 2, 1, "sub! needs two operands of the same type, got u8 and u16"),
    N("checker: add! on bool operands", `[[start]]\n1:u64, 1:u64 >> eq >> a\n1:u64, 1:u64 >> eq >> b\na, b >> add! >> v\nv >> !exit\n[[end]]\n`, 4, 1, "add! needs two integer operands, got bool and bool"),
    N("checker: shl with a bool shift count", `[[start]]\n1:u64, 1:u64 >> eq >> b\n1:u64, b >> shl >> v\nv >> !exit\n[[end]]\n`, 3, 1, "shl needs two integer operands, got u64 and bool"),
    N("checker: lt between two widths", `[[start]]\n1:u8, 1:u16 >> lt >> v\nv >> status >> s\ns >> !exit\n[[end]]\n`, 2, 1, "lt needs two operands of the same type, got u8 and u16"),
    N("checker: eq between an integer and a bool", `[[start]]\n1:u64, 1:u64 >> eq >> b\n1:u64, b >> eq >> v\nv >> status >> s\ns >> !exit\n[[end]]\n`, 3, 1, "eq compares two values of the same type, got u64 and bool"),
    N("checker: zext from a signed value", `[[start]]\n-1:i8 >> zext u16 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "zext widens an unsigned value; i8 is signed — use sext"),
    N("checker: zext to the same width", `[[start]]\n1:u8 >> zext u8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "zext must widen, but u8 -> u8 would lose information"),
    N("checker: zext that narrows", `[[start]]\n1:u16 >> zext u8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "zext must widen, but u16 -> u8 would lose information"),
    N("checker: sext from an unsigned value", `[[start]]\n1:u8 >> sext i16 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "sext widens a signed value; u8 is unsigned — use zext"),
    N("checker: sext to an unsigned type", `[[start]]\n1:i8 >> sext u16 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "sext must widen to a signed type, but i8 -> u16 is not a wider signed type"),
    N("checker: sext that narrows", `[[start]]\n1:i16 >> sext i8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "sext must widen to a signed type, but i16 -> i8 is not a wider signed type"),
    N("checker: trunc! that widens", `[[start]]\n1:u8 >> trunc! u16 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "trunc! narrows, but u8 -> u16 widens — use zext or sext"),
    N("checker: trunc! that changes nothing", `[[start]]\n1:u8 >> trunc! u8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "trunc! from u8 to u8 changes nothing"),
    N("checker: literal 256 does not fit u8", `[[start]]\n256:u8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "literal 256 does not fit in u8 (range 0..255)"),
    N("checker: negative literal does not fit an unsigned type", `[[start]]\n-1:u64 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "literal -1 does not fit in u64"),
    N("checker: literal 128 does not fit i8", `[[start]]\n128:i8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "literal 128 does not fit in i8 (range -128..127)"),
    N("checker: literal -129 does not fit i8", `[[start]]\n-129:i8 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "literal -129 does not fit in i8 (range -128..127)"),
    N("checker: literal 2^32 does not fit u32", `[[start]]\n4294967296:u32 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "literal 4294967296 does not fit in u32"),
    N("checker: literal 2^63 does not fit i64", `[[start]]\n9223372036854775808:i64 >> v\nv >> !exit\n[[end]]\n`, 2, 1, "literal 9223372036854775808 does not fit in i64"),
    N("checker: literal with bool type", `[[start]]\n1:bool >> v\nv >> !exit\n[[end]]\n`, 2, 3, "expected an integer type after ':'"),
  ];
}
