// Positive conformance cases: programs with known results.
//
// Every ordinary case returns either the computed value biased above 1000 or a
// biased pass/fail code; a trap case must end in the 64..127 band. The runner
// validates every expectation with validateExpectation before compiling.

import { biasedValue, FAIL_CODE, PASS_CODE, TRAP, type ExpectedKind } from "../oracle";

export interface PositiveCase {
  name: string;
  source: string;
  kind: ExpectedKind;
  expected: number;
}

const TYPES = ["u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"] as const;
type IntType = (typeof TYPES)[number];

const isSigned = (t: IntType): boolean => t[0] === "i";

function widenLine(type: IntType): { line: string; name: string; wide: "u64" | "i64" } {
  if (type === "u64") return { line: "", name: "v", wide: "u64" };
  if (type === "i64") return { line: "", name: "v", wide: "i64" };
  if (isSigned(type)) return { line: "v >> sext i64 >> w", name: "w", wide: "i64" };
  return { line: "v >> zext u64 >> w", name: "w", wide: "u64" };
}

/** A value case: return the actual computed value biased above 1000 when the
 * value can be represented that way, otherwise compare it inside the program
 * and return a biased pass/fail code. */
function stripStart(expr: string): string {
  return expr.startsWith("[[start]]\n") ? expr.slice("[[start]]\n".length) : expr;
}

function valueCase(name: string, expr: string, type: IntType, value: bigint): PositiveCase {
  const body = stripStart(expr);
  const b = biasedValue(value, isSigned(type));
  if (b !== null) {
    const w = widenLine(type);
    const lines = [
      "[[start]]",
      body,
      ...(w.line ? [w.line] : []),
      `${w.name}, ${b.bias}:${w.wide} >> add! >> out`,
      "out >> !exit",
      "[[end]]",
      "",
    ];
    return { name, source: lines.join("\n"), kind: "result", expected: b.expected };
  }
  const src = `[[start]]
${body}
v, ${value}:${type} >> eq >> ok
ok >> fork >> pass, fail
[[pass]]
  ${PASS_CODE}:u64 >> out
[[end]]
[[fail]]
  ${FAIL_CODE}:u64 >> out
[[end]]
out >> !exit
[[end]]
`;
  return { name, source: src, kind: "result", expected: PASS_CODE };
}

function trapCase(name: string, expr: string, code: number): PositiveCase {
  const src = `[[start]]
${stripStart(expr)}
0:u64 >> !exit
[[end]]
`;
  return { name, source: src, kind: "trap", expected: code };
}

/** A bool-producing expression: fork into two distinct biased codes. */
function truthCase(name: string, expr: string, expected: boolean): PositiveCase {
  const src = `[[start]]
${expr}
v >> fork >> yes, no
[[yes]]
  ${PASS_CODE}:u64 >> out
[[end]]
[[no]]
  ${FAIL_CODE}:u64 >> out
[[end]]
out >> !exit
[[end]]
`;
  return { name, source: src, kind: "result", expected: expected ? PASS_CODE : FAIL_CODE };
}

/** A bool converted through `status` and exited directly. */
function statusCase(name: string, expr: string, expected: boolean): PositiveCase {
  const src = `[[start]]
${expr}
v >> status >> s
s >> !exit
[[end]]
`;
  // status maps a true condition to success (0) and false to failure (1).
  return { name, source: src, kind: "status", expected: expected ? 0 : 1 };
}

