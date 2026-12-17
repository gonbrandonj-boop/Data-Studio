import { test } from "node:test";
import assert from "node:assert/strict";
import { checkNumber, rangeOf } from "../../src/features/table/numbers.ts";

test("checkNumber refuses a value outside the type", () => {
  assert.equal(checkNumber("ubyte", "300"), "must be 0 to 255");
  assert.equal(checkNumber("ubyte", " 7 "), null);
  assert.equal(checkNumber("ushort", "0x10"), null);
  assert.equal(checkNumber("int", "1.5"), "must be a whole number");
  assert.equal(checkNumber("short", "abc"), "must be a whole number");
  assert.equal(checkNumber("float", "1e3"), null);
  assert.deepEqual(rangeOf("short"), { min: -32768, max: 32767, integer: true });
  assert.equal(rangeOf("ulong"), null);
});

// Rust's `parse_int` (tables/cells.rs): trim, every `_` dropped, one leading `-` or `+`, then
// `0x` hex or decimal digits, each optionally signed again (`--5` is 5, `-0x10` is -16, `0x-5` is -5).
test("checkNumber mirrors the integer syntax Rust accepts", () => {
  for (const ok of ["1_000", "-0x10", "+7", "0X1f", "1__0", "0x_10", "--5", "++5", "-+5", "+-5", "0x-5", "0x+5", "-0", " 12 "]) {
    assert.equal(checkNumber("int", ok), null, ok);
  }
  assert.equal(checkNumber("ubyte", "1_0"), null);
  assert.equal(checkNumber("ubyte", "-0"), null);
  assert.equal(checkNumber("ubyte", "--5"), null);
  assert.equal(checkNumber("ubyte", "-5"), "must be 0 to 255");
  assert.equal(checkNumber("byte", "-0x80"), null);
  assert.equal(checkNumber("byte", "-0x81"), "must be -128 to 127");
  assert.equal(checkNumber("long", "-0x10"), null);
  assert.equal(checkNumber("ulong", "1_000"), null);
});

test("checkNumber refuses what Rust refuses for integers", () => {
  const whole = "must be a whole number";
  for (const bad of ["1e3", "1.0", "5.", ".5", "", "_", "0x", "0x_", "-", "+", "- 5", "1 000", "0xg", "1,5", "abc", "0b11", "1e", "0x--5"]) {
    assert.equal(checkNumber("int", bad), whole, JSON.stringify(bad));
  }
  assert.equal(checkNumber("long", "1.0"), whole);
  assert.equal(checkNumber("ulong", "1e3"), whole);
  assert.equal(checkNumber("int", "9".repeat(60)), whole);
});

test("checkNumber keeps the float syntax", () => {
  assert.equal(checkNumber("float", "1e3"), null);
  assert.equal(checkNumber("float", ".5"), null);
  assert.equal(checkNumber("double", "5."), null);
  assert.equal(checkNumber("float", "abc"), "is not a number");
});
