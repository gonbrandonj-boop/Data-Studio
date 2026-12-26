// What narrows a search in Find beside its first word (src/features/findAsk.ts), the keys that move its choice, and
// the places Go back keeps (src/lib/backRules.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { SCOPE_CHIPS, SCOPE_WORD, askedFor, clientsAsked, stepTo, withClient, withScope } from "../../src/features/findAsk.ts";
import { asked } from "../../src/features/findRules.ts";
import { MOST_PLACES, remembered, samePlace, stepBack, type Place } from "../../src/lib/backRules.ts";

const plain = { exact: false, clients: [], language: null, fresh: null, unknown: [] };

test("a search without qualifiers is what its first word makes it", () => {
  assert.deepEqual(askedFor("item 1001"), { ...plain, scope: "item", text: "1001" });
  assert.deepEqual(askedFor("long sword"), { ...plain, scope: "any", text: "long sword" });
  assert.deepEqual(askedFor("> compare"), { ...plain, scope: "command", text: "compare" });
  assert.deepEqual(askedFor("text lost ring"), { ...plain, scope: "text", text: "lost ring" });
  assert.deepEqual(askedFor("tasks check"), { ...plain, scope: "task", text: "check" });
  assert.deepEqual(askedFor(""), { ...plain, scope: "any", text: "" });
  assert.deepEqual(askedFor("text"), { ...plain, scope: "any", text: "text" }, "alone it is a name like any other");
});

test("in:, lang:, is:, kind: and id: narrow a search wherever they stand, and are no part of the name", () => {
  assert.deepEqual(askedFor("wolf in:ep5"), { ...plain, scope: "any", text: "wolf", clients: ["ep5"] });
  assert.deepEqual(askedFor('in:"Shaiya EP5 (backup)" mob wolf'), { ...plain, scope: "monster", text: "wolf", clients: ["shaiya ep5 (backup)"] });
  assert.deepEqual(askedFor("in:a in:b sword").clients, ["a", "b"], "either client");
  assert.deepEqual(askedFor("text ring lang:ger"), { ...plain, scope: "text", text: "ring", language: "GER" });
  assert.deepEqual(askedFor("sword is:unsaved"), { ...plain, scope: "any", text: "sword", fresh: "unsaved" });
  assert.equal(askedFor("sword is:listed").fresh, "listed");
  assert.equal(askedFor("sword is:saved").fresh, "saved");
  assert.deepEqual(askedFor("kind:quest lost ring"), { ...plain, scope: "quest", text: "lost ring" });
  assert.deepEqual(askedFor("kind:item id:1001"), { ...plain, scope: "item", text: "1001", exact: true });
  assert.deepEqual(askedFor("id:1:2"), { ...plain, scope: "any", text: "1:2", exact: true });
  assert.equal(askedFor("mob wolf kind:item").scope, "monster", "the first word says it when both do");
});

test("quotes ask for the name as it is written, and nothing near it", () => {
  assert.deepEqual(askedFor('"Long Sword"'), { ...plain, scope: "any", text: "Long Sword", exact: true });
  assert.deepEqual(askedFor('item "sword"'), { ...plain, scope: "item", text: "sword", exact: true });
  assert.equal(askedFor('long "sword').exact, false, "one quote is a letter of the name");
  assert.equal(askedFor('""').exact, false);
});

test("a qualifier that says nothing is said back, never passed over", () => {
  assert.deepEqual(askedFor("sword is:broken").unknown, ["is:broken"]);
  assert.deepEqual(askedFor("sword kind:sword").unknown, ["kind:sword"]);
  assert.deepEqual(askedFor("sword in:").unknown, ["in:"]);
  assert.equal(askedFor("sword is:broken").text, "sword");
  assert.deepEqual(askedFor("ratio 1:2").unknown, [], "a number with a colon is no qualifier");
  assert.equal(askedFor("ratio 1:2").text, "ratio 1:2");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /says nothing here\. What narrows a search:/);
  assert.match(find, /No open client is called/);
});

test("a chip writes the word that asks for its kind, and keeps the name and the other qualifiers", () => {
  assert.equal(withScope("wolf", "monster"), "mob wolf");
  assert.equal(withScope("mob wolf", "item"), "item wolf");
  assert.equal(withScope("item wolf in:ep5", "any"), "wolf in:ep5");
  assert.equal(withScope("> compare", "text"), "text compare");
  assert.equal(withScope("kind:quest ring", "npc"), "npc ring");
  assert.equal(withScope("", "file"), "file ");
  // Every chip's word is read back as its scope, so a chip and the keyboard say the same thing.
  for (const [scope] of SCOPE_CHIPS) assert.equal(asked(withScope("sword", scope)).scope, scope, scope);
  assert.equal(new Set(SCOPE_CHIPS.map(([s]) => s)).size, Object.keys(SCOPE_WORD).length - 1, "every scope has a chip but the monsters' skills");
});

