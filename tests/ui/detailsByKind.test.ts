// Details is shown or hidden for each kind of document by itself, and a named layout keeps where Details stands
// (docs/REDESIGN.md C6 and C2; src/features/drawer/rules.ts, src/components/layouts.ts).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { chosen, choiceOf, detailsKindOf, drawerFromKept, drawerToKeep, isOpen, type DrawerState } from "../../src/features/drawer/rules.ts";
import { detailsToKeep, layoutsFromKept, layoutsToKeep, placingLaid, PRESETS, type NamedLayout } from "../../src/components/layouts.ts";
import type { Placing } from "../../src/features/drawer/place.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const PLAIN: DrawerState = { open: null, tab: "properties" };

test("Details stands beside a client's files and beside a table; no other tab has a kind for it", () => {
  assert.equal(detailsKindOf({ kind: "archive" }), "client");
  assert.equal(detailsKindOf({ kind: "table", tableId: 4 }), "table");
  assert.equal(detailsKindOf({ kind: "table" }), null, "a table that is not read yet");
  for (const kind of ["dashboard", "asset", "settings", "scene"]) assert.equal(detailsKindOf({ kind }), null, kind);
  assert.equal(detailsKindOf(undefined), null);
});

test("hiding Details beside a table leaves it beside a client's files, and the other way round", () => {
  const hidden = chosen(PLAIN, "table", false);
  assert.equal(isOpen(hidden, "table"), false);
  assert.equal(isOpen(hidden, "client"), true, "as it was before the choice");
  const shown = chosen(PLAIN, "table", true);
  assert.equal(isOpen(shown, "table"), true);
  const both = chosen(shown, "client", false);
  assert.deepEqual([isOpen(both, "table"), isOpen(both, "client")], [true, false]);
  assert.deepEqual([choiceOf(both, "table"), choiceOf(both, "client"), choiceOf(PLAIN, "table")], [true, false, null]);
  assert.equal(isOpen(both, "none"), false, "a tab Details says nothing of shows none, whatever was chosen");
});

test("what an older run chose holds for a kind until that kind gets a choice of its own", () => {
  const old: DrawerState = { open: false, tab: "changes" };
  assert.deepEqual([isOpen(old, "table"), isOpen(old, "client")], [false, false]);
  const next = chosen(old, "table", true);
  assert.deepEqual([isOpen(next, "table"), isOpen(next, "client")], [true, false], "the client's files stay as they were left");
  assert.equal(next.tab, "changes", "the tab is one for all");
  // With neither kind in front the choice is for the kinds that have none of their own; no kind's own is lost.
  const all = chosen(next, null, true);
  assert.deepEqual([all.open, all.by], [true, { table: true }]);
  assert.equal(isOpen(all, "client"), true);
});

test("each kind's choice is kept between runs, and a value never written is no choice", () => {
  const both = chosen(chosen(PLAIN, "table", true), "client", false);
  assert.deepEqual(drawerFromKept(drawerToKeep(both)), both);
  assert.deepEqual(drawerFromKept(drawerToKeep(PLAIN)), PLAIN, "no kinds, no part for them");
  assert.deepEqual(drawerFromKept('{"v":1,"open":true,"tab":"changes"}'), { open: true, tab: "changes" }, "kept before the kinds were");
  assert.deepEqual(drawerFromKept('{"v":1,"open":null,"tab":"problems","by":{"table":"yes","client":false,"map":true}}'), { open: null, tab: "problems", by: { client: false } });
  assert.deepEqual(drawerFromKept('{"v":1,"open":null,"tab":"problems","by":[true]}'), { open: null, tab: "problems" });
});

test("a named layout keeps Details as it is for the document in front: hidden, or its tab and its place", () => {
  assert.deepEqual(detailsToKeep(false, "properties", "left"), { details: "hidden" }, "a hidden panel has no place to keep");
  assert.deepEqual(detailsToKeep(true, "changes", "below"), { details: "changes", place: "below" });
  assert.deepEqual(detailsToKeep(true, "problems", "float"), { place: "float" }, "a tab a layout cannot name: its place is kept, shown or hidden is left as found");
  assert.deepEqual(detailsToKeep(null, "properties", "right"), {}, "the document in front has no Details: nothing to keep");
  // Found in review 2026-12-24: a panel folded to its strip stayed a strip under a layout that shows Details.
  const strip: Placing = { place: "right", folded: true, box: { x: 1, y: 2, w: 400, h: 300 } };
  assert.deepEqual(placingLaid({ details: "properties" }, strip), { ...strip, folded: false }, "a preset names no place: unfolded where it stands");
  assert.deepEqual(placingLaid({ details: "changes", place: "below" }, strip), { ...strip, place: "below", folded: false });
  assert.deepEqual(placingLaid({ place: "left" }, strip), { ...strip, place: "left", folded: false });
  assert.equal(placingLaid({ details: "hidden" }, strip), strip, "hidden: where it stands is the user's");
  assert.equal(placingLaid({}, strip), strip, "a layout that says nothing of Details");
  for (const p of PRESETS) if (p.details && p.details !== "hidden") assert.equal(placingLaid(p, strip).folded, false, p.name);
  const a: NamedLayout = { name: "Left desk", shape: "one", split: 0.5, down: 0.5, details: "properties", place: "left" };
  assert.deepEqual(layoutsFromKept(layoutsToKeep([a])), [a]);
  const read = (more: object) => layoutsFromKept(JSON.stringify({ version: 1, layouts: [{ name: "L", shape: "one", ...more }] }))[0];
  assert.deepEqual(read({ details: "properties" }), { name: "L", shape: "one", split: 0.5, down: 0.5, details: "properties" }, "kept before Details had places");
  assert.equal(read({ details: "changes", place: "up" }).place, undefined, "a place never written is none, and the layout stays");
  assert.equal(read({ details: "hidden", place: "left" }).place, undefined);
  assert.equal(read({ place: "left" }).place, "left", "a place alone: the panel showed a tab a layout cannot name");
});

test("the store, the layouts dialog and a layout laid over the tabs use them", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /chosen\(s\.drawer, detailsKindOf\(s\.tabs\.find\(\(t\) => t\.key === s\.activeTab\)\), open\)/);
  // Seen in the window 2026-12-24: the toggle handed the whole state back, and a kind's new choice was undone by the old ones.
  assert.match(store, /setDrawer: \(\{ open, tab \}\) =>/, "nothing but shown-or-hidden and the tab is taken from a caller");
  assert.match(store, /return \{ drawer: tab \? \{ \.\.\.base, tab \} : base \};/);
  assert.doesNotMatch(read("src/features/commands.ts"), /setDrawer\(\{ \.\.\.s\.drawer/);
  assert.match(store, /named\.details === "hidden" \? \{ open: false, tab: s\.drawer\.tab \} : \{ open: true, tab: named\.details \}/, "a layout's Details holds beside every kind");
  assert.match(store, /placing: placingLaid\(named, s\.placing\),/);
  // What is on screen is kept, chosen or as the studio starts it: Details moved and never shown or hidden by hand keeps its place.
  assert.match(read("src/components/LayoutsDialog.tsx"), /detailsToKeep\(kind \? isOpen\(drawer, kind\) : null, drawer\.tab, useApp\.getState\(\)\.placing\.place\)/);
});
