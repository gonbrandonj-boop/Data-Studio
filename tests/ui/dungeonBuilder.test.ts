// The dungeon builder (servermap/dungeon): the grid a piece snaps to, the edit each button makes, Undo, and the piece
// left chosen. The rules are run; the panel reaches Tauri and WebGL, so its wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { deleteOp, dungeonDraftKey, dungeonDraftText, keepDungeonDraft, moveOp, NO_DUNGEON_DRAFT, piecesLike, placeOp, readDungeonDraft, selectedAfter, snap, turnOp, undoDungeon, withDungeonOp } from "../../src/features/servermap/dungeon/dungeon.ts";
import type { DungeonPiece } from "../../src/lib/legacy/dungeonApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const piece = (node: number, object: number, min: [number, number, number], texture = "wall.dds"): DungeonPiece => ({
  node, object, texture, meshes: 1, vertices: 3, triangles: 1, lightmap: 0, min, max: [min[0] + 2, min[1] + 1, min[2] + 4],
});
const here = { base: "b", name: "World\\Dungeon\\a.dg", seen: "s" };

test("a value snaps to the grid", () => {
  assert.equal(snap(2.6, 1), 3);
  assert.equal(snap(2.6, 0.5), 2.5);
  assert.equal(snap(-1.3, 2), -2);
});

test("a move puts the low corner on the grid, then steps", () => {
  assert.deepEqual(moveOp(piece(1, 0, [1.25, 0, 3]), [1, 0, -1], 2), { op: "move", node: 1, object: 0, by: [2.75, 0, -1] });
  assert.deepEqual(moveOp(piece(1, 0, [2, 0, 2]), [0, 0, 0], 1).by, [0, 0, 0]);
});

test("turn, delete and place name the piece; a place snaps where it goes", () => {
  const p = piece(2, 3, [0, 0, 0]);
  assert.deepEqual(turnOp(p, -1), { op: "turn", node: 2, object: 3, quarters: -1 });
  assert.deepEqual(deleteOp(p), { op: "delete", node: 2, object: 3 });
  const op = placeOp(p, { entry: 7, name: "World\\Dungeon\\b.dg" }, [1.2, 0.4, 2.6], 1, 2, true);
  assert.deepEqual(op, { op: "place", from: 7, fromName: "World\\Dungeon\\b.dg", source: { node: 2, object: 3, mesh: null }, at: [1, 0, 3], quarters: 2, solid: true });
  assert.equal((placeOp(p, null, [0, 0, 0], 1, 0, false) as { from: number | null }).from, null);
});

test("the first edit keeps the file it was made on, and Undo takes the last back", () => {
  const one = withDungeonOp(NO_DUNGEON_DRAFT, here, turnOp(piece(1, 0, [0, 0, 0]), 1));
  assert.deepEqual([one.base, one.name, one.seen, one.ops.length], ["b", "World\\Dungeon\\a.dg", "s", 1]);
  const two = withDungeonOp(one, { ...here, base: "other" }, deleteOp(piece(1, 0, [0, 0, 0])));
  assert.equal(two.base, "b");
  assert.equal(undoDungeon(two).ops.length, 1);
  assert.deepEqual(undoDungeon(one), NO_DUNGEON_DRAFT);
});

test("after an edit the moved piece stays chosen, a placed one is chosen, a deleted one leaves none", () => {
  const pieces = [piece(0, 0, [0, 0, 0]), piece(0, 1, [5, 0, 5]), piece(1, 0, [1, 0, 1])];
  assert.equal(selectedAfter(turnOp(pieces[2]!, 1), pieces), pieces[2]);
  assert.equal(selectedAfter(placeOp(pieces[2]!, null, [0, 0, 0], 1, 0, false), pieces), pieces[1]);
  assert.equal(selectedAfter(deleteOp(pieces[2]!), pieces), null);
  assert.deepEqual(piecesLike(pieces, "NODE 1"), [pieces[2]]);
});

