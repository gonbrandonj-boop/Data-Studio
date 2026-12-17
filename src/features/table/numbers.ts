// Number checks for typed cells. Pure: no imports, no React.
// shortcut: long/ulong are syntax-checked only (JS numbers lose precision past 2^53), upgrade with BigInt when needed.

const LIMITS: Record<string, { min: number; max: number; integer: boolean }> = {
  byte: { min: -128, max: 127, integer: true },
  ubyte: { min: 0, max: 255, integer: true },
  short: { min: -32768, max: 32767, integer: true },
  ushort: { min: 0, max: 65535, integer: true },
  int: { min: -2147483648, max: 2147483647, integer: true },
  uint: { min: 0, max: 4294967295, integer: true },
  float: { min: -3.4028234663852886e38, max: 3.4028234663852886e38, integer: false },
  double: { min: -Number.MAX_VALUE, max: Number.MAX_VALUE, integer: false },
};

const HEX_BODY = /^0x([+-]?[0-9a-f]+)$/i;
const DEC_BODY = /^[+-]?\d+$/;
const DEC_NUM = /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i;

/** Rust's `parse_int` (tables/cells.rs): trim, drop every `_`, one leading sign, then `0x` hex or decimal digits that may
 *  carry a sign of their own (`--5` is 5, `-0x10` is -16). null where Rust refuses (or past i128). */
export function parseInteger(text: string): number | null {
  const t = text.trim().replaceAll("_", "");
  const neg = t.startsWith("-");
  const body = neg || t.startsWith("+") ? t.slice(1) : t;
  let magnitude: number;
  const hex = HEX_BODY.exec(body);
  if (hex) {
    const digits = hex[1] as string;
    magnitude = (digits.startsWith("-") ? -1 : 1) * parseInt(digits.replace(/^[+-]/, ""), 16);
  } else if (DEC_BODY.test(body)) magnitude = Number(body);
  else return null;
  if (Math.abs(magnitude) >= 2 ** 127) return null;
  return neg ? -magnitude : magnitude;
}

export function rangeOf(ty: string): { min: number; max: number; integer: boolean } | null {
  return Object.hasOwn(LIMITS, ty) ? (LIMITS[ty] as { min: number; max: number; integer: boolean }) : null;
}

/** null when the text is an acceptable value for the type, else the reason. */
export function checkNumber(ty: string, text: string): string | null {
  const range = rangeOf(ty);
  const integer = range ? range.integer : ty === "long" || ty === "ulong";
  if (!range && !integer) return null;
  let n: number;
  if (integer) {
    const parsed = parseInteger(text);
    if (parsed === null) return "must be a whole number";
    n = parsed;
  } else if (DEC_NUM.test(text.trim())) n = Number(text.trim());
  else return "is not a number";
  if (range && (n < range.min || n > range.max)) return `must be ${range.min} to ${range.max}`;
  return null;
}
