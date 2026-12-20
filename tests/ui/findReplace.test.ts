// Find and replace across what a client's map places, and the repair of names the client has no file for: what is
// found, what each row would name, the edits written, and the files proposed for a missing one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { changesOf, find, lettersApart, matcherOf, nameProblem, opsOf, pathsFor, proposals, renamed, repairsOf, FILE_KINDS } from "../../src/features/servermap/replace/findReplace.ts";
import { withReplaced } from "../../src/features/servermap/library/replace.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";

const at = { position: { x: 0, y: 0, z: 0 }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } };
const list = (names: string[], rows: number[]) => ({ names, rows: rows.map((index) => ({ index, placement: at })) });
const none = list([], []);
const doc = {
  kind: "world",
  placements: [list(["House01.SMOD", "house02.smod", "wall.smod"], [0, 0, 1, 2, 7]), none, list(["tree01.smod", "TREE02.smod"], [0, 1, 1]), none, none, none, none],
  objects: [{ model: "ladder.smod", placement: at }, { model: "Ladder.SMOD", placement: at }],
  skippedObjects: [],
  effects: [{ sequence: 3 }],
  musicAssets: ["town.wav"], musicZones: [{ asset: 0 }],
  soundAssets: ["bird.wav", "house.wav"], sounds: [{ asset: 1 }, { asset: 0 }],
} as unknown as WorldDoc;
const kindOf = (id: string) => FILE_KINDS.find((k) => k.id === id)!;

test("finding is by the file a row names: a part, the whole name or a pattern, in either case", () => {
  assert.equal(matcherOf({ text: "  ", how: "part" }), null);
  const found = find(doc, { text: "HOUSE", how: "part", kind: "" });
  assert.deepEqual(found.map((f) => [f.kind.id, f.name, f.rows]), [["buildings", "House01.SMOD", [0, 1]], ["buildings", "house02.smod", [2]], ["sounds", "house.wav", [0]]]);
  // A row whose number is outside its list's names (row 4) names nothing, and is never found.
  assert.deepEqual(find(doc, { text: "smod", how: "part", kind: "buildings" }).flatMap((f) => f.rows).sort(), [0, 1, 2, 3]);
  assert.deepEqual(find(doc, { text: "tree02.SMOD", how: "whole", kind: "" }).map((f) => [f.name, f.rows]), [["TREE02.smod", [1, 2]]]);
  assert.deepEqual(find(doc, { text: "tree", how: "whole", kind: "" }), []);
  assert.deepEqual(find(doc, { text: "*0?.smod", how: "pattern", kind: "" }).map((f) => f.name), ["House01.SMOD", "house02.smod", "TREE02.smod", "tree01.smod"]);
  // The objects: two spellings of one file are one line. The effects name numbers and are not searched.
  assert.deepEqual(find(doc, { text: "ladder", how: "part", kind: "" }).map((f) => [f.kind.id, f.rows]), [["objects", [0, 1]]]);
  assert.deepEqual(find(doc, { text: "3", how: "part", kind: "" }), []);
  // A pattern's own signs are letters, not a rule: "." is a dot and "(" a bracket.
  assert.equal(matcherOf({ text: "a.b(1)", how: "pattern" })!("axb(1)"), null);
  assert.deepEqual(matcherOf({ text: "a.b(1)", how: "pattern" })!("A.B(1)"), []);
});

test("what a row would name: the part replaced, the whole name, or a pattern's stars carried over", () => {
  assert.equal(renamed("House01.SMOD", { text: "house", how: "part" }, "hut"), "hut01.SMOD");
  assert.equal(renamed("aXbxc", { text: "x", how: "part" }, "$&"), "a$&b$&c", "what is typed is letters, never a rule");
  assert.equal(renamed("House01.SMOD", { text: "house01.smod", how: "whole" }, "new.smod"), "new.smod");
  assert.equal(renamed("tree01.smod", { text: "tree*.smod", how: "pattern" }, "pine*.smod"), "pine01.smod");
  assert.equal(renamed("a_b.smod", { text: "*_*.smod", how: "pattern" }, "*-*-*.smod"), "a-b-.smod");
  assert.equal(renamed("wall.smod", { text: "house", how: "part" }, "x"), null);
  assert.equal(nameProblem("ok.smod"), null);
  assert.equal(nameProblem(""), "it would name no file");
  assert.equal(nameProblem(" a.smod"), "the name would begin or end with a space");
  assert.equal(nameProblem("a\u0001.smod"), "the name would hold a control character");
  assert.match(nameProblem("a".repeat(256))!, /longer than 255/);
});