test("the panel is wired: dungeon maps only, edits through legacy_dungeon_edit, Save stages", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /cp\.doc && !cp\.doc\.field && cp\.doc\.layout && archiveId !== null && \(/);
  const api = read("src/lib/legacy/dungeonApi.ts");
  assert.match(api, /"legacy_dungeon_edit"/);
  assert.match(api, /"legacy_dungeon_save"/);
  const panel = read("src/features/servermap/dungeon/DungeonPanel.tsx");
  assert.match(panel, /keepChanges\(/);
  assert.match(panel, /undoDungeon\(draft\)/);
  // Kept by the client and the .DG until Save or Discard, not dropped with the tab.
  assert.match(panel, /dungeonDraftKey\(clientPath, /);
  assert.match(panel, /keep\(NO_DUNGEON_DRAFT\)/);
  assert.doesNotMatch(panel, /setPending\(/);
  const lib = read("src-tauri/src/lib.rs");
  assert.match(lib, /legacy::map_edit_dungeon::legacy_dungeon_edit,/);
  assert.match(lib, /legacy::map_edit_dungeon::legacy_dungeon_save,/);
});

/** A storage held in a map, as the browser's would. */
function memory(): Storage & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return { map, length: 0, clear: () => map.clear(), key: () => null, getItem: (k) => map.get(k) ?? null, setItem: (k, v) => void map.set(k, v), removeItem: (k) => void map.delete(k) };
}

test("a dungeon's edits are kept by its client and .DG, read back, and forgotten once none is left", () => {
  const key = dungeonDraftKey("C:\\Game\\data.sah", "World\\Dungeon\\A.dg");
  assert.equal(key, dungeonDraftKey("c:\\game\\DATA.SAH", "world\\dungeon\\a.DG"));
  assert.ok(key.startsWith("map-client:"));
  const store = memory();
  const d = withDungeonOp(NO_DUNGEON_DRAFT, here, turnOp(piece(1, 0, [0, 0, 0]), 1));
  assert.equal(keepDungeonDraft(store, key, d, null), "kept");
  assert.deepEqual(readDungeonDraft(store.getItem(key)), d);
  assert.equal(store.getItem(key), dungeonDraftText(d));
  assert.equal(keepDungeonDraft(store, key, NO_DUNGEON_DRAFT, dungeonDraftText(d)), "kept");
  assert.equal(store.map.size, 0);
});

test("a storage that refuses a keep takes the older kept edits out, so they never come back over the newer ones", () => {
  const key = dungeonDraftKey("c", "a.dg"), store = memory();
  const older = withDungeonOp(NO_DUNGEON_DRAFT, here, turnOp(piece(1, 0, [0, 0, 0]), 1));
  assert.equal(keepDungeonDraft(store, key, older, null), "kept");
  const newer = withDungeonOp(older, here, deleteOp(piece(1, 0, [0, 0, 0])));
  const full = { ...store, setItem: () => { throw new Error("full"); } };
  assert.equal(keepDungeonDraft(full, key, newer, dungeonDraftText(older)), "failed");
  assert.equal(store.getItem(key), null, "the older edits are gone");
  const panel = read("src/features/servermap/dungeon/DungeonPanel.tsx");
  assert.match(panel, /if \(!store \|\| unsynced\.has\(key\)\) return \{ draft: drafts\.get\(key\) \?\? NO_DUNGEON_DRAFT/, "the run's newer edits win then");
  assert.match(panel, /setProblem\("The edits could not be kept on this computer/);
});

test("two tabs on one .DG: a keep over the other tab's edits is refused, and theirs are shown", () => {
  const key = dungeonDraftKey("c", "a.dg"), store = memory();
  const mine = withDungeonOp(NO_DUNGEON_DRAFT, here, turnOp(piece(1, 0, [0, 0, 0]), 1));
  const theirs = withDungeonOp(NO_DUNGEON_DRAFT, here, turnOp(piece(2, 0, [0, 0, 0]), 3));
  // Both tabs read nothing kept; the other keeps first.
  assert.equal(keepDungeonDraft(store, key, theirs, null), "kept");
  assert.equal(keepDungeonDraft(store, key, mine, null), "other");
  assert.deepEqual(readDungeonDraft(store.getItem(key)), theirs, "not overwritten");
  // Once it has read theirs, its edit on them is kept.
  assert.equal(keepDungeonDraft(store, key, withDungeonOp(theirs, here, deleteOp(piece(2, 0, [0, 0, 0]))), dungeonDraftText(theirs)), "kept");
  const panel = read("src/features/servermap/dungeon/DungeonPanel.tsx");
  assert.match(panel, /if \(kept === "other"\) \{\n\s+setProblem\(load\(\) \?\? OTHER_TAB\);\n\s+return false;/);
  assert.match(panel, /window\.addEventListener\("storage", changed\);/, "another window's keep is seen");
  assert.match(panel, /if \(!keep\(next\)\) return;/);
});

test("a kept draft that is not one reads as none, and says why once", () => {
  assert.deepEqual(readDungeonDraft(null, () => assert.fail("nothing kept is not dropped")), NO_DUNGEON_DRAFT);
  const ok = (ops: unknown[]) => JSON.stringify({ base: "b", name: "a.dg", seen: "s", ops });
  const move = { op: "move", node: 1, object: 0, by: [1, 0, 2] };
  const place = { op: "place", from: 7, fromName: "b.dg", source: { node: 1, object: 0, mesh: null }, at: [0, 0, 0], quarters: 1, solid: true };
  const bad = [
    "", "{", "[]", '{"base":1,"name":null,"seen":null,"ops":[{"op":"move"}]}', '{"base":"b","name":null,"seen":"s","ops":[]}',
    ok([{ op: "explode" }]), ok([{ ...move, by: [1, 0] }]), ok([{ ...move, by: [1, 0, null] }]), ok([{ ...move, node: -1 }]), ok([{ ...move, object: "0" }]),
    ok([{ op: "turn", node: 1, object: 0, quarters: 1.5 }]), ok([{ op: "delete", node: 1 }]),
    ok([{ ...place, source: { node: 1, object: 0 } }]), ok([{ ...place, solid: "yes" }]), ok([{ ...place, at: [0, 0, Infinity] }]), ok([{ ...place, from: "7" }]),
    ok([move, { ...place, quarters: null }]),
  ];
  for (const raw of bad) {
    let said = "";
    assert.deepEqual(readDungeonDraft(raw, (why) => (said = why)), NO_DUNGEON_DRAFT, raw);
    assert.ok(said, `said: ${raw}`);
  }
  // Every field checked, only the edit's own kept.
  const read = readDungeonDraft(ok([{ ...move, extra: 1 }, place, { op: "turn", node: 1, object: 0, quarters: -2 }, { op: "delete", node: 0, object: 3 }]));
  assert.deepEqual(read.ops, [move, place, { op: "turn", node: 1, object: 0, quarters: -2 }, { op: "delete", node: 0, object: 3 }]);
});
