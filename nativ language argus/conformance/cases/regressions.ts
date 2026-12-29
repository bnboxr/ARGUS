// Regressions for the P0 defects R1, R2 and R3 (KNOWN-ISSUES.md, FIX-P1.md).
//
// R1: the type of a name comes from the binding that reaches the use, not a
//     flat per-region "first bind wins" map; a reenter arm must not mask the
//     overflow test of the arm that falls through.
// R2: !exit inside a fork arm is rejected with a located diagnostic, never
//     dropped silently.
// R3: a region whose every path reenters and that never binds its result port
//     is a located diagnostic at the region, never an ICE.

import type { PositiveCase } from "./positive";
import type { NegativeCase } from "./negative";
import { TRAP } from "../oracle";

const forkShape = (loopBind: string, doneBody: string, result: string, tail: string): string => `[[start]]
[[region spin : (n:u64) -> (${result}) !none]]
  n, 0:u64 >> gt >> more
  more >> fork >> loop, done
  [[loop]]
    ${loopBind}
    n, 1:u64 >> sub! >> next
    next >> reenter spin
  [[end]]
  [[done]]
    ${doneBody}
  [[end]]
[[end]]
1:u64 >> spin >> out
${tail}
[[end]]
`;

export function regressionPositiveCases(): PositiveCase[] {
  return [
    {
      name: "R1: a reenter arm's u64 binding must not mask u8 overflow (trap 70)",
      source: forkShape("n >> x", "200:u8 >> x\n    x, 100:u8 >> add! >> r", "r:u8", "out >> !exit"),
      kind: "trap",
      expected: TRAP.OVERFLOW,
    },
    {
      name: "R1: a reenter arm's u8 binding must not narrow u64 arithmetic",
      source: forkShape(
        "7:u8 >> x",
        "300:u64 >> x\n    x, 0:u64 >> add! >> y\n    y, 1024:u64 >> add! >> r",
        "r:u64",
        "out >> !exit",
      ),
      kind: "result",
      expected: 1324,
    },
    {
      name: "R1: u8 sub! underflow in the same fork shape traps",
      source: forkShape("-1:i64 >> x", "0:u8 >> x\n    x, 1:u8 >> sub! >> r", "r:u8", "out >> !exit"),
      kind: "trap",
      expected: TRAP.OVERFLOW,
    },
  ];
}

export function regressionNegativeCases(): NegativeCase[] {
  return [
    {
      name: "R2: !exit inside a fork arm is rejected at line:column",
      source: `[[start]]
1:u64, 0:u64 >> eq >> t
t >> fork >> a, b
[[a]]
  7:u64 >> !exit
[[end]]
[[b]]
  1:u64 >> code
[[end]]
code >> !exit
[[end]]
`,
      line: 5,
      col: 12,
      message: "!exit inside a fork arm is not supported yet",
    },
    {
      name: "R3: a region that never returns and never binds its result is located, not ICE",
      source: `[[start]]
[[effects io]]
[[region idle : (n:u64) -> (r:u64) !none]]
n >> reenter idle
[[end]]
1:u64, 1:u64 >> eq >> ok
ok >> status >> code
code >> !exit
[[end]]
`,
      line: 3,
      col: 10,
      message: "region 'idle' never returns (every path reenters), so its result port 'r' is never bound",
    },
    {
      name: "R4: negative device address is rejected at line:column",
      source: `[[start]]
[[effects io, device]]
[[device uart : at -268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
      line: 3,
      col: 20,
      message: "device address cannot be negative: got -268435456",
    },
    {
      name: "R4: negative device span is rejected at line:column",
      source: `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span -8:u64]]
  [[register status : 0:u64, u8, read, volatile]]
[[end]]
0:u8 >> !exit
[[end]]
`,
      line: 3,
      col: 40,
      message: "device span cannot be negative: got -8",
    },
    {
      name: "R4: negative register offset is rejected at line:column",
      source: `[[start]]
[[effects io, device]]
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : -8:u64, u8, read, volatile]]
[[end]]
uart.status >> read >> seen
seen >> !exit
[[end]]
`,
      line: 4,
      col: 23,
      message: "register offset cannot be negative: got -8",
    },
  ];
}
