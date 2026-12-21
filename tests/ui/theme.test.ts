import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { readTheme } from "../../src/lib/theme.ts";

test("dark unless light was chosen", () => {
  assert.equal(readTheme({ getItem: () => "light" }), "light");
  for (const v of [null, "", "dark", "LIGHT", "{}"]) assert.equal(readTheme({ getItem: () => v }), "dark");
});
test("storage that throws means dark", () => {
  assert.equal(readTheme({ getItem: () => { throw new Error("blocked"); } }), "dark");
});

// The real stylesheet: `@theme` holds dark, `:root.light` overrides it.
const css = readFileSync(new URL("../../src/styles/index.css", import.meta.url), "utf8");
function block(open: string): string {
  const at = css.indexOf(open);
  assert.ok(at >= 0, `${open} block is missing from index.css`);
  const start = css.indexOf("{", at) + 1;
  return css.slice(start, css.indexOf("}", start));
}
function declared(body: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const m of body.matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})\b/g)) out[m[1]!] = m[2]!;
  return out;
}
const dark = declared(block("@theme static {"));
const light = { ...dark, ...declared(block(":root.light {")) };
const tokens = (theme: "light" | "dark") => (theme === "light" ? light : dark);

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}
const need = (theme: "light" | "dark", name: string): string => {
  const v = tokens(theme)[name];
  assert.ok(v, `${theme}: --${name} is not defined in index.css`);
  return v;
};

test("text reads on every surface, in both themes", () => {
  for (const theme of ["light", "dark"] as const)
    for (const text of ["color-text-0", "color-text-1", "color-text-2", "color-text-3", "text-color-gold", "text-color-gold-strong", "color-ok", "color-warn", "color-err", "color-info"])
      for (const bg of ["color-bg-0", "color-bg-1", "color-bg-2", "color-bg-3"])
        assert.ok(contrast(need(theme, text), need(theme, bg)) >= 4.5, `${theme} ${text} on ${bg}`);
});
test("a field's edge, and the line the keyboard's ring is drawn in, stand out from every surface they are on", () => {
  // WCAG 1.4.11: 3:1 for what shows that a control is one and where the keyboard is.
  for (const theme of ["light", "dark"] as const)
    for (const line of ["color-edge", "color-gold"])
      for (const bg of ["color-bg-0", "color-bg-1", "color-bg-2"])
        assert.ok(contrast(need(theme, line), need(theme, bg)) >= 3, `${theme} ${line} on ${bg}: ${contrast(need(theme, line), need(theme, bg)).toFixed(2)}`);
  // Fields take that edge where their classes ask for line-strong, and a select keeps a ring.
  assert.match(css, /:where\(input, select, textarea, \[role="switch"\] > span\):not\(\.workspace \*\) \{\s+--color-line: var\(--color-edge\);\s+--color-line-strong: var\(--color-edge\);/);
  assert.match(css, /\nselect:focus-visible \{\s+outline: 2px solid var\(--color-gold\);/);
});
test("an icon with no name of its own is kept from a screen reader", () => {
  const sprite = readFileSync("src/features/table/IconSprite.tsx", "utf8");
  assert.match(sprite, /p\.label \? \(\{ role: "img", "aria-label": p\.label \} as const\) : \(\{ "aria-hidden": true \} as const\)/);
  assert.doesNotMatch(sprite, /role="img" aria-label=\{p\.label\}/);
});
test("gold ink reads on every gold fill, in both themes", () => {
  for (const theme of ["light", "dark"] as const)
    for (const fill of ["background-color-gold", "background-color-gold-strong"])
      assert.ok(contrast(need(theme, "color-gold-ink"), need(theme, fill)) >= 4.5, `${theme} ink on ${fill}`);
});
test("both themes define every token the table asks for", () => {
  for (const name of ["color-bg-4", "color-line", "color-line-strong", "color-gold", "color-gold-strong", "color-stage-0", "color-stage-1"])
    for (const theme of ["light", "dark"] as const) need(theme, name);
});

function sources(dir = new URL("../../src/", import.meta.url)): string[] {
  const out: string[] = [];
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === "dev") continue;
    const p = new URL(e.name + (e.isDirectory() ? "/" : ""), dir);
    if (e.isDirectory()) out.push(...sources(p));
    else if (/\.tsx?$/.test(e.name)) out.push(fileURLToPath(p));
  }
  return out;
}
test("no text is smaller than 12 px", () => {
  const small = sources().filter((f) => /text-\[(?:\d|1[01])(?:\.\d+)?px\]/.test(readFileSync(f, "utf8")));
  assert.deepEqual(small, []);
});