export function positiveCases(): PositiveCase[] {
  const cases: PositiveCase[] = [];
  const add = (c: PositiveCase): void => {
    cases.push(c);
  };
  const bin = (a: string, b: string, t: IntType, op: string): string =>
    `${a}:${t}, ${b}:${t} >> ${op} >> v`;

  // --- checked arithmetic, every width and signedness ------------------------
  interface ArithCase {
    type: IntType;
    add: [string, string, string][];
    sub: [string, string, string][];
    mul: [string, string, string][];
    div: [string, string, string][];
    over: string[];
    divZero: string[];
  }
  const ARITH: ArithCase[] = [
    {
      type: "u8",
      add: [["100", "50", "150"], ["255", "0", "255"], ["7", "200", "207"]],
      sub: [["200", "100", "100"], ["0", "0", "0"], ["255", "255", "0"]],
      mul: [["16", "15", "240"], ["255", "1", "255"], ["0", "255", "0"]],
      div: [["250", "7", "35"], ["255", "255", "1"], ["0", "5", "0"]],
      over: [
        "200:u8, 100:u8 >> add!",
        "255:u8, 1:u8 >> add!",
        "0:u8, 1:u8 >> sub!",
        "16:u8, 16:u8 >> mul!",
        "255:u8, 2:u8 >> mul!",
      ],
      divZero: ["5:u8, 0:u8 >> div!"],
    },
    {
      type: "u16",
      add: [["60000", "5000", "65000"], ["65535", "0", "65535"]],
      sub: [["65535", "1", "65534"], ["0", "0", "0"]],
      mul: [["256", "255", "65280"], ["65535", "1", "65535"]],
      div: [["65000", "7", "9285"], ["65535", "65535", "1"]],
      over: ["65535:u16, 1:u16 >> add!", "0:u16, 1:u16 >> sub!", "256:u16, 256:u16 >> mul!"],
      divZero: ["65000:u16, 0:u16 >> div!"],
    },
    {
      type: "u32",
      add: [["4000000000", "294967295", "4294967295"], ["4294967294", "1", "4294967295"]],
      sub: [["4294967295", "1", "4294967294"], ["0", "0", "0"]],
      mul: [["65536", "65535", "4294901760"], ["4294967295", "1", "4294967295"]],
      div: [["4000000000", "3", "1333333333"], ["4294967295", "4294967295", "1"]],
      over: ["4294967295:u32, 1:u32 >> add!", "0:u32, 1:u32 >> sub!", "65536:u32, 65536:u32 >> mul!"],
      divZero: ["4000000000:u32, 0:u32 >> div!"],
    },
    {
      type: "u64",
      add: [["18446744073709551614", "1", "18446744073709551615"], ["18446744073709551615", "0", "18446744073709551615"]],
      sub: [["18446744073709551615", "18446744073709551615", "0"], ["18446744073709551615", "1", "18446744073709551614"]],
      mul: [["4294967296", "4294967295", "18446744069414584320"], ["18446744073709551615", "1", "18446744073709551615"]],
      div: [["18446744073709551615", "2", "9223372036854775807"]],
      over: [
        "18446744073709551615:u64, 1:u64 >> add!",
        "0:u64, 1:u64 >> sub!",
        "4294967296:u64, 4294967296:u64 >> mul!",
      ],
      divZero: ["18446744073709551615:u64, 0:u64 >> div!"],
    },
    {
      type: "i8",
      add: [["-100", "50", "-50"], ["127", "0", "127"], ["-128", "0", "-128"]],
      sub: [["-100", "28", "-128"], ["127", "127", "0"], ["-1", "127", "-128"]],
      mul: [["-16", "8", "-128"], ["-1", "127", "-127"], ["11", "11", "121"]],
      div: [["-100", "7", "-14"], ["127", "-1", "-127"], ["-128", "2", "-64"]],
      over: [
        "100:i8, 100:i8 >> add!",
        "127:i8, 1:i8 >> add!",
        "-128:i8, -1:i8 >> add!",
        "-100:i8, 100:i8 >> sub!",
        "100:i8, -100:i8 >> sub!",
        "-16:i8, 9:i8 >> mul!",
        "16:i8, 8:i8 >> mul!",
        "-128:i8, -1:i8 >> div!",
      ],
      divZero: ["-100:i8, 0:i8 >> div!"],
    },
    {
      type: "i16",
      add: [["-30000", "2000", "-28000"], ["32767", "0", "32767"]],
      sub: [["-32768", "0", "-32768"], ["-32768", "-1", "-32767"], ["-1", "32767", "-32768"]],
      mul: [["-256", "128", "-32768"], ["-1", "32767", "-32767"]],
      div: [["-30000", "7", "-4285"], ["-32768", "2", "-16384"]],
      over: ["30000:i16, 30000:i16 >> add!", "-30000:i16, -30000:i16 >> add!", "-30000:i16, 30000:i16 >> sub!", "-256:i16, 129:i16 >> mul!", "-32768:i16, -1:i16 >> div!"],
      divZero: ["-30000:i16, 0:i16 >> div!"],
    },
    {
      type: "i32",
      add: [["-2000000000", "1000000000", "-1000000000"], ["2147483647", "0", "2147483647"]],
      sub: [["0", "2147483647", "-2147483647"], ["2000000000", "-1", "2000000001"], ["-2147483648", "0", "-2147483648"]],
      mul: [["-65536", "32768", "-2147483648"], ["-1", "2147483647", "-2147483647"]],
      div: [["-2000000000", "3", "-666666666"], ["-2147483648", "2", "-1073741824"]],
      over: ["2000000000:i32, 2000000000:i32 >> add!", "-2000000000:i32, -2000000000:i32 >> add!", "-2000000000:i32, 2000000000:i32 >> sub!", "-65536:i32, 32769:i32 >> mul!", "-2147483648:i32, -1:i32 >> div!"],
      divZero: ["-2000000000:i32, 0:i32 >> div!"],
    },
    {
      type: "i64",
      add: [["9223372036854775806", "1", "9223372036854775807"], ["-9223372036854775808", "0", "-9223372036854775808"]],
      sub: [["-9223372036854775808", "-1", "-9223372036854775807"], ["0", "9223372036854775807", "-9223372036854775807"]],
      mul: [["4294967296", "2147483647", "9223372032559808512"], ["-1", "9223372036854775807", "-9223372036854775807"]],
      div: [["9223372036854775807", "2", "4611686018427387903"], ["-9223372036854775808", "2", "-4611686018427387904"]],
      over: ["9223372036854775807:i64, 1:i64 >> add!", "-9223372036854775808:i64, -1:i64 >> add!", "9223372036854775807:i64, -1:i64 >> sub!", "4294967296:i64, 4294967296:i64 >> mul!", "-9223372036854775808:i64, -1:i64 >> div!"],
      divZero: ["9223372036854775807:i64, 0:i64 >> div!"],
    },
  ];

  for (const c of ARITH) {
    const t = c.type;
    for (const [a, b, r] of c.add) add(valueCase(`${t} add! ${a}+${b}`, bin(a, b, t, "add!"), t, BigInt(r)));
    for (const [a, b, r] of c.sub) add(valueCase(`${t} sub! ${a}-${b}`, bin(a, b, t, "sub!"), t, BigInt(r)));
    for (const [a, b, r] of c.mul) add(valueCase(`${t} mul! ${a}*${b}`, bin(a, b, t, "mul!"), t, BigInt(r)));
    for (const [a, b, r] of c.div) add(valueCase(`${t} div! ${a}/${b}`, bin(a, b, t, "div!"), t, BigInt(r)));
    for (const expr of c.over) add(trapCase(`${t} overflow: ${expr}`, `${expr} >> v`, TRAP.OVERFLOW));
    for (const expr of c.divZero) add(trapCase(`${t} division by zero: ${expr}`, `${expr} >> v`, TRAP.DIVZERO));
  }

  // --- comparisons, signed and unsigned ---------------------------------------
  const CMP_PAIRS: [IntType, string, string][] = [
    ["u8", "0", "0"],
    ["u8", "200", "100"],
    ["u8", "100", "200"],
    ["u16", "65535", "0"],
    ["u16", "300", "65535"],
    ["u32", "4294967295", "4294967294"],
    ["u32", "1", "4294967295"],
    ["u64", "18446744073709551615", "0"],
    ["u64", "4294967296", "4294967295"],
    ["i8", "-128", "127"],
    ["i8", "-1", "0"],
    ["i8", "127", "127"],
    ["i16", "-32768", "32767"],
    ["i16", "-1", "1"],
    ["i32", "-2147483648", "2147483647"],
    ["i32", "0", "-1"],
    ["i64", "-9223372036854775808", "9223372036854775807"],
    ["i64", "-1", "-2"],
  ];
  for (const [t, a, b] of CMP_PAIRS) {
    const av = BigInt(a);
    const bv = BigInt(b);
    const exp: Record<string, boolean> = { eq: av === bv, lt: av < bv, le: av <= bv, gt: av > bv, ge: av >= bv };
    for (const op of ["eq", "lt", "le", "gt", "ge"]) {
      add(truthCase(`${t} ${a} ${op} ${b}`, `${a}:${t}, ${b}:${t} >> ${op} >> v`, exp[op]!));
    }
  }

  // --- bitwise and shifts ------------------------------------------------------
  const BIT_PAIRS: [IntType, string, string][] = [
    ["u8", "200", "100"],
    ["u16", "60000", "12345"],
    ["u32", "4000000000", "123456789"],
    ["u64", "18446744073709551615", "123456789"],
    ["i8", "-16", "3"],
    ["i16", "-32768", "255"],
    ["i32", "-2147483648", "65535"],
    ["i64", "-1", "9223372036854775807"],
  ];
  const decode = (t: IntType, bits: bigint): bigint => {
    const w = BigInt(Number(t.slice(1)));
    const mask = (1n << w) - 1n;
    const x = bits & mask;
    return isSigned(t) && (x >> (w - 1n)) & 1n ? x - (1n << w) : x;
  };
  for (const [t, a, b] of BIT_PAIRS) {
    const av = BigInt(a);
    const bv = BigInt(b);
    add(valueCase(`${t} and ${a},${b}`, bin(a, b, t, "and"), t, decode(t, av & bv)));
    add(valueCase(`${t} or ${a},${b}`, bin(a, b, t, "or"), t, decode(t, av | bv)));
    add(valueCase(`${t} xor ${a},${b}`, bin(a, b, t, "xor"), t, decode(t, av ^ bv)));
  }

  interface ShiftCase {
    type: IntType;
    op: "shl" | "shr";
    value: string;
    count: string;
    expected: string;
  }
  const SHIFTS: ShiftCase[] = [
    { type: "u8", op: "shl", value: "1", count: "7", expected: "128" },
    { type: "u8", op: "shr", value: "200", count: "1", expected: "100" },
    { type: "u16", op: "shl", value: "1", count: "15", expected: "32768" },
    { type: "u16", op: "shr", value: "65535", count: "4", expected: "4095" },
    { type: "u32", op: "shl", value: "1", count: "31", expected: "2147483648" },
    { type: "u32", op: "shr", value: "4294967295", count: "8", expected: "16777215" },
    { type: "u64", op: "shl", value: "1", count: "63", expected: "9223372036854775808" },
    { type: "u64", op: "shr", value: "18446744073709551615", count: "1", expected: "9223372036854775807" },
    { type: "i8", op: "shl", value: "1", count: "6", expected: "64" },
    { type: "i8", op: "shr", value: "-128", count: "1", expected: "-64" },
    { type: "i16", op: "shl", value: "1", count: "14", expected: "16384" },
    { type: "i16", op: "shr", value: "-32768", count: "4", expected: "-2048" },
    { type: "i32", op: "shl", value: "1", count: "30", expected: "1073741824" },
    { type: "i32", op: "shr", value: "-2147483648", count: "8", expected: "-8388608" },
    { type: "i64", op: "shl", value: "1", count: "62", expected: "4611686018427387904" },
    { type: "i64", op: "shr", value: "-9223372036854775808", count: "1", expected: "-4611686018427387904" },
    { type: "u8", op: "shl", value: "0", count: "7", expected: "0" },
    { type: "i64", op: "shl", value: "-1", count: "1", expected: "-2" },
  ];
  for (const s of SHIFTS) {
    add(valueCase(`${s.type} ${s.op} ${s.value} by ${s.count}`, bin(s.value, s.count, s.type, s.op), s.type, BigInt(s.expected)));
  }

  const SHL_OVERFLOW: [IntType, string, string][] = [
    ["u8", "128", "1"],
    ["u16", "32768", "1"],
    ["u32", "2147483648", "1"],
    ["u64", "9223372036854775808", "1"],
    ["i8", "64", "1"],
    ["i16", "16384", "1"],
    ["i32", "1073741824", "1"],
    ["i64", "4611686018427387904", "1"],
  ];
  for (const [t, v, n] of SHL_OVERFLOW) {
    add(trapCase(`${t} shl ${v} by ${n} overflow`, `${v}:${t}, ${n}:${t} >> shl >> v`, TRAP.OVERFLOW));
  }
  for (const t of TYPES) {
    const width = Number(t.slice(1));
    for (const op of ["shl", "shr"]) {
      add(trapCase(`${t} ${op} by ${width} (shift count at width)`, `1:${t}, ${width}:${t} >> ${op} >> v`, TRAP.SHIFT));
    }
  }
  add(trapCase("u8 shl by 200 (shift count past width)", `1:u8, 200:u8 >> shl >> v`, TRAP.SHIFT));

  // --- explicit conversions ----------------------------------------------------
  const WIDEN: [IntType, string, string, string][] = [
    ["u8", "200", "zext", "u16"],
    ["u8", "255", "zext", "u32"],
    ["u8", "255", "zext", "u64"],
    ["u16", "65535", "zext", "u32"],
    ["u32", "4294967295", "zext", "u64"],
    ["u8", "200", "zext", "i16"],
    ["i8", "-1", "sext", "i16"],
    ["i8", "-128", "sext", "i32"],
    ["i16", "-32768", "sext", "i64"],
    ["i32", "-2147483648", "sext", "i64"],
    ["i8", "127", "sext", "i64"],
  ];
  for (const [src, v, op, dst] of WIDEN) {
    add(valueCase(`${op} ${v}:${src} -> ${dst}`, `${v}:${src} >> ${op} ${dst} >> v`, dst as IntType, BigInt(v)));
  }
  const TRUNC_OK: [IntType, string, IntType][] = [
    ["u16", "200", "u8"],
    ["u64", "255", "u8"],
    ["u64", "4294967295", "u32"],
    ["i16", "-100", "i8"],
    ["i64", "-128", "i8"],
    ["i32", "100", "i8"],
    ["u32", "2147483647", "i32"],
    ["u8", "127", "i8"],
    ["i8", "100", "u8"],
    ["i64", "0", "u64"],
    ["u64", "9223372036854775807", "i64"],
  ];
  for (const [src, v, dst] of TRUNC_OK) {
    add(valueCase(`trunc! ${v}:${src} -> ${dst}`, `${v}:${src} >> trunc! ${dst} >> v`, dst, BigInt(v)));
  }
  const TRUNC_RANGE: [IntType, string, IntType][] = [
    ["u16", "300", "u8"],
    ["u16", "65535", "u8"],
    ["u64", "4294967296", "u32"],
    ["i64", "-129", "i8"],
    ["i16", "32767", "i8"],
    ["u8", "128", "i8"],
    ["i8", "-1", "u8"],
    ["i64", "-1", "u64"],
    ["u64", "9223372036854775808", "i64"],
    ["u32", "2147483648", "i32"],
    ["i32", "-1", "u32"],
  ];
  for (const [src, v, dst] of TRUNC_RANGE) {
    add(trapCase(`trunc! ${v}:${src} -> ${dst} out of range`, `${v}:${src} >> trunc! ${dst} >> v`, TRAP.CONVERT));
  }

  // --- regions, calls, fork, reenter, effects ---------------------------------
  add(
    valueCase(
      "region call chain of three",
      `[[start]]
[[region inc : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
[[region twice : (n:u64) -> (m:u64) !none]]
  n >> inc >> a
  a >> inc >> m
[[end]]
[[region four : (n:u64) -> (m:u64) !none]]
  n >> twice >> a
  a >> twice >> m
[[end]]
0:u64 >> four >> v`,
      "u64",
      4n,
    ),
  );
  add(
    valueCase(
      "u16 parameters and result through a region call",
      `[[start]]
[[region bump : (n:u16, step:u16) -> (m:u16) !none]]
  n, step >> add! >> m
[[end]]
60000:u16, 5000:u16 >> bump >> v`,
      "u16",
      65000n,
    ),
  );
  add(
    trapCase(
      "overflow inside a called region traps",
      `[[start]]
[[region bump : (n:u64) -> (m:u64) !none]]
  n, 1:u64 >> add! >> m
[[end]]
18446744073709551615:u64 >> bump >> v`,
      TRAP.OVERFLOW,
    ),
  );
  add(
    valueCase(
      "region result feeds a fork (true arm)",
      `[[start]]
[[region same : (n:u64) -> (m:u64) !none]]
  n >> m
[[end]]
5:u64 >> same >> c
c, 5:u64 >> eq >> yes
yes >> fork >> take, skip
[[take]]
  7:u64 >> v
[[end]]
[[skip]]
  9:u64 >> v
[[end]]`,
      "u64",
      7n,
    ),
  );
  add(
    valueCase(
      "fork takes the false arm",
      `[[start]]
1:u64, 2:u64 >> eq >> yes
yes >> fork >> take, skip
[[take]]
  10:u64 >> v
[[end]]
[[skip]]
  20:u64 >> v
[[end]]`,
      "u64",
      20n,
    ),
  );
  add(
    valueCase(
      "fork inside a region with a nested fork",
      `[[start]]
[[region classify : (v:u64) -> (r:u64) !none]]
  v, 10:u64 >> lt >> small
  small >> fork >> low, high
  [[low]]
    v, 5:u64 >> lt >> tiny
    tiny >> fork >> tinyArm, smallArm
    [[tinyArm]]
      1:u64 >> r
    [[end]]
    [[smallArm]]
      2:u64 >> r
    [[end]]
  [[end]]
  [[high]]
    3:u64 >> r
  [[end]]
[[end]]
3:u64 >> classify >> v`,
      "u64",
      1n,
    ),
  );
  add(
    valueCase(
      "fork junction name bound by both arms",
      `[[start]]
0:u64, 1:u64 >> lt >> yes
yes >> fork >> a, b
[[a]]
  5:u64 >> x
[[end]]
[[b]]
  6:u64 >> x
[[end]]
x >> bind >> v`,
      "u64",
      5n,
    ),
  );
  add(
    valueCase(
      "reenter loop sums 1..10",
      `[[start]]
[[region sumto : (i:u64, acc:u64) -> (total:u64) !none]]
  i, 11:u64 >> lt >> more
  more >> fork >> step, stop
  [[step]]
    acc, i >> add! >> acc2
    i, 1:u64 >> add! >> i2
    i2, acc2 >> reenter sumto
  [[end]]
  [[stop]]
    acc >> total
  [[end]]
[[end]]
1:u64, 0:u64 >> sumto >> v`,
      "u64",
      55n,
    ),
  );
  add(
    valueCase(
      "reenter loop 100000 iterations (constant stack)",
      `[[start]]
[[region count : (i:u64) -> (n:u64) !none]]
  i, 100000:u64 >> lt >> more
  more >> fork >> step, stop
  [[step]]
    i, 1:u64 >> add! >> i2
    i2 >> reenter count
  [[end]]
  [[stop]]
    i >> n
  [[end]]
[[end]]
0:u64 >> count >> v`,
      "u64",
      100000n,
    ),
  );
  add(
    valueCase(
      "reenter loop over u8",
      `[[start]]
[[region count8 : (n:u8) -> (r:u8) !none]]
  n, 255:u8 >> lt >> more
  more >> fork >> step, stop
  [[step]]
    n, 1:u8 >> add! >> n2
    n2 >> reenter count8
  [[end]]
  [[stop]]
    n >> r
  [[end]]
[[end]]
0:u8 >> count8 >> v`,
      "u8",
      255n,
    ),
  );
  add(
    valueCase(
      "i32 loop through reenter (10 x +3 = 30)",
      `[[start]]
[[region climb : (n:i32, acc:i32) -> (out:i32) !none]]
  acc, 3:i32 >> add! >> acc2
  n, 1:i32 >> add! >> n2
  n2, 10:i32 >> lt >> more
  more >> fork >> loop, done
  [[loop]]
    n2, acc2 >> reenter climb
  [[end]]
  [[done]]
    acc2 >> out
  [[end]]
[[end]]
0:i32, 0:i32 >> climb >> v`,
      "i32",
      30n,
    ),
  );
  add(
    valueCase(
      "!io region may call another !io region",
      `[[start]]
[[effects io]]
[[region inner : (n:u64) -> (m:u64) !io]]
  n, 1:u64 >> add! >> m
[[end]]
[[region outer : (n:u64) -> (m:u64) !io]]
  n >> inner >> m
[[end]]
41:u64 >> outer >> v`,
      "u64",
      42n,
    ),
  );
  add(
    valueCase(
      "bind passes a value through",
      `[[start]]
42:u64 >> bind >> v`,
      "u64",
      42n,
    ),
  );

  // --- status / exit surface ---------------------------------------------------
  add(statusCase("status true -> exit 0 (success)", "1:u64, 1:u64 >> eq >> v", true));
  add(statusCase("status false -> exit 1 (failure)", "1:u64, 2:u64 >> eq >> v", false));
  add(
    valueCase(
      "u64 literal passes through bind and is biased above 1000",
      `[[start]]
1042:u64 >> bind >> v`,
      "u64",
      1042n,
    ),
  );
  // A u8 value can only reach the ordinary band after an explicit widening.
  add(
    valueCase(
      "u8 value widened to u64 before exit",
      `[[start]]
42:u8 >> bind >> v`,
      "u8",
      42n,
    ),
  );

  // --- stage C: memory bounds, error 74 ---------------------------------------
  // A buffer's length is static, so the same case runs in the raw profile and
  // the Linux cross-check: a non-constant index past COUNT is 74 before any
  // access, in both.
  add(
    trapCase(
      "buffer index past COUNT traps with 74 (bounds)",
      `[[start]]
[[effects io, memory]]
[[buffer scratch : u8, 4:u64]]
9:u64 >> bind >> i
scratch, i >> read >> v`,
      TRAP.BOUNDS,
    ),
  );
  add(
    trapCase(
      "buffer write past COUNT traps with 74 (bounds)",
      `[[start]]
[[effects io, memory]]
[[buffer scratch : u16, 2:u64]]
5:u64 >> bind >> i
scratch, i, 1:u16 >> write`,
      TRAP.BOUNDS,
    ),
  );

  return cases;
}
