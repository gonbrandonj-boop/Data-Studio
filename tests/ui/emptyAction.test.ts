import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const src = (p: string) => readFileSync(new URL(`../../src/${p}`, import.meta.url), "utf8");

// docs/REDESIGN.md, the "empty" state: a page with nothing in it holds the one step that fills it, as its main button.
test("a client's empty Server and Databases pages hold their first step as the page's one main button", () => {
  const home = src("features/legacy/LegacyHome.tsx");
  assert.match(home, /title="No server folder linked" action=\{<RootMain items=\{items\} action="choose" onRun=\{onRun\} \/>\}/);
  assert.match(home, /title="No database connections" action=\{<RootMain items=\{items\} action="add" onRun=\{onRun\} \/>\}/);
  const menus = src("features/legacy/RootMenus.tsx");
  const main = menus.slice(menus.indexOf("export function RootMain"), menus.indexOf("export function RootButtons"));
  assert.match(main, /<Button tone="primary"/);
  assert.match(main, /disabled=\{item\.why !== null\}/, "off when the page's own button is off");
  assert.match(main, /<WithReason reason=\{item\.why\}>/, "and it says why");
  assert.match(main, /onRun\(item\.action\)/, "the same action as the page's own button, not a second way to do it");
});
