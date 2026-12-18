import { test } from "node:test";
import assert from "node:assert/strict";
import { checked, groupOf, idsOf, npcKey, type CrossBody, type There } from "../../src/features/servermap/tools/crossMap.ts";
import { ladderAdded, ladderHalves, ladderUnpaired, objectsMoved } from "../../src/features/servermap/tools/ladders.ts";
import { withGesture, withoutGesture, next, recorded, stepped, type Log } from "../../src/features/servermap/tools/gestureLog.ts";
import type { Pair } from "../../src/features/servermap/halves.ts";
import type { ServerMapView } from "../../src/lib/api.ts";
import type { MapDraft, MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";

const there = (t: Partial<There> = {}): There => ({ size: 100, maps: new Set([1, 2]), monsters: new Set([7]), npcs: new Set([npcKey(1, 5)]), files: { place0: new Set(["house.smod"]), objects: new Set(["ladder.smod"]) }, sequences: 3, ...t });
const body = (b: Partial<CrossBody>): CrossBody => ({ server: [], client: [], ...b });

test("halves of a portal, NPC or ladder share a group; other rows are each their own", () => {
  const npcs: Pair[] = [{ kind: "npcs", server: 4, client: 9, server0: { x: 0, y: 0, z: 0 }, client0: { x: 0, y: 0, z: 0 } }];
  assert.equal(groupOf({ half: "server", list: "portals", row: 2 }, []), groupOf({ half: "client", layer: "portals", row: 2 }, []));
  assert.equal(groupOf({ half: "server", list: "ladders", row: 1 }, []), groupOf({ half: "client", layer: "objects", row: 1 }, []));
  assert.equal(groupOf({ half: "server", list: "npcs", row: 4 }, npcs), groupOf({ half: "client", layer: "npcs", row: 9 }, npcs));
  assert.notEqual(groupOf({ half: "server", list: "npcs", row: 5 }, npcs), groupOf({ half: "client", layer: "npcs", row: 5 }, npcs));
  assert.notEqual(groupOf({ half: "client", layer: "pl:0", row: 1 }, []), groupOf({ half: "client", layer: "pl:1", row: 1 }, []));
});

test("a row this map cannot take is refused with its reason, and takes its other half with it", () => {
  const b = body({
    server: [
      { list: "portals", fields: { map: "9", x: "10", z: "10" }, nested: null, group: "portals:0" },
      { list: "monster_areas", fields: { x0: "1", x1: "5", z0: "1", z1: "5" }, nested: { key: "monsters", rows: [{ mob_id: "7", count: "1" }] }, group: "a" },
    ],
    client: [
      { layer: "portals", list: -1, name: "", values: { minX: "8", maxX: "12", minZ: "8", maxZ: "12", map: "9" }, group: "portals:0" },
      { layer: "place", list: 0, name: "House.SMOD", values: { x: "50", z: "50" }, group: "p" },
    ],
  });
  const { keep, refused } = checked(b, there());
  assert.deepEqual(keep.server.map((r) => r.list), ["monster_areas"]);
  assert.deepEqual(keep.client.map((r) => r.name), ["House.SMOD"], "a model's name is matched in any case");
  assert.ok(refused.some((w) => /map 9/.test(w)));
});

test("missing files, ids, effect sequences and places off the map are each refused", () => {
  const b = body({
    server: [
      { list: "npcs", fields: { type: "1", id: "6" }, nested: { key: "points", rows: [{ x: "5", z: "5" }] }, group: "n" },
      { list: "monster_areas", fields: { x0: "1", x1: "5", z0: "1", z1: "5" }, nested: { key: "monsters", rows: [{ mob_id: "8", count: "2" }] }, group: "m" },
      { list: "ladders", fields: { x: "120", z: "5" }, nested: null, group: "ladders:0" },
    ],
    client: [
      { layer: "objects", list: -1, name: "Ladder.SMOD", values: { x: "120", z: "5" }, group: "ladders:0" },
      { layer: "place", list: 0, name: "Tower.SMOD", values: { x: "5", z: "5" }, group: "t" },
      { layer: "effects", list: -1, name: "3", values: { x: "5", z: "5" }, group: "e" },
    ],
  });
  const { keep, refused } = checked(b, there());
  assert.equal(keep.server.length + keep.client.length, 0);
  for (const words of [/NPC 1\/6/, /monster 8/, /off the map/, /no model Tower/, /no sequence 3/]) assert.ok(refused.some((w) => words.test(w)), String(words));
});

test("what this map cannot tell is not checked", () => {
  const b = body({ server: [{ list: "npcs", fields: { type: "3", id: "3" }, nested: null, group: "n" }], client: [{ layer: "place", list: 2, name: "Tree.SMOD", values: { x: "5", z: "5" }, group: "t" }] });
  const { keep, refused } = checked(b, there({ npcs: null, files: {} }));
  assert.equal(refused.length, 0);
  assert.equal(keep.server.length + keep.client.length, 2);
  assert.deepEqual(idsOf(b), { monsters: [], npcs: [npcKey(3, 3)] });
});

const mark = (x: number, y: number, z: number) => ({ text: "", x, y, z });
const view = (ladders: ReturnType<typeof mark>[]) => ({ size: 100, number: 1, editable: ["ladders"], areas: [], npcs: [], portals: [], respawns: [], ladders, named: [], issues: [] }) as unknown as ServerMapView;
const object = (x: number, y: number, z: number) => ({ model: "Ladder.SMOD", placement: { position: { x, y, z }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } } });
const doc = (objects: ReturnType<typeof object>[]) => ({ objects }) as unknown as WorldDoc;

