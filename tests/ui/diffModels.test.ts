// The placed models among what changed between two versions (proof/diffModels.ts), and the panel's wiring.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { modelFacts, standsOf } from "../../src/features/servermap/proof/diffModels.ts";
import type { Diffed, Moved } from "../../src/features/servermap/proof/proofApi.ts";

const item = (how: Moved["how"], row: number): Moved => ({ list: "placements 0", label: "Placements 1", row, how, from: null, to: null });
const at = (x: number, y: number, z: number) => [x, y, z, 0, 0, 1, 0, 1, 0];
const half = (items: Moved[], ghosts: Diffed["ghosts"]): Diffed => ({ half: "client", items, more: 0, problem: null, ghosts });

test("each changed model stands where its row does, by its file and in the way it changed", () => {
  const found = [half([item("appeared", 0), item("gone", 4), item("moved", 2)], [
    { item: 0, file: "Entity\\Building\\Inn.SMOD", placement: at(10, 2, 30) },
    { item: 1, file: "entity\\building\\inn.smod", placement: at(1, 0, 2) },
    { item: 2, file: "Entity\\Building\\tower.smod", placement: at(5, 0, 5) },
  ])];
  const { stands, left } = standsOf(found);
  assert.deepEqual([...stands.keys()], ["entity\\building\\inn.smod", "entity\\building\\tower.smod"], "a file is one whatever its case");
  const inn = stands.get("entity\\building\\inn.smod")!;
  assert.deepEqual(inn.map((s) => s.how), ["appeared", "gone"]);
  // three.js's z is the game's -z: the matrix's last column is where the row stands.
  assert.deepEqual(inn[0]!.matrix.slice(12, 15), [10, 2, -30]);
  assert.deepEqual(left, { files: 0, rows: 0 });
});

test("a placement that is none draws nothing, and the files past the most keep their dot", () => {
  const items = [item("gone", 0), item("gone", 1), item("gone", 2), item("gone", 3)];
  const found = [half(items, [
    { item: 0, file: "a.smod", placement: [1, 0, 1, 0, 0, 0, 0, 1, 0] },
    { item: 1, file: "b.smod", placement: at(1, 0, 1) },
    { item: 2, file: "c.smod", placement: at(2, 0, 2) },
    { item: 3, file: "c.smod", placement: at(3, 0, 3) },
    { item: 9, file: "d.smod", placement: at(3, 0, 3) },
  ])];
  const { stands, left } = standsOf(found, 1);
  assert.deepEqual([...stands.keys()], ["b.smod"], "a forward of nothing is no placement; an item that is not there is not drawn");
  assert.deepEqual(left, { files: 1, rows: 2 });
});

test("the panel says which models are drawn, which wait and which have no file", () => {
  const { stands } = standsOf([half([item("gone", 0), item("gone", 1), item("appeared", 2)], [
    { item: 0, file: "a.smod", placement: at(1, 0, 1) },
    { item: 1, file: "b.smod", placement: at(1, 0, 1) },
    { item: 2, file: "c.smod", placement: at(1, 0, 1) },
  ])]);
  assert.deepEqual(modelFacts(stands, new Map()), { drawn: 0, waiting: 3, missing: [] });
  assert.deepEqual(modelFacts(stands, new Map<string, unknown[] | null>([["a.smod", [{}]], ["b.smod", null]])), { drawn: 1, waiting: 1, missing: [{ file: "b.smod", rows: 1 }] });
});

test("the diff panel compares with a world file from outside and draws the models", () => {
  const panel = readFileSync("src/features/servermap/proof/DiffPanel.tsx", "utf8");
  assert.match(panel, /proofApi\.diffWith\(map, other, upTo\)/);
  assert.match(panel, /api\.pickFile\(/);
  assert.match(panel, /drawModels\(stands, shapes\)/);
  const rust = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.match(rust, /commands::world_proof::world_diff_with,/);
});
