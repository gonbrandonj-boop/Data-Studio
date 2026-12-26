// The design sample (src/features/design) shows the stylesheet's own tokens: a name that the stylesheet does not
// define would draw as nothing and say nothing, so every one is looked up here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { ACCENTS, LINES, MISSING, SHAPES, SIZES, SIZE_TOKENS, STATES, SURFACES, TEXTS } from "../../src/features/design/tokens.ts";
import { COMMANDS, matchCommands } from "../../src/features/commandRules.ts";

const css = readFileSync(new URL("../../src/styles/index.css", import.meta.url), "utf8");
const page = readFileSync(new URL("../../src/features/design/DesignSample.tsx", import.meta.url), "utf8");
const defined = (token: string): boolean => new RegExp(`\\n\\s+--${token}:`).test(css);

test("every token the sample shows is one the stylesheet defines", () => {
  for (const shown of [...SURFACES, ...LINES, ...TEXTS, ...ACCENTS, ...STATES, ...SHAPES]) assert.ok(defined(shown.token), `--${shown.token}`);
  for (const token of SIZE_TOKENS) assert.ok(defined(token), `--${token}`);
});

test("the sizes the sample names are the sizes the tokens give, and none is under 12", () => {
  const px = (token: string): number => Number(new RegExp(`--${token}:\\s*([\\d.]+)px`).exec(css)?.[1]);
  assert.deepEqual(SIZE_TOKENS.map(px), [12, 12.5, 13, 13.5]);
  const named = SIZES.map((s) => Number(s.px));
  for (const size of SIZE_TOKENS.map(px)) assert.ok(named.includes(size), `${size} px is in the sample's list`);
  assert.ok(Math.min(...named) >= 12);
});

test("each kind of token has its group on the page, and each group names nothing twice", () => {
  for (const group of ["SURFACES", "LINES", "TEXTS", "ACCENTS", "STATES", "SHAPES", "SIZES", "MISSING"]) assert.match(page, new RegExp(`\\{${group}\\.map\\(`), group);
  const all = [...SURFACES, ...LINES, ...TEXTS, ...ACCENTS, ...STATES, ...SHAPES].map((s) => s.token);
  assert.equal(new Set(all).size, all.length);
  assert.equal(new Set(MISSING).size, MISSING.length);
});

test("the sample is opened by a command, found by what it would be called", () => {
  for (const typed of ["design", "tokens", "components", "colours"]) assert.ok(matchCommands(typed, COMMANDS).some((c) => c.id === "view.design"), typed);
  assert.match(readFileSync(new URL("../../src/features/commands.ts", import.meta.url), "utf8"), /"view\.design": \(\) => useApp\.getState\(\)\.openScreen\("design", "Design sample"\)/);
  assert.match(readFileSync(new URL("../../src/App.tsx", import.meta.url), "utf8"), /case "design":\s*return \(\s*<Suspense fallback=\{<Loading \/>\}>\s*<DesignSample \/>/);
});
