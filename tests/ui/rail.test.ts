// The left side's kept word and its keys (src/components/railRules.ts): "wide" shows the Clients list beside the rail
// on a client's page and "icons" hides it; the choice is kept between runs, Ctrl+B switches it, and in Slim an entry's
// label shows beside it on hover and on keyboard focus.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isLetter, isRailKey, labelOf, railFromKept, RAIL_KEPT, tipPlace } from "../../src/components/railRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const key = (more: Partial<Parameters<typeof isRailKey>[0]> = {}) => ({ ctrlKey: true, altKey: false, shiftKey: false, metaKey: false, isComposing: false, repeat: false, key: "b", code: "KeyB", ...more });

test("the rail starts wide; only its own kept word collapses it", () => {
  assert.equal(railFromKept(null), "wide");
  assert.equal(railFromKept(""), "wide");
  assert.equal(railFromKept("icons"), "icons");
  assert.equal(railFromKept("wide"), "wide");
  assert.equal(railFromKept('{"v":1}'), "wide");
  assert.equal(RAIL_KEPT, "studio.rail");
});

test("Ctrl+B alone switches it: not the drawer's Ctrl+Alt+B, not while a text is being composed", () => {
  assert.equal(isRailKey(key()), true);
  assert.equal(isRailKey(key({ altKey: true })), false);
  assert.equal(isRailKey(key({ shiftKey: true })), false);
  assert.equal(isRailKey(key({ metaKey: true })), false);
  assert.equal(isRailKey(key({ ctrlKey: false })), false);
  assert.equal(isRailKey(key({ isComposing: true })), false);
  assert.equal(isRailKey(key({ key: "v", code: "KeyV" })), false);
  assert.equal(isRailKey(key({ repeat: true })), false, "a held key does not switch it back and forth");
  // By what the key types: on Dvorak the key in B's place types X, and Ctrl+X stays Cut.
  assert.equal(isRailKey(key({ key: "x", code: "KeyB" })), false);
  assert.equal(isRailKey(key({ key: "b", code: "KeyN" })), true);
  // A layout that types no Latin letter: by the key's place, or the shortcut would be out of reach.
  assert.equal(isRailKey(key({ key: "и", code: "KeyB" })), true);
  assert.equal(isLetter({ key: "B", code: "KeyB" }, "b"), true, "Caps Lock");
});

test("a row's label is its own words, without its shortcut's keys or the spaces around its icon", () => {
  assert.equal(labelOf({ label: undefined, texts: [" Client archive"] }), "Client archive");
  assert.equal(labelOf({ label: "Find (Ctrl+K)", texts: ["Find", "Ctrl K"] }), "Find (Ctrl+K)");
  assert.equal(labelOf({ label: undefined, texts: ["ep4copy · data.sah", ""] }), "ep4copy · data.sah");
  assert.equal(labelOf({ label: undefined, texts: ["  ", ""] }), null);
});

test("the label stands beside its row, inside the window", () => {
  assert.deepEqual(tipPlace({ top: 100, bottom: 136, right: 46 }, 680), { left: 54, top: 118 });
  // A row at the window's lower edge: the label stays whole.
  assert.deepEqual(tipPlace({ top: 660, bottom: 696, right: 46 }, 680), { left: 54, top: 664 });
  assert.deepEqual(tipPlace({ top: -10, bottom: 20, right: 46 }, 680), { left: 54, top: 16 });
});

// Direction D v31: the rail is the design's column of pages, and what Ctrl+B and its kept word switch is the Clients
// list beside it. Slim, the rail as icons alone, is a choice of its own (tests/ui/frame.test.ts).
test("the rail's wiring: the list kept, switched by the rail's Clients and by Ctrl+B; Slim's labels on hover and on focus", () => {
  const shell = read("src/components/Shell.tsx");
  const store = read("src/stores/app.ts");
  assert.match(store, /rail: railFromKept\(keptRail\(\)\),/);
  assert.match(store, /if \(s\.rail !== was\.rail\) \{\s+try \{\s+localStorage\.setItem\(RAIL_KEPT, s\.rail\);/);
  assert.match(shell, /<nav aria-label="Studio" data-rail=\{rail\}/);
  assert.match(shell, /aria-expanded=\{item\.id === "clients" \? list : undefined\}/, "the rail's Clients says whether its list is shown");
  assert.match(shell, /if \(!isRailKey\(e\) \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;\s+e\.preventDefault\(\);\s+void railGo\("clients"\);/);
  assert.match(read("src/features/commands.ts"), /"view\.sidebar": \(\) => railGo\("clients"\),/, "the command does what the key does");
  const go = read("src/components/frame/railGo.ts");
  assert.match(go, /s\.setRail\(s\.rail === "wide" \? "icons" : "wide"\)/, "on a client's page the kept word is switched");
  assert.match(shell, /aria-pressed=\{slim\}/);
  assert.match(shell, /useRailTip\(slim\)/);
  assert.match(shell, /onMouseOver=\{tip\} onFocus=\{tip\} onMouseLeave=\{hide\} onBlur=\{hide\}/);
  assert.match(shell, /role="tooltip"/);
  // Every entry keeps its words for a screen reader: in Slim they are only drawn at no size.
  const css = read("src/styles/studio.css");
  assert.match(css, /\.studio-rail\[data-slim\] :is\(\.rail-item, \.rail-tool\) \{[^}]*font-size: 0;/);
  assert.doesNotMatch(shell, /slim \? null : /, "no label is taken out of the page");
});
