// ARGUS seed compiler — the integer surface.
//
// Eight integer widths, signed and unsigned, plus bool and status. Every value
// of an integer type is held in a 64-bit slot in its *extended* form: zero
// extended when unsigned, sign extended when signed. That single invariant is
// what makes comparisons and conversions exact at every width.

export type IntType = "u8" | "u16" | "u32" | "u64" | "i8" | "i16" | "i32" | "i64";

/**
 * A device type is nominal: `device:uart` names the handle of the device
 * `uart` and nothing else. There is no conversion from an integer to it, so a
 * handle can only arrive from the loader through an entry port.
 */
export type DeviceType = `device:${string}`;
export type Type = IntType | "bool" | "status" | "unknown" | DeviceType;

export function deviceType(name: string): DeviceType {
  return `device:${name}`;
}

export function isDeviceType(t: Type | string): t is DeviceType {
  return t.startsWith("device:");
}

/** The device a nominal type names, e.g. `device:uart` -> `uart`. */
export function deviceNameOf(t: DeviceType): string {
  return t.slice("device:".length);
}

export const INT_TYPES: readonly IntType[] = [
  "u8",
  "u16",
  "u32",
  "u64",
  "i8",
  "i16",
  "i32",
  "i64",
];

export const TYPE_NAMES: readonly Type[] = [...INT_TYPES, "bool", "status"];

export function isIntType(t: Type | string): t is IntType {
  return (INT_TYPES as readonly string[]).includes(t);
}

export function isSigned(t: IntType): boolean {
  return t[0] === "i";
}

export function widthOf(t: IntType): number {
  return Number(t.slice(1));
}

/** Largest value of the type: 2^w-1 unsigned, 2^(w-1)-1 signed. */
export function maxOf(t: IntType): bigint {
  const w = BigInt(widthOf(t));
  return isSigned(t) ? (1n << (w - 1n)) - 1n : (1n << w) - 1n;
}

/** Smallest value of the type: 0 unsigned, -2^(w-1) signed. */
export function minOf(t: IntType): bigint {
  const w = BigInt(widthOf(t));
  return isSigned(t) ? -(1n << (w - 1n)) : 0n;
}

/** Does `v` fit in `t` without losing information? */
export function fitsIn(v: bigint, t: IntType): boolean {
  return v >= minOf(t) && v <= maxOf(t);
}

export const MAX_U64 = (1n << 64n) - 1n;
export const MIN_I64 = -(1n << 63n);
export const MAX_I64 = (1n << 63n) - 1n;
