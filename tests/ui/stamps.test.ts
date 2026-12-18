// Stamps of both halves: rows kept relative to their middle and put down anywhere, turned by quarter turns, sitting on
// the ground; the parts and edits that add them after the last of each list; the pairs a portal or ladder needs; a random
// monster of the area's kinds; a linked copy's own changes and what follows the stamp. The page's wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { NO_DRAFT } from "../../src/lib/legacy/mapEditApi.ts";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { clientCounts, clientRow, notStamped } from "../../src/features/servermap/stamps/clientValues.ts";
import { brokenLink, followedBy, located, ownChanges, relocated, same, serverSeen, type CopyRows, type Reader } from "../../src/features/servermap/stamps/linkedRows.ts";
import { clientEdits, landed, landedServer, oneMonster, relative, serverParts, turnedXZ, unlanded, unpairedStamp, type Body, type ServerRow } from "../../src/features/servermap/stamps/stampRows.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const hill = (x: number) => x / 10; // the ground rises to the east
const floor = (x: number) => hill(x);
const num = (r: Record<string, string>) => Object.fromEntries(Object.entries(r).map(([k, t]) => [k, Number(t)]));

test("a quarter turn is clockwise seen from above, as the map's Turn turns a place", () => {
  assert.deepEqual(turnedXZ(0, 1, 1), [1, 0]); // north becomes east
  assert.deepEqual(turnedXZ(1, 0, 2), [-1, 0]);
  assert.deepEqual(turnedXZ(3, 4, 0), [3, 4]);
});

test("a row is kept relative to the middle, its height over the ground, and lands turned on the ground", () => {
  const area = { x0: "10", x1: "14", z0: "20", z1: "30", y0: "3", y1: "8" };
  const kept = relative(area, { x: 12, y: 0, z: 25 }, floor);
  assert.deepEqual(num(kept), { x0: -2, x1: 2, z0: -5, z1: 5, y0: Math.fround(3 - 1.2), y1: Math.fround(8 - 1.2) });
  const down = landed(kept, { x: 100, y: 0, z: 100 }, 1, floor);
  // A quarter turn: the 4 x 10 box is 10 x 4, low to high; it sits as high over the ground at x 100 as it did.
  assert.deepEqual(num(down), { x0: 95, x1: 105, z0: 98, z1: 102, y0: Math.fround(10 + 1.8), y1: Math.fround(10 + 6.8) });
  // The way back of a copy gives the stamp's row again.
  const back = num(unlanded(down, { x: 100, y: 0, z: 100 }, 1, floor));
  for (const [k, value] of Object.entries(num(kept))) assert.ok(Math.abs(back[k]! - value) < 1e-4, k);
});

test("directions turn with a place, never move; an NPC's angle turns as the gizmo turns it", () => {
  const place = { x: "1", y: "0", z: "0", forwardX: "0", forwardY: "0", forwardZ: "1", upX: "0", upY: "1", upZ: "0" };
  const down = num(landed(place, { x: 0, y: 0, z: 0 }, 1, null));
  assert.deepEqual([down.x, down.z, down.forwardX, down.forwardZ, down.upY], [0, -1, 1, 0, 1]);
  const npc = num(landed({ x: "0", y: "0", z: "0", angle: "0" }, { x: 5, y: 2, z: 5 }, 1, null));
  assert.ok(Math.abs(npc.angle! + Math.PI / 2) < 1e-6);
  assert.equal(npc.y, 2, "without a ground, the height of the middle");
});

test("server rows go after the last of their lists with their points; a list that cannot take rows is refused", () => {
  const npc: ServerRow = { list: "npcs", fields: { type: "1", id: "2" }, nested: { key: "points", rows: [{ x: "1", z: "1" }, { x: "2", z: "2" }] } };
  const area: ServerRow = { list: "monster_areas", fields: { x0: "0" }, nested: { key: "monsters", rows: [] } };
  const counts = { monster_areas: 3, npcs: 5, portals: 0, respawn_areas: 0, ladders: 0, named_areas: 0 };
  const made = serverParts([npc, npc, area], counts, ["npcs", "monster_areas"]);
  assert.ok(typeof made !== "string");
  assert.deepEqual(made.placed, [{ list: "npcs", row: 5 }, { list: "npcs", row: 6 }, { list: "monster_areas", row: 3 }]);
  assert.deepEqual(made.parts[0], { kind: "add", list: ["npcs"], duplicate: null, edits: [{ path: ["type"], text: "1" }, { path: ["id"], text: "2" }] });
  assert.deepEqual(made.parts[1], { kind: "add", list: ["npcs", 5, "points"], duplicate: null, edits: [{ path: ["x"], text: "1" }, { path: ["z"], text: "1" }] });
  assert.equal(made.parts.length, 7);
  assert.match(serverParts([npc], counts, ["monster_areas"]) as string, /cannot be added to the npcs/);
});

