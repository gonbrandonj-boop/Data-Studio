// The Clients list's colour tags, groups and filter (docs/REDESIGN.md C5; src/components/clientsRules.ts).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  NO_CLIENTS,
  TAGS,
  TAG_LABEL,
  clientMatches,
  clientsFromKept,
  clientsToKeep,
  group,
  groupOf,
  groupsOf,
  move,
  moveWhy,
  ordered,
  pin,
  rowTitle,
  step,
  tag,
  tagOf,
  type ClientsKept,
} from "../../src/components/clientsRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const OPEN = ["a", "b", "c", "d", "e"];
const shown = (k: ClientsKept) => ordered(k, OPEN.map((identity) => ({ identity }))).map((c) => c.identity).join("");

test("a tag is one of five named colours, given and taken away, and each has a name of its own", () => {
  assert.equal(new Set(TAGS.map((t) => TAG_LABEL[t])).size, TAGS.length);
  let k = tag(NO_CLIENTS, "a", "green");
  assert.equal(tagOf(k, "a"), "green");
  assert.equal(tagOf(k, "b"), null);
  assert.equal(tag(k, "a", "green"), k, "the tag it has: nothing changes");
  k = tag(k, "a", null);
  assert.deepEqual(k.tags, {});
  assert.match(rowTitle("EP5", "C:\\EP5\\data.sah", "Episode 5", { unsaved: 0, warnings: [], writing: false }, false, { tag: "red", group: "Live" }), /Group: Live\nTag: Red/, "said in words, never by the colour alone");
});

test("a group is a name: the same name in other letters is the same group, and an empty name takes the client out", () => {
  let k = group(NO_CLIENTS, "a", "  Test   servers ");
  assert.equal(groupOf(k, "a"), "Test servers");
  k = group(k, "b", "test SERVERS");
  assert.equal(groupOf(k, "b"), "Test servers", "under the name it was first given");
  k = group(k, "c", "Archive");
  assert.deepEqual(groupsOf(k, OPEN), ["Archive", "Test servers"], "by name");
  k = group(k, "a", "   ");
  assert.equal(groupOf(k, "a"), null);
  assert.deepEqual(groupsOf(k, ["a"]), [], "only the groups of the clients open");
});

test("the list shows the pinned clients, then those in no group, then each group by its name", () => {
  let k = group(group(group(NO_CLIENTS, "a", "Zeta"), "c", "Alpha"), "d", "Zeta");
  assert.equal(shown(k), "becad");
  k = pin(k, "d", true);
  assert.equal(shown(k), "dbeca", "a pinned client stands at the top and keeps its group");
  assert.deepEqual(groupsOf(k, OPEN), ["Alpha", "Zeta"]);
  assert.equal(shown(pin(k, "d", false)), "becad", "unpinned, it is back in its group");
});

test("a client is moved by hand inside its group only, and the reason says what to do", () => {
  const k = group(group(group(NO_CLIENTS, "a", "Live"), "b", "Live"), "c", "Test");
  assert.equal(moveWhy(k, "a", "b"), null);
  assert.match(moveWhy(k, "a", "c") ?? "", /another group/);
  assert.match(moveWhy(k, "d", "a") ?? "", /another group/, "one in no group does not go into a group by a drag");
  assert.equal(moveWhy(k, "d", "e"), null);
  const list = ordered(k, OPEN.map((identity) => ({ identity }))).map((c) => c.identity);
  assert.deepEqual(list, ["d", "e", "a", "b", "c"]);
  assert.equal(move(k, list, "a", "c", false), k, "a refused move changes nothing");
  assert.equal(shown(step(k, list, "b", -1)), "debac");
  assert.equal(step(k, list, "a", -1), k, "the first of its group stays: the one above is of another");
  assert.equal(step(k, list, "c", 1), k);
});

// Found in review 2026-12-24.
test("a group's only client gives it new capitals; one of several keeps the name the group has", () => {
  let k = group(NO_CLIENTS, "a", "pvp");
  k = group(k, "a", "PvP");
  assert.equal(groupOf(k, "a"), "PvP");
  k = group(k, "b", "pvp");
  assert.equal(groupOf(k, "b"), "PvP", "the second joins the group under its name");
  assert.equal(groupOf(group(k, "a", "PVP"), "a"), "PvP", "while another stands in it, the group's name stays");
});