test("the changes are shown before anything is written, and the edits change the found rows only", () => {
  const q = { text: "0", how: "part" as const, kind: "" };
  const changes = changesOf(find(doc, q), q, "_0");
  assert.deepEqual(changes.map((c) => [c.kind.id, c.from, c.to, c.rows, c.problem]), [
    ["buildings", "House01.SMOD", "House_01.SMOD", [0, 1], null],
    ["buildings", "house02.smod", "house_02.smod", [2], null],
    ["trees", "TREE02.smod", "TREE_02.smod", [1, 2], null],
    ["trees", "tree01.smod", "tree_01.smod", [0], null],
  ]);
  // A file that would keep its name is no change; one that would name nothing is shown with why, and never written.
  assert.deepEqual(changesOf(find(doc, { text: "wall.smod", how: "whole", kind: "" }), { text: "wall.smod", how: "whole" }, "WALL.SMOD"), []);
  const bad = changesOf(find(doc, { text: "wall.smod", how: "whole", kind: "" }), { text: "wall.smod", how: "whole" }, "");
  assert.equal(bad[0]!.problem, "it would name no file");
  assert.deepEqual(opsOf(doc, bad), { ops: [], rows: 0 });
  const made = opsOf(doc, changes);
  assert.equal(made.rows, 6);
  assert.deepEqual(made.ops, [
    { op: "replace", list: "place0", rows: [0, 1], from: "House01.SMOD", name: "House_01.SMOD" },
    { op: "replace", list: "place0", rows: [2], from: "house02.smod", name: "house_02.smod" },
    { op: "replace", list: "place2", rows: [1, 2], from: "TREE02.smod", name: "TREE_02.smod" },
    { op: "replace", list: "place2", rows: [0], from: "tree01.smod", name: "tree_01.smod" },
  ]);
  // Drawn over the page's document as the backend writes them: the rows name the new files, the others what they did.
  const after = made.ops.reduce((d, op) => withReplaced(d, op), doc);
  const names = (k: number) => after.placements[k]!.rows.map((r) => after.placements[k]!.names[r.index]);
  assert.deepEqual(names(0), ["House_01.SMOD", "House_01.SMOD", "house_02.smod", "wall.smod", undefined]);
  assert.deepEqual(names(2), ["tree_01.smod", "TREE_02.smod", "TREE_02.smod"]);
  // Two files swapped in one step: each edit names its own rows, so the second does not take the first's.
  const swap = [
    { kind: kindOf("trees"), from: "tree01.smod", to: "TREE02.smod", rows: [0], problem: null },
    { kind: kindOf("trees"), from: "TREE02.smod", to: "tree01.smod", rows: [1, 2], problem: null },
  ];
  const swapped = opsOf(doc, swap).ops.reduce((d, op) => withReplaced(d, op), doc);
  assert.deepEqual(swapped.placements[2]!.rows.map((r) => swapped.placements[2]!.names[r.index]), ["TREE02.smod", "tree01.smod", "tree01.smod"]);
});

test("the client's paths of a name follow its kind", () => {
  const audio = (name: string, music: boolean) => [music ? `Sound\\Back\\${name}` : `Sound\\${name}`];
  assert.deepEqual(pathsFor(kindOf("trees"), "a/b.smod", audio), ["Entity\\Tree\\a\\b.smod"]);
  assert.deepEqual(pathsFor(kindOf("objects"), "ladder.smod", audio), ["Entity\\Object\\ladder.smod"]);
  assert.deepEqual(pathsFor(kindOf("music"), "town.wav", audio), ["Sound\\Back\\town.wav"]);
  assert.deepEqual(pathsFor(kindOf("sounds"), "bird.wav", audio), ["Sound\\bird.wav"]);
});

test("a missing file's proposals are the client's files with a near name, the nearest first, and none when nothing is near", () => {
  assert.equal(lettersApart("kitten", "sitting", 5), 3);
  assert.equal(lettersApart("abc", "abc", 2), 0);
  assert.equal(lettersApart("abcdef", "uvwxyz", 2), 3, "past the most, it stops counting");
  const files = ["town\\house01.smod", "house01.vani", "house02.smod", "house11.smod", "hause01.smod", "barn.smod", "horse01.smod"];
  assert.deepEqual(proposals("house01.smod", files), [
    { name: "town\\house01.smod", why: "the same file name, in another folder" },
    { name: "house01.vani", why: "the same name, ending in .vani and not .smod" },
    { name: "house02.smod", why: "the same name with another number" },
    { name: "house11.smod", why: "the same name with another number" },
    { name: "hause01.smod", why: "one letter apart" },
  ]);
  assert.deepEqual(proposals("zzzzzz.smod", files), []);
  assert.deepEqual(proposals("ab.smod", ["ac.smod", "abc.smod"]), [], "a short name is near too many to say");
  // The file itself, in any case, is not proposed for itself.
  assert.deepEqual(proposals("Barn.SMOD", ["barn.smod"]), []);
  const repairs = repairsOf(doc, new Set(["buildings|house01.smod", "trees|tree02.smod", "sounds|bird.wav"]), new Map([["buildings", ["house02.smod", "x\\House01.smod"]], ["trees", []]]));
  assert.deepEqual(repairs.map((r) => [r.kind.id, r.name, r.rows, r.proposals.map((p) => p.name)]), [
    ["buildings", "House01.SMOD", [0, 1], ["x\\House01.smod", "house02.smod"]],
    ["trees", "TREE02.smod", [1, 2], []],
    ["sounds", "bird.wav", [1], []],
  ]);
});