test("a random monster of the area's kinds: one of them, with all of their count", () => {
  const rows = [{ mob_id: "12", count: "3" }, { mob_id: "13", count: "2" }];
  assert.deepEqual(oneMonster(rows, 0.9), [{ mob_id: "13", count: "5" }]);
  assert.deepEqual(oneMonster(rows, 0), [{ mob_id: "12", count: "5" }]);
  const area: ServerRow = { list: "monster_areas", fields: { x0: "0", x1: "2", z0: "0", z1: "2" }, nested: { key: "monsters", rows }, anyMonster: true };
  assert.equal(landedServer(area, { x: 0, y: 0, z: 0 }, 0, null, () => 0.6).nested!.rows.length, 1);
  assert.equal(landedServer({ ...area, anyMonster: false }, { x: 0, y: 0, z: 0 }, 0, null, () => 0.6).nested!.rows.length, 2);
});

function doc(): WorldDoc {
  const placed = (x: number) => ({ position: v(x, 0, x), forward: v(0, 0, 1), up: v(0, 1, 0) });
  return {
    ...(readMapValue("world", {}) as WorldDoc),
    placements: [{ names: ["house.smod"], rows: [{ index: 0, placement: placed(1) }] }],
    effects: [{ ...placed(6), sequence: 3 }],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }],
    soundAssets: ["wind.wav"],
    portals: [{ minimum: v(0, 0, 0), maximum: v(4, 4, 2), radius: 1, destinationMap: 7, faction: 2, levels: [1, 30], destination: v(1, 2, 3) }],
    npcs: [{ type: 1, id: 5, position: v(9, 0, 9) }],
  };
}

test("a client row as a stamp keeps it, and the edits that add it after the last as one step", () => {
  const d = doc();
  assert.deepEqual(clientRow(d, "pl:0", 0), { layer: "place", list: 0, name: "house.smod", values: { x: "1", y: "0", z: "1", forwardX: "0", forwardY: "0", forwardZ: "1", upX: "0", upY: "1", upZ: "0" } });
  assert.equal(clientRow(d, "sounds", 0)?.name, "wind.wav");
  assert.equal(clientRow(d, "portals", 0)?.values.toX, "1");
  assert.equal(clientRow(d, "portals", 0)?.values.minLevel, "1");
  assert.equal(clientRow(d, "pl:0", 4), null);
  assert.match(notStamped("music") ?? "", /drawn on each map by hand/);
  const rows = ["pl:0", "sounds", "portals", "npcs", "effects"].map((l) => clientRow(d, l, 0)!);
  const made = clientEdits(rows, clientCounts(d), "sha");
  assert.deepEqual(made.placed, [{ layer: "pl:0", row: 1 }, { layer: "sounds", row: 1 }, { layer: "portals", row: 1 }, { layer: "npcs", row: 1 }, { layer: "effects", row: 1 }]);
  const after = made.next(NO_DRAFT);
  assert.deepEqual(after.ops.map((o) => o.op), ["add", "add", "set", "appendRow", "set", "appendRow", "set", "add"]);
  assert.deepEqual(after.ops[0], { op: "add", list: "place0", name: "house.smod", like: null, place: [1, 0, 1, 0, 0, 1, 0, 1, 0] });
  assert.deepEqual(after.ops[2], { op: "set", list: "sounds", row: 1, column: "radius", value: "3" });
  assert.equal(after.base, "sha");
  assert.equal(after.joined?.length, 7, "one undo step");
});

