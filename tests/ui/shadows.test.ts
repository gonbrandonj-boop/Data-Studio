// A component writes no shadow of its own (docs/REDESIGN.md B5): what floats names the studio's one float shadow,
// and a shadow written in a component is a line (a ring, an edge, a mark) in a colour of the theme.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const ROOT = new URL("../../src/", import.meta.url);
/** The world editor keeps the look it was approved with (docs/REDESIGN.md, the boundary). */
const NOT_OURS = ["features/servermap", "features/workspace"];

function components(dir = ""): string[] {
  return readdirSync(new URL(dir, ROOT), { withFileTypes: true }).flatMap((e) => {
    const at = dir ? join(dir, e.name).replaceAll("\\", "/") : e.name;
    if (NOT_OURS.some((p) => at.startsWith(p))) return [];
    return e.isDirectory() ? components(`${at}/`) : at.endsWith(".tsx") ? [at] : [];
  });
}

const read = (path: string) => readFileSync(new URL(path, ROOT), "utf8");

test("no component names a stock shadow: what floats names the studio's one", () => {
  const stock = /(?<![\w-])shadow(?:-(?:2xs|xs|sm|md|lg|xl|2xl))?(?![\w-[(])/g;
  const found = components().flatMap((file) => [...read(file).matchAll(/className=(?:"([^"]*)"|\{[^}]*\})/g)].flatMap((m) => (m[0].match(stock) ?? []).map((s) => `${file}: ${s}`)));
  assert.deepEqual(found, []);
  const floats = components().filter((file) => /(?<![\w-])float-shadow(?![\w-])/.test(read(file)));
  assert.ok(floats.length >= 16, `the menus, the pickers and the item editor name it (${floats.length})`);
  assert.match(read("styles/index.css"), /@utility float-shadow \{\s+box-shadow: var\(--shadow-float\);\s+\}/);
  assert.match(read("styles/index.css"), /--shadow-float: [^;]+;/);
});

test("a shadow a component writes out is a line, in a colour of the theme", () => {
  const written = components().flatMap((file) => [...read(file).matchAll(/shadow-\[([^\]]+)\]/g)].map((m) => ({ file, value: m[1]! })));
  assert.ok(written.length > 0);
  for (const { file, value } of written) {
    assert.doesNotMatch(value, /#[0-9a-fA-F]{3,8}|rgba?\(|hsla?\(/, `${file}: ${value} writes a colour of its own`);
    assert.match(value, /var\(--/, `${file}: ${value} names no colour of the theme`);
  }
  // The one that is cast: the head of a table over its rows, in the theme's own edge shadow.
  // A comma inside a colour's brackets divides nothing.
  const parts = (value: string) => {
    const out = [""];
    let depth = 0;
    for (const ch of value) {
      if (ch === "(") depth++;
      if (ch === ")") depth--;
      if (ch === "," && depth === 0) out.push("");
      else out[out.length - 1] += ch;
    }
    return out;
  };
  const cast = written.filter(({ value }) => !parts(value).every((part) => /^inset_|^-?\d+(px)?_-?\d+(px)?_0(_|$)|^0_0_0_/.test(part)));
  assert.deepEqual(cast.map((c) => `${c.file}: ${c.value}`), ["features/table/Grid.tsx: 0_3px_7px_-5px_var(--edge-shadow)"]);
});
