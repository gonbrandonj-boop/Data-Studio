// A drop place's odds, counted from whole numbers on the scale the 2011 server reads (src/features/record/dropOdds.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { oddsOf, oddsWords, rateScale } from "../../src/features/record/dropOdds.ts";
import { rateHint } from "../../src/features/record/monsterGroups.ts";

test("a place has a scale only where the server's is known: 1 to 6 in 100, 7 to 9 in 1,000,000", () => {
  for (const n of [1, 6]) assert.equal(rateScale(n, true), 100n);
  for (const n of [7, 9]) assert.equal(rateScale(n, true), 1_000_000n);
  for (const n of [0, 10, 21, 1.5, -1]) assert.equal(rateScale(n, true), null, `place ${n}`);
  assert.equal(rateScale(3, false), null, "an Episode 8 file or a list's own columns may count on another scale");
  // The same split the field's hint says.
  for (let n = 1; n <= 10; n++) assert.equal(rateScale(n, true) === null, rateHint(n) === undefined, `place ${n}`);
  assert.equal(rateHint(6), "Times in 100");
  assert.equal(rateHint(7), "Times in 1,000,000");
});

test("the share of kills is exact, and one drop takes 1 / p kills on average", () => {
  const words = (rate: string, scale: bigint) => oddsWords(oddsOf(rate, scale));
  assert.equal(words("5", 100n), "5% · 1 kill in 20");
  assert.equal(words("50", 100n), "50% · 1 kill in 2");
  assert.equal(words("3", 100n), "3% · about 1 kill in 33.3");
  assert.equal(words("1", 100n), "1% · 1 kill in 100");
  assert.equal(words("1", 1_000_000n), "0.0001% · 1 kill in 1,000,000");
  assert.equal(words("2500", 1_000_000n), "0.25% · 1 kill in 400");
  assert.equal(words("123456", 1_000_000n), "12.3456% · about 1 kill in 8.1");
  assert.equal(words("999999", 1_000_000n), "99.9999% · nearly every kill");
  assert.equal(words("99", 100n), "99% · nearly every kill");
  assert.equal(words("60", 100n), "60% · about 1 kill in 1.6");
  assert.equal(words("7", 1_000_000n), "0.0007% · about 1 kill in 142,857.1");
});

test("a rate of 0 never drops, the whole scale drops on every kill, and text that is no rate says nothing", () => {
  assert.deepEqual(oddsOf("0", 100n), { kind: "never" });
  assert.equal(oddsWords(oddsOf("0", 1_000_000n)), "Never: the rate is 0");
  assert.equal(oddsWords(oddsOf("100", 100n)), "Every kill (100%)");
  assert.equal(oddsWords(oddsOf("250", 100n)), "Every kill (the rate is above its scale)");
  for (const text of ["", "-1", "1.5", "abc", "1e3", "9".repeat(19)]) assert.equal(oddsWords(oddsOf(text, 100n)), "", text);
  assert.equal(oddsWords(oddsOf(" 5 ", 100n)), "5% · 1 kill in 20");
});

test("the monster's Drops table shows odds only on the known scale, and says what they are not", () => {
  const page = readFileSync("src/features/record/MonsterServer.tsx", "utf8");
  assert.match(page, /const scaled = !\(own \|\| from\?\.ep8\);/, "a file's own number may be on another scale");
  assert.match(page, /rateScale\(n, scaled\)/);
  assert.match(page, /how the server picks one is not known here/);
  assert.doesNotMatch(readFileSync("src/features/record/dropOdds.ts", "utf8"), /parseFloat|Number\(|toFixed/, "whole numbers only");
});