test("portals and ladders go down only in pairs, on a map whose halves have as many", () => {
  const body: Body = { server: [{ list: "portals", fields: {}, nested: null }], client: [{ layer: "portals", list: -1, name: "", values: {} }] };
  assert.equal(unpairedStamp(body, { portals: 2, ladders: 0 }, { portals: 2, objects: 0 }), null);
  assert.match(unpairedStamp(body, { portals: 2, ladders: 0 }, { portals: 1, objects: 0 })!, /2 portals and the client's 1/);
  assert.match(unpairedStamp({ ...body, client: [] }, { portals: 2, ladders: 0 }, { portals: 2, objects: 0 })!, /not in pairs/);
  assert.match(unpairedStamp(body, { portals: 0, ladders: 0 }, null)!, /no client's map/);
});

const base = (): CopyRows => ({
  server: [{ list: "npcs", row: 4, fields: { type: "1", id: "2" }, nested: { key: "points", rows: [{ x: "10", z: "10" }] } }],
  client: [{ layer: "npcs", list: -1, name: "", row: 3, values: { x: "10", z: "10" } }],
});

test("a linked copy's own changes are the values not as it was put down", () => {
  const now = { server: [{ list: "npcs" as const, fields: { type: "1", id: "9" }, nested: { key: "points", rows: [{ x: "10.00000001", z: "12" }] } }], client: [{ layer: "npcs" as const, list: -1, name: "", values: { x: "10", z: "10" } }] };
  assert.deepEqual(ownChanges(base(), now), [{ what: "NPC 4", key: "id", base: "2", now: "9" }, { what: "NPC 4, points 0", key: "z", base: "10", now: "12" }]);
  assert.equal(brokenLink(base(), { ...now, client: [null] })?.includes("not there any more"), true);
  assert.ok(same("1", "1.00001") && !same("1", "1.1") && !same("", "0"));
});

test("a new version reaches every value a copy kept, and leaves the copy's own; other rows cut the copy", () => {
  const now = { server: [{ list: "npcs" as const, fields: { type: "1", id: "9" }, nested: { key: "points", rows: [{ x: "10", z: "10" }] } }], client: [{ layer: "npcs" as const, list: -1, name: "", values: { x: "10", z: "10" } }] };
  const next = { server: [{ list: "npcs" as const, fields: { type: "7", id: "3" }, nested: { key: "points", rows: [{ x: "11", z: "10" }] } }], client: [{ layer: "npcs" as const, list: -1, name: "", values: { x: "11", z: "10" } }] };
  const plan = followedBy(base(), now, next);
  assert.ok(typeof plan !== "string");
  assert.deepEqual(plan.parts, [
    { kind: "set", row: ["npcs", 4], edits: [{ path: ["type"], text: "7" }] },
    { kind: "set", row: ["npcs", 4, "points", 0], edits: [{ path: ["x"], text: "11" }] },
  ]);
  assert.deepEqual(plan.ops, [{ op: "set", list: "npcs", row: 3, column: "x", value: "11" }]);
  assert.equal(plan.base.server[0]!.row, 4);
  const more = { ...next, server: [{ ...next.server[0]!, nested: { key: "points", rows: [{ x: "1" }, { x: "2" }] } }] };
  assert.match(followedBy(base(), now, more) as string, /other rows, points or monsters/);
});

// A list of NPC rows; the copy made rows 4 and 5 (and the client's NPC 3), then row 3 was taken out elsewhere.
const npc = (id: string, x: string) => ({ list: "npcs" as const, fields: { type: "1", id, x, z: "5" }, nested: null });
const listed = [npc("10", "0"), npc("11", "1"), npc("12", "2"), npc("13", "3"), npc("20", "50"), npc("21", "51"), npc("14", "4")];
const twoCopy = (): CopyRows => ({ server: [{ ...listed[4]!, row: 4, seen: serverSeen(listed[4]!) }, { ...listed[5]!, row: 5, seen: serverSeen(listed[5]!) }], client: [] });
const readerOf = (rows: typeof listed): Reader => ({
  serverList: async () => rows.map((r) => r.fields),
  serverRow: async (_list, row) => rows[row] ?? null,
  clientList: () => [],
});

test("a linked copy whose rows moved up when row 3 was taken out is re-pointed, not let into other rows", async () => {
  const after = listed.filter((_, i) => i !== 3); // row 3 taken out: 20 is row 3, 21 row 4, 14 row 5
  const now = { server: [after[4]!, after[5]!], client: [] };
  assert.equal(brokenLink(twoCopy(), now), null, "the bare row numbers alone pass");
  const found = await relocated(twoCopy(), now, readerOf(after));
  assert.ok(typeof found !== "string" && found.moved);
  assert.deepEqual(found.base.server.map((r) => r.row), [3, 4]);
  assert.deepEqual(found.now.server.map((r) => r!.fields.id), ["20", "21"]);
  // The follow then sets rows 3 and 4, never row 5 (NPC 14).
  const next = { server: [{ ...npc("20", "50"), fields: { ...npc("20", "50").fields, type: "2" } }, { ...npc("21", "51"), fields: { ...npc("21", "51").fields, type: "2" } }], client: [] };
  const plan = followedBy(found.base, found.now, next);
  assert.ok(typeof plan !== "string");
  assert.deepEqual(plan.parts.map((p) => p.kind === "set" && p.row), [["npcs", 3], ["npcs", 4]]);
  assert.equal(plan.base.server[0]!.seen?.type, "2", "what the copy knows follows the follow");
});

test("a copy's row changed in some values stays where it is; one taken out cuts the copy", async () => {
  const edited = listed.map((r, i) => (i === 4 ? { ...r, fields: { ...r.fields, x: "60" } } : r));
  const kept = await relocated(twoCopy(), { server: [edited[4]!, edited[5]!], client: [] }, readerOf(edited));
  assert.ok(typeof kept !== "string" && !kept.moved);
  const gone = listed.filter((_, i) => i !== 4 && i !== 5).concat([npc("30", "90"), npc("31", "91")]);
  const cut = await relocated(twoCopy(), { server: [gone[4]!, gone[5]!], client: [] }, readerOf(gone));
  assert.match(cut as string, /NPC 4 is not there any more/);
  assert.equal(located({ "@list": "npcs", id: "1" }, 0, [{ "@list": "ladders", id: "1" }], new Set()), null, "another list's row is never taken");
});

test("the map's page loads the Stamps panel and the tools hand it their write and choice", () => {
  const page = read("src/features/servermap/MapPage.tsx"), tools = read("src/features/servermap/tools/useMapTools.ts");
  assert.match(page, /lazy\(\(\) => import\("\.\/stamps\/StampsPanel"\)\)/);
  assert.match(tools, /choose: setMany,/);
  assert.match(tools, /write: both,/);
  const panel = read("src/features/servermap/stamps/StampsPanel.tsx");
  assert.match(panel, /LINK_RULE/, "the rule of what a copy may change is shown");
});
