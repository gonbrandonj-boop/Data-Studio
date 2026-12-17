import { test } from "node:test";
import assert from "node:assert/strict";
import { hiddenByServer } from "../../src/features/gameview/actors.ts";

/** Each case of the server's rule, on the records `server_maps/hidden.rs` gives. */
test("the server's hide rule: byte 0 is 1 and byte +0x124 is 7 or 8, a short record reading the next one's byte 0", () => {
  assert.equal(hiddenByServer([1, 7, null]), true, "hidden, 7");
  assert.equal(hiddenByServer([1, 8, 2]), true, "hidden, 8");
  assert.equal(hiddenByServer([2, 7, null]), false, "byte 0 not 1");
  assert.equal(hiddenByServer([0, 8, 8]), false, "byte 0 not 1, a short record's next 8 too");
  assert.equal(hiddenByServer([1, 6, 7]), false, "a long record reads its own byte, never the next record's");
  assert.equal(hiddenByServer([1, null, 7]), true, "a short record followed by one starting with 7");
  assert.equal(hiddenByServer([1, null, 3]), false, "a short record followed by one starting with 3");
  assert.equal(hiddenByServer([1, null, null]), false, "the table's last record short: no next record, shown");
  assert.equal(hiddenByServer(null), false, "no table read: shown");
  assert.equal(hiddenByServer(undefined), false);
});

// ---- the list the game view is sent ----
import type { MapBox, ServerMapView } from "../../src/lib/api.ts";
import { monstersOf } from "../../src/features/servermap/shapes.ts";
import { candidates, countWords, heading, Keys, keyed, LOOKS_DIFFER, looksDiffer, mayGo, MOST, moved, nearest, type ActorRows } from "../../src/features/gameview/actors.ts";

const SIZE = 256;
const open = new Uint8Array((SIZE * SIZE) / 8); // no walls
const box = (x0: number, z0: number, x1: number, z1: number): MapBox => ({ x0, z0, x1, z1, y0: 0, y1: 10 });
const npc = (x: number, z: number, more: Partial<ActorRows["npcs"][number]> = {}): ActorRows["npcs"][number] => ({ x, y: 5, z, angle: 0, kind: 1, id: 1, ...more });
const rows = (r: Partial<ActorRows>): ActorRows => ({ revision: 1, size: SIZE, walls: open, areas: [], npcs: [], ...r });
const keysOf = (r: ActorRows, keys: Keys) => keyed(candidates(r).all, keys)!.actors.map((a) => a.key);

test("the game view's monsters stand where the studio's own view draws them", () => {
  const areas = [{ box: box(10, 10, 40, 40), count: 5, monsters: [[3, 7], [2, 9]] as [number, number][] }];
  const view = { size: SIZE, areas: areas.map((a) => ({ ...a, text: "" })) } as unknown as ServerMapView;
  const studio = monstersOf(view, { size: SIZE, bits: open }, { field: false, floor: () => 0 }).all;
  const sent = candidates(rows({ areas })).all;
  assert.equal(sent.length, 5);
  assert.deepEqual(sent.map((c) => [c.actor.x, c.actor.z]), studio.map((m) => [m[0], m[2]]));
  assert.deepEqual(sent.map((c) => (c.actor.kind === "monster" ? c.actor.id : 0)), [7, 7, 7, 9, 9], "each entry's mob id, by its count");
});

test("an NPC's heading is the server's arithmetic: -a in degrees as a float, +360 once, Trunc, the u16 wrap, modulo 360", () => {
  assert.equal(heading(-1), 57, "a negative angle");
  assert.equal(heading(1.5), 274);
  assert.equal(heading(Math.fround(2 * Math.PI)), 0, "exactly 2π");
  assert.equal(heading(6.4), 10, "past 2π: -6.7, then 65530, then 10, not 354");
  assert.equal(heading(NaN), 0, "NaN: Trunc gives INT_MIN");
  assert.equal(heading(null), 0);
});

test("a type, id or mob id past the game's u8 or u16 is skipped in words, never cut", () => {
  const { all, skipped } = candidates(rows({ npcs: [npc(1, 1, { kind: 256 }), npc(2, 2, { id: 70000 }), npc(3, 3)], areas: [{ box: box(10, 10, 20, 20), count: 2, monsters: [[2, 65536]] }] }));
  assert.deepEqual(all.map((c) => c.row), [2]);
  assert.equal(skipped.length, 3);
  assert.match(skipped[0]!, /NPC row 0/);
  assert.match(skipped[2]!, /Monster area row 0: mob 65536/);
});

