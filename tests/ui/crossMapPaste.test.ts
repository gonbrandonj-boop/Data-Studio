import { test } from "node:test";
import assert from "node:assert/strict";
import { askedTwice, checked, groupOf, idsOf, npcKey, textureKey, texturesUnchecked, uncheckedQuestion, type CrossBody, type There } from "../../src/features/servermap/tools/crossMap.ts";
import { ladderAdded, ladderHalves, laddersOutOfPair, ladderUnpaired, objectFollows, objectsMoved, objectsShifted } from "../../src/features/servermap/tools/ladders.ts";
import { withHalves } from "../../src/features/servermap/tools/picked.ts";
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

test("a model or effect whose textures this client lacks is refused with its name, and takes its other half", () => {
  const b = body({
    server: [{ list: "ladders", fields: { x: "10", z: "5" }, nested: null, group: "ladders:0" }],
    client: [
      { layer: "objects", list: -1, name: "Ladder.SMOD", values: { x: "10", z: "5" }, group: "ladders:0" },
      { layer: "place", list: 0, name: "House.SMOD", values: { x: "5", z: "5" }, group: "h" },
      { layer: "effects", list: -1, name: "1", values: { x: "5", z: "5" }, group: "e" },
      { layer: "effects", list: -1, name: "2", values: { x: "5", z: "5" }, group: "f" },
    ],
  });
  assert.equal(textureKey(b.client[0]!), "objects:ladder.smod");
  assert.equal(textureKey(b.client[1]!), "place0:house.smod");
  assert.equal(textureKey(b.client[2]!), "effect:1");
  const textures = new Map([["objects:ladder.smod", [String.raw`Entity\Texture\rope.dds`]], ["place0:house.smod", []], ["effect:1", [String.raw`Effect\DDS\fire.dds`]]]);
  const { keep, refused } = checked(b, there({ textures }));
  assert.deepEqual(keep.client.map((r) => r.name), ["House.SMOD", "2"], "an effect not told of is not checked");
  assert.equal(keep.server.length, 0, "the ladder goes with its object");
  assert.ok(refused.some((w) => /object Ladder\.SMOD: this client has no texture Entity\\Texture\\rope\.dds/.test(w)), refused.join("|"));
  assert.ok(refused.some((w) => /effect 1: this client has no texture Effect\\DDS\\fire\.dds/.test(w)), refused.join("|"));
});

test("ladders pair only while both lists have as many rows", () => {
  const v = view([mark(0, 0, 0)]), d = doc([object(0, 0, 0), object(1, 1, 1)]);
  assert.match(laddersOutOfPair(v, d) ?? "", /1 ladders and the client's 2 objects/);
  assert.deepEqual(ladderHalves([{ half: "client", layer: "objects", row: 0 }], v, d), [{ half: "client", layer: "objects", row: 0 }]);
  const full = { ...v, npcs: [], portals: [] } as unknown as ServerMapView, wd = { ...d, portals: [], npcs: [] } as unknown as WorldDoc;
  assert.deepEqual(withHalves([{ half: "server", list: "ladders", row: 0 }], full, wd), [{ half: "server", list: "ladders", row: 0 }]);
  assert.equal(withHalves([{ half: "server", list: "ladders", row: 0 }], full, { ...wd, objects: [object(0, 0, 0)] } as unknown as WorldDoc).length, 2);
});

test("a ladder dragged, stepped or put on the ground alone takes its object by the same step", () => {
  const v = view([mark(10, 1, 10)]), d = doc([object(10.5, 1, 9.5)]);
  const drag = { row: ["ladders", 0], edits: [{ path: ["x"], text: "13" }, { path: ["y"], text: "3" }, { path: ["z"], text: "8" }] };
  assert.deepEqual(objectFollows(v, d, 0, drag), { op: "set", list: "objects", row: 0, column: "x", value: "13.5", also: [{ column: "y", value: "3" }, { column: "z", value: "7.5" }] });
  // End: only the height.
  assert.deepEqual(objectFollows(v, d, 0, { row: ["ladders", 0], edits: [{ path: ["y"], text: "0" }] })?.also, [{ column: "y", value: "0" }, { column: "z", value: "9.5" }]);
  assert.equal(objectFollows(v, d, 0, { row: ["ladders", 0], edits: [{ path: ["x"], text: "10" }] }), null, "nothing moves");
  assert.equal(objectFollows(v, doc([]), 0, drag), null, "no object of its row");
});

test("an object whose ladder does not pair moves alone, its height with the floor", () => {
  const floor = { field: true, floor: (x: number) => (x >= 20 ? 4 : 1) };
  assert.deepEqual(objectsShifted(doc([object(10, 1, 10)]), [0], 15, -2, floor), [{ op: "set", list: "objects", row: 0, column: "x", value: "25", also: [{ column: "y", value: "4" }, { column: "z", value: "8" }] }]);
  assert.deepEqual(objectsShifted(doc([object(10, 1, 10)]), [0], 0, 0, floor), []);
});

test("textures that could not be checked are asked again once, then put to the user by the models' names", async () => {
  let calls = 0;
  const flaky = () => (++calls === 1 ? Promise.reject(new Error("busy")) : Promise.resolve("read"));
  assert.equal(await askedTwice(flaky), "read");
  assert.equal(calls, 2);
  calls = 0;
  await assert.rejects(askedTwice(() => (calls++, Promise.reject(new Error("down")))));
  assert.equal(calls, 2, "asked no more than twice");
  const b = body({
    client: [
      { layer: "place", list: 0, name: "House.SMOD", values: { x: "5", z: "5" }, group: "h" },
      { layer: "place", list: 0, name: "House.SMOD", values: { x: "9", z: "9" }, group: "h2" },
      { layer: "objects", list: -1, name: "Ladder.SMOD", values: { x: "5", z: "5" }, group: "l" },
      { layer: "effects", list: -1, name: "2", values: { x: "5", z: "5" }, group: "e" },
      { layer: "sounds", list: -1, name: "wind.wav", values: { x: "5", z: "5" }, group: "s" },
    ],
  });
  // Nothing read: every model and effect is named, once; a sound draws with no texture.
  const none = texturesUnchecked(b, there());
  assert.deepEqual(none, ["House.SMOD", "Ladder.SMOD", "effect 2"]);
  assert.match(uncheckedQuestion(none) ?? "", /could not be checked[\s\S]*House\.SMOD[\s\S]*Ladder\.SMOD[\s\S]*effect 2[\s\S]*Paste anyway\?/);
  // Read for the house only: the others are still asked about.
  assert.deepEqual(texturesUnchecked(b, there({ textures: new Map([["place0:house.smod", []]]) })), ["Ladder.SMOD", "effect 2"]);
  const all = new Map([["place0:house.smod", []], ["objects:ladder.smod", []], ["effect:2", []]]);
  assert.deepEqual(texturesUnchecked(b, there({ textures: all })), []);
  assert.equal(uncheckedQuestion([]), null);
});