test("a ladder pairs with the client's object of its row", () => {
  assert.equal(ladderUnpaired(view([mark(1, 2, 3)]), doc([object(1, 2, 3)])), null);
  assert.match(ladderUnpaired(view([]), doc([object(1, 2, 3)])) ?? "", /1 objects/);
  assert.match(ladderUnpaired({ ...view([]), editable: [] }, doc([])) ?? "", /cannot be added/);
  const picks = ladderHalves([{ half: "client", layer: "objects", row: 0 }, { half: "server", list: "ladders", row: 1 }], view([mark(0, 0, 0), mark(1, 1, 1)]), doc([object(0, 0, 0), object(1, 1, 1)]));
  assert.deepEqual(picks, [{ half: "client", layer: "objects", row: 0 }, { half: "server", list: "ladders", row: 1 }, { half: "server", list: "ladders", row: 0 }, { half: "client", layer: "objects", row: 1 }]);
});

test("a placed ladder's server row stands where its object does", () => {
  const op: MapOp = { op: "add", list: "objects", name: "Ladder.SMOD", like: null, place: [10.5, 2, 30, 0, 0, 1, 0, 1, 0] };
  assert.deepEqual(ladderAdded(op), { kind: "add", list: ["ladders"], duplicate: null, edits: [{ path: ["x"], text: "10.5" }, { path: ["y"], text: "2" }, { path: ["z"], text: "30" }] });
  assert.equal(ladderAdded({ ...op, list: "place0" }), null);
});

test("a moved ladder's object takes the server's step, its height with the floor", () => {
  const floor = { field: true, floor: (x: number) => (x >= 20 ? 4 : 1) };
  const [set] = objectsMoved(view([mark(10, 1, 10)]), doc([object(10, 1, 10)]), [0], 15, 0, floor);
  assert.deepEqual(set, { op: "set", list: "objects", row: 0, column: "x", value: "25", also: [{ column: "y", value: "4" }, { column: "z", value: "10" }] });
  assert.deepEqual(objectsMoved(view([]), doc([object(10, 1, 10)]), [0], 15, 0, floor), [], "an object with no ladder stays");
});

test("one undo takes a ladder's both halves back, and one redo makes them again", () => {
  const add: MapOp = { op: "add", list: "objects", name: "Ladder.SMOD", like: null, place: [1, 2, 3, 0, 0, 1, 0, 1, 0] };
  const before: MapDraft = { base: "read", seen: null, ops: [], list: null };
  const g = { revision: 8, from: 0, ops: [add], about: "Ladder placed, with its server ladder" };
  const log: Log = { done: [], undone: [] }, after = withGesture(before, g);
  recorded(log, g);
  assert.equal(next(log, "Undo", 8, after), g, "the table's step and the client's edit go together");
  const undone = withoutGesture(after, g);
  assert.deepEqual(undone.ops, []);
  stepped(log, "Undo", g, 9);
  assert.equal(next(log, "Redo", 9, undone)?.about, g.about);
  assert.deepEqual(withGesture(undone, g).ops, [add]);
});

test("a ladder's object moved by a set is drawn where it went", async () => {
  const { withMoves } = await import("../../src/features/legacy/move3d.ts");
  const moved = withMoves(doc([object(10, 1, 10)]), [{ op: "set", list: "objects", row: 0, column: "x", value: "25", also: [{ column: "y", value: "4" }] }]);
  assert.deepEqual(moved.objects[0]!.placement.position, { x: 25, y: 4, z: 10 });
});