test("an NPC without a place, outside the map or hidden by the server is not sent", () => {
  const { all, hidden } = candidates(rows({ npcs: [npc(1, 1, { x: null }), npc(-1, 1), npc(1, SIZE), npc(2, 2, { record: [1, 7, null] }), npc(3, 3)] }));
  assert.deepEqual(all.map((c) => c.row), [4]);
  assert.equal(hidden, 1);
});

test("keys stay the same when an unrelated row changes, and a key is never given twice in a start", () => {
  const keys = new Keys();
  const before = keysOf(rows({ npcs: [npc(1, 1), npc(2, 2), npc(3, 3)] }), keys);
  const after = keysOf(rows({ npcs: [npc(1, 1), npc(2, 2.5), npc(3, 3)] }), keys);
  assert.equal(after[0], before[0]);
  assert.equal(after[2], before[2]);
  assert.ok(after[1]! > Math.max(...before), "the changed row's new key is new");
  assert.equal(new Set([...before, ...after]).size, 4);
});

test("a changed row gets a new key", () => {
  const keys = new Keys();
  const [a] = keysOf(rows({ npcs: [npc(1, 1)] }), keys), [b] = keysOf(rows({ npcs: [npc(9, 9)] }), keys);
  assert.notEqual(a, b);
});

test("two NPCs whose values differ only in a float's last bit get different identities", () => {
  const next = Math.fround(1 + 2 ** -23);
  const { all } = candidates(rows({ npcs: [npc(1, 1), npc(next, 1)] }));
  assert.notEqual(all[0]!.identity, all[1]!.identity);
});

test("only the 1,024 nearest the camera's target go, chosen again once it moved a server cell", () => {
  const many = rows({ npcs: Array.from({ length: 1100 }, (_, i) => npc(i % 200, Math.floor(i / 200) * 10)) });
  const all = candidates(many).all, chosen = nearest(all, [0, 0]);
  assert.equal(chosen.length, MOST);
  const far = Math.max(...chosen.map((c) => Math.hypot(c.actor.x, c.actor.z)));
  assert.ok(all.filter((c) => !chosen.includes(c)).every((c) => Math.hypot(c.actor.x, c.actor.z) >= far));
  assert.equal(moved(null, [0, 0]), true);
  assert.equal(moved([0, 0], [39, 0]), false);
  assert.equal(moved([0, 0], [40, 0]), true);
});

test("nothing is sent during a draft, and a list whose revision moved during the read is dropped", () => {
  assert.equal(mayGo(rows({ revision: 4 }), 4, false), true);
  assert.equal(mayGo(rows({ revision: 4 }), 4, true), false, "a drag or a typed value not written yet");
  assert.equal(mayGo(rows({ revision: 4 }), 5, false), false, "read before the last edit");
});

test("a looks mismatch on an old client resends without monsters, with the words", () => {
  const names = new Map([[1, "Wolf"], [2, "Bear"]]);
  assert.equal(looksDiffer([{ id: 1, name: "Wolf" }, { id: 2, name: "Bear " }], names), false);
  assert.equal(looksDiffer([{ id: 1, name: "Wolf" }, { id: 2, name: "Boar" }], names), true);
  assert.equal(looksDiffer([{ id: 3, name: "Wolf" }], names), true, "a template the studio does not know");
  const r = rows({ npcs: [npc(1, 1)], areas: [{ box: box(10, 10, 20, 20), count: 2, monsters: [[2, 1]] }] });
  assert.deepEqual(candidates(r, true).all.map((c) => c.list), ["npcs"]);
  assert.match(LOOKS_DIFFER, /monsters are not shown/);
});

test("the bar's count words", () => {
  assert.equal(countWords({ drawn: 1024, skipped: 0, sent: 1024, total: 2013, why: [] }), "Monsters and NPCs: 1,024 of 2,013 drawn, the nearest to where you look (the game draws at most 1,024 at once).");
  assert.equal(countWords({ drawn: 3, skipped: 1, sent: 4, total: 4, why: ["model x has no record"] }), "Monsters and NPCs: 3 drawn; 1 not drawn: model x has no record.");
});