test("with the list narrowed, a client moves past its next neighbour that is seen", () => {
  const all = ["a", "b", "c", "d"];
  const order = (x: typeof NO_CLIENTS) => ordered(x, all.map((identity) => ({ identity }))).map((c) => c.identity).join("");
  // b is not on screen: a goes below c, the next one that is, and the move shows.
  assert.equal(order(step(NO_CLIENTS, all, "a", 1, ["a", "c", "d"])), "bcad");
  assert.equal(order(step(NO_CLIENTS, all, "d", -1, ["a", "d"])), "dabc");
  assert.equal(step(NO_CLIENTS, all, "a", -1, ["a", "c"]), NO_CLIENTS, "the first of those seen stays");
  assert.equal(order(step(NO_CLIENTS, all, "a", 1)), "bacd", "not narrowed: one place, as before");
  const src = readFileSync(new URL("../../src/components/ClientList.tsx", import.meta.url), "utf8");
  assert.match(src, /step\(kept, shown, identity, a === "up" \? -1 : 1, among\)/);
  assert.match(src, /const query = wide \? asked\.trim\(\) : "";/, "the collapsed rail, which has no box, hides nothing by it");
  assert.match(src, /if \(open > was\) setAsked\(""\);/, "a client just opened is never missing from the list");
  assert.match(src, /onBlur=\{\(e\) => !ended\.current && onEdited\(editing, e\.currentTarget\.value, false\)\}/, "the keyboard taken elsewhere stays there");
  assert.match(src, /if \(back\) focusName\(row\.identity\);/);
  assert.match(src, /if \(e\.nativeEvent\.isComposing \|\| \(e\.key !== "Enter" && e\.key !== "Escape"\)\) return;/, "an IME's Enter ends nothing");
  assert.match(src, /if \(!\(e\.buttons & 1\)\) return void \(held\.current = null\);/, "nothing is carried without the button down");
});

test("the filter finds a client by any of its words, whatever the letters' case, and an empty one finds all", () => {
  const c = { name: "Test server", own: "data.sah", path: "D:\\Clients\\EP6 copy\\data.sah", profile: "Episodes 4 to 6", tag: "amber" as const, group: "Staging" };
  for (const q of ["", "  ", "test", "SERVER test", "ep6", "episodes 4", "amber", "staging", "copy data"]) assert.equal(clientMatches(q, c), true, q);
  assert.equal(clientMatches("ep4", { ...c, path: "D:\\Live\\data.sah" }), true, "the profile as the row's chip writes it: EP4–6");
  for (const q of ["live", "test live", "red", "episode 8"]) assert.equal(clientMatches(q, c), false, q);
  assert.equal(clientMatches("amber", { ...c, tag: null }), false);
});

test("tags and groups are kept between runs, and what an older run kept still reads", () => {
  const k = tag(group(pin(NO_CLIENTS, "a", true), "a", "Live"), "b", "violet");
  assert.deepEqual(clientsFromKept(clientsToKeep(k)), k);
  const old = clientsFromKept('{"v":1,"folded":["x"],"names":{},"pinned":[],"order":[],"auto":true}');
  assert.deepEqual([old.folded, old.auto, old.tags, old.groups], [["x"], true, {}, {}], "kept before tags and groups were");
  const bad = clientsFromKept('{"v":1,"tags":{"a":"pink","b":"blue","":"red"},"groups":{"a":"  ","b":"  Two   words ","c":7}}');
  assert.deepEqual(bad.tags, { b: "blue" }, "a colour it never wrote is no tag");
  assert.deepEqual(bad.groups, { b: "Two words" });
});

test("the list offers them: two lines of a client's menu, a heading where a group begins, a box that narrows the list", () => {
  const menu = read("src/components/ClientMenu.tsx");
  assert.match(menu, /\{ action: "group", label: facts\.group \? `Group: \$\{facts\.group\}…` : "Put in a group…" \},/);
  assert.match(menu, /\{ action: "tag", label: facts\.tag \? `Colour tag: \$\{TAG_LABEL\[facts\.tag\]\}…` : "Colour tag…" \},/);
  const list = read("src/components/ClientList.tsx");
  assert.match(list, /role="radiogroup"\s+aria-label=\{`Colour tag of \$\{name\}`\}/);
  assert.match(list, /aria-label=\{`Tag: \$\{TAG_LABEL\[tagged\]\}`\}/, "the dot on the row has its name");
  assert.match(list, /const starts = heads !== null && \(!before \|\| isPinned\(kept, before\.identity\) \|\| groupOf\(kept, before\.identity\) !== heads\);/);
  assert.match(list, /aria-label="Filter the open clients by name, path, profile, tag or group"/);
  assert.match(list, /\{listed\.length === 0 && <p role="status"/, "a filter that finds nothing says so");
  assert.match(read("src/styles/studio.css"), /\.client-tag\[data-tag=violet\] \{ background: #[0-9a-f]{6}; \}/);
});