test("a client's chip asks in that client alone, and All clients asks in every one again", () => {
  assert.equal(withClient("mob wolf", "EP5"), "mob wolf in:EP5");
  assert.equal(withClient("mob wolf in:EP5", "Shaiya EP5 (backup)"), 'mob wolf in:"Shaiya EP5 (backup)"');
  assert.equal(withClient('mob wolf in:"Shaiya EP5 (backup)"', null), "mob wolf");
  const all = [
    { id: 1, name: "Shaiya EP5 (live)", path: "D:\\games\\live\\Shaiya EP5\\data.sah" },
    { id: 2, name: "Shaiya EP5 (backup)", path: "D:\\games\\backup\\Shaiya EP5\\data.sah" },
    { id: 3, name: "EP8", path: "E:\\ep8\\data.sah" },
  ];
  // Two clients named alike are told apart by what tells their names apart, or by their paths.
  assert.deepEqual(clientsAsked(askedFor(withClient("wolf", "Shaiya EP5 (backup)")), all).map((c) => c.id), [2]);
  assert.deepEqual(clientsAsked(askedFor("wolf in:ep5"), all).map((c) => c.id), [1, 2]);
  assert.deepEqual(clientsAsked(askedFor("wolf in:e:\\ep8"), all).map((c) => c.id), [3]);
  assert.deepEqual(clientsAsked(askedFor("wolf in:nowhere"), all), []);
  assert.equal(clientsAsked(askedFor("wolf"), all).length, 3);
});

test("the keys move the choice by a row, a page or to an end, and stop at the ends", () => {
  assert.equal(stepTo(0, 30, "ArrowDown"), 1);
  assert.equal(stepTo(0, 30, "ArrowUp"), 0);
  assert.equal(stepTo(29, 30, "ArrowDown"), 29);
  assert.equal(stepTo(3, 30, "PageDown"), 11);
  assert.equal(stepTo(25, 30, "PageDown"), 29);
  assert.equal(stepTo(3, 30, "PageUp"), 0);
  assert.equal(stepTo(12, 30, "Home"), 0);
  assert.equal(stepTo(12, 30, "End"), 29);
  assert.equal(stepTo(-1, 30, "ArrowDown"), 0, "from no choice");
  assert.equal(stepTo(0, 0, "ArrowDown"), -1, "nothing to choose");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /const ends = \(e\.key === "Home" \|\| e\.key === "End"\) && e\.ctrlKey;/, "alone they move in the box");
  assert.match(find, /if \(e\.altKey\) also\(row, "uses"\);\s+else if \(e\.ctrlKey\) also\(row, "compare"\);\s+else choose\(row\);/);
  assert.match(find, /return retype\(withScope\(query, next\[0\]\)\);/, "Tab goes through what is looked for");
});

test("Find says how what it shows stands, and never shows a text of tables as they were", () => {
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /fresh: stands === "unsaved" \|\| stands === "listed" \? stands : undefined/);
  assert.match(more, /if \(!r\.answer\.found \|\| !isCurrent\(r\.answer\.indexed\)\) \{\s+reading = true;\s+continue;/, "a late index answers nothing");
  assert.match(more, /if \(read\) await Promise\.all\(clients\.map\(\(a\) => ensureIndexed\(\[a\.id\]\)/);
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /if \(!kept\.reading \|\| scope !== "text" \|\| !live\) return;/, "a search of names starts no reading of every table");
  assert.match(find, /r\.fresh === "unsaved" \? "unsaved" : "change list"/);
  const graph = readFileSync("src/lib/legacy/graph.ts", "utf8");
  assert.match(graph, /export const isCurrent = \(i: Indexed\): boolean => i\.built !== null && !i\.stale;/);
  assert.match(graph, /now\.filter\(\(i\) => !isCurrent\(i\)\)/, "only what is missing or late is read again");
});

const place = (tab: string, key?: number): Place => ({ tab, title: tab, ...(key === undefined ? {} : { tableId: 1, focus: { path: ["items"], key, row: key } }) });

test("Go back keeps where the user was, once each, and passes over what was closed since", () => {
  assert.ok(samePlace(place("a", 1), place("a", 1)) && !samePlace(place("a", 1), place("a", 2)) && !samePlace(place("a"), place("b")));
  let past: Place[] = [];
  past = remembered(past, place("a", 1));
  past = remembered(past, place("a", 1));
  assert.equal(past.length, 1, "the place on top is not added twice");
  past = remembered(past, place("a", 2));
  past = remembered(past, place("b"));
  const back = stepBack(past, (tab) => tab !== "b");
  assert.deepEqual([back.to, back.past.length, back.gone], [place("a", 2), 1, ["b"]], "b was closed: said, and the place before it is gone to");
  assert.deepEqual(stepBack([], () => true), { to: null, past: [], gone: [] });
  assert.deepEqual(stepBack([place("x")], () => false), { to: null, past: [], gone: ["x"] });
  let many: Place[] = [];
  for (let i = 0; i < MOST_PLACES + 10; i++) many = remembered(many, place("t", i));
  assert.equal(many.length, MOST_PLACES);
  assert.equal(many[0]!.focus!.key, 10, "the oldest are dropped");
  // A jump is remembered where it is made, and going back writes nothing.
  const layer = readFileSync("src/components/FindLayer.tsx", "utf8");
  assert.match(layer, /await jump\(open\);/);
  const back2 = readFileSync("src/lib/back.ts", "utf8");
  assert.doesNotMatch(back2, /invoke\(|localStorage|tableSet|api\./, "only what is shown changes");
  assert.match(back2, /const moved = asks !== before \|\| useApp\.getState\(\)\.activeTab !== from\?\.tab;/);
});
