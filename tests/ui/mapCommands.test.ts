// Claude inside: the map tab's actions as one list of named commands (catalog.json, which --map-commands prints), a
// proposal read at the boundary, and each command made into the tools' own writes against the map as it is, refused
// with the tools' words where they would refuse. The panel's wiring is read: nothing applies unless approved.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { ServerMapView } from "../../src/lib/api.ts";
import { NO_DRAFT } from "../../src/lib/legacy/mapEditApi.ts";
import { checkCommand, parseProposal, type Catalog, type Command } from "../../src/features/servermap/commands/registry.ts";
import { compile, RUNS, serverPath, type Ctx } from "../../src/features/servermap/commands/compile.ts";
import { staleWhy } from "../../src/features/servermap/tools/serverRows.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const catalog = JSON.parse(read("src/features/servermap/commands/catalog.json")) as Catalog;
const mark = (x: number, z: number) => ({ text: "", x, y: 0, z });

function ctx(more: Partial<Ctx> = {}): Ctx {
  const view = {
    size: 100, number: 1, editable: ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"],
    areas: [{ text: "", box: { x0: 10, z0: 10, x1: 20, z1: 20, y0: 0, y1: 5 }, count: 1, monsters: [[1, 7]] }],
    npcs: [{ ...mark(30, 30), angle: 0, guard: false, path: [], kind: 1, id: 2 }],
    portals: [mark(50, 50), mark(55, 55)], respawns: [], ladders: [], named: [], issues: [],
  } as unknown as ServerMapView;
  const side = 33; // 4 units a sample over the map
  return {
    view, revision: 7, found: () => true, floor: { field: true, floor: () => 0 }, doc: null, file: null, read: "abc", draft: NO_DRAFT,
    terrain: { side, heights: new Float32Array(side * side), materials: new Uint8Array(side * side) }, walls: new Uint8Array(Math.ceil((100 * 100) / 8)), stamps: [],
    ...more,
  };
}
const cmd = (name: string, args: Record<string, unknown>): Command => {
  const c = checkCommand(catalog, { name, args });
  assert.ok(c.ok, c.ok ? "" : c.why);
  return c.command;
};

test("every command of the list is run by the studio, and the list is what the exe prints", () => {
  assert.deepEqual(catalog.commands.map((c) => c.name).sort(), [...RUNS].sort());
  for (const c of catalog.commands) {
    assert.ok(c.words.length > 10, c.name);
    for (const a of c.args) assert.ok(a.words && ["number", "text", "bool", "choice", "things", "points", "box"].includes(a.type), `${c.name}.${a.name}`);
  }
  assert.match(read("src-tauri/src/cli/map_cli.rs"), /include_str!\("\.\.\/\.\.\/\.\.\/src\/features\/servermap\/commands\/catalog\.json"\)/);
});

test("a proposal is read at the boundary: its size, title, plan and count of commands", () => {
  const ok = (commands: unknown[]) => JSON.stringify({ title: "Widen the road", plan: "Move the area east, then pin a note.", commands });
  assert.match(String(parseProposal(catalog, "x".repeat(catalog.limits.bytes + 1))), /at most/);
  assert.match(String(parseProposal(catalog, "{nope")), /not JSON/);
  assert.match(String(parseProposal(catalog, JSON.stringify({ title: "t", commands: [] }))), /plan/);
  assert.match(String(parseProposal(catalog, JSON.stringify({ title: "", plan: "p", commands: [{}] }))), /title/);
  assert.match(String(parseProposal(catalog, ok([]))), /1 to/);
  assert.match(String(parseProposal(catalog, ok(Array(catalog.limits.commands + 1).fill({ name: "note_add" })))), /1 to/);
  const p = parseProposal(catalog, ok([{ name: "note_add", args: { x: 1, z: 2, text: "here" } }, { name: "explode", args: {} }]));
  assert.ok(typeof p !== "string");
  assert.equal(p.plan, "Move the area east, then pin a note.");
  assert.ok(p.commands[0]!.ok);
  assert.ok(!p.commands[1]!.ok && /no command "explode"/.test(p.commands[1]!.why));
});

test("a command's arguments are of their kind and in range, and no other is taken", () => {
  const why = (name: string, args: unknown) => {
    const c = checkCommand(catalog, { name, args });
    return c.ok ? null : c.why;
  };
  assert.match(why("move", { things: [{ half: "server", list: "npcs", row: 0 }], dx: 1.5, dz: 0 })!, /whole/);
  assert.match(why("move", { things: [{ half: "server", list: "npcs", row: 0 }], dx: 99999, dz: 0 })!, /from -8192 to 8192/);
  assert.match(why("move", { things: [], dx: 1, dz: 0 })!, /list of rows/);
  assert.match(why("move", { things: [{ half: "both", list: "npcs", row: 0 }], dx: 1, dz: 0 })!, /half/);
  assert.match(why("move", { things: [{ half: "server", list: "../x", row: 0 }], dx: 1, dz: 0 })!, /list name/);
  assert.match(why("note_add", { x: 1, z: 1, text: "a", extra: 1 })!, /no argument "extra"/);
  assert.match(why("note_add", { x: 1, z: 1 })!, /text is missing/);
  assert.match(why("note_add", { x: 1, z: 1, text: "a".repeat(501) })!, /longer/);
  assert.match(why("terrain_stroke", { tool: "dig", points: [[1, 1]], size: 4, strength: 0.5 })!, /one of/);
  assert.match(why("terrain_stroke", { tool: "raise", points: [[1, Number.NaN]], size: 4, strength: 0.5 })!, /not a number/);
  assert.match(why("add_area", { list: "monster_areas", box: { x0: 5, z0: 5, x1: 5, z1: 9 } })!, /x1 above x0/);
  assert.equal(why("add_area", { list: "monster_areas", box: { x0: 5, z0: 5, x1: 9, z1: 9 } }), null);
  assert.match(why("note_add", { x: 1, z: 1, text: "one\ntwo" })!, /control character or a line break/);
  assert.match(why("set", { half: "server", list: "npcs", row: 0, field: "x", value: "1\u0000" })!, /control character/);
  assert.match(why("set", { half: "server", list: "npcs", row: 0, field: "x", value: "1\u2028" })!, /line break/);
  const box = { x0: 0, z0: 0, x1: 8192, z1: 8192 };
  assert.match(why("scatter", { rule: "r", list: "place2", model: "t", box, density: 1, spacing: 0, seed: 1 })!, /at most 5000/);
  assert.equal(why("scatter", { rule: "r", list: "place2", model: "t", box: { x0: 0, z0: 0, x1: 1000, z1: 1000 }, density: 5, spacing: 0, seed: 1 }), null);
  assert.equal(catalog.limits.places, 5000);
});

test("a server set takes only a plain path that the row has, and names the value it writes", () => {
  for (const bad of ["__proto__.x", "points.constructor", "prototype", "a-b", "a..b", "x.", "a b"]) assert.equal(typeof serverPath(bad), "string", bad);
  assert.deepEqual(serverPath("points.0.angle"), ["points", 0, "angle"]);
  const set = (field: string, more: Partial<Ctx> = {}) => compile(ctx(more), cmd("set", { half: "server", list: "npcs", row: 0, field, value: "12" }));
  assert.ok(!set("__proto__.polluted").ok);
  assert.equal(({} as Record<string, unknown>).polluted, undefined);
  const missing = set("nope", { found: () => false });
  assert.ok(!missing.ok && /has no value nope/.test(missing.why));
  const looking = set("x", { found: () => null });
  assert.ok(!looking.ok && /looked up/.test(looking.why));
  const asked: unknown[] = [];
  const ok = set("points.0.angle", { found: (...a) => (asked.push(a), true) });
  assert.ok(ok.ok && ok.effect.kind === "rows");
  assert.deepEqual(asked, [["npcs", 0, ["points", 0, "angle"]]]);
  assert.deepEqual(ok.effect.parts[0], { kind: "set", row: ["npcs", 0], edits: [{ path: ["points", 0, "angle"], text: "12" }] });
  assert.match(ok.about, /set to "12"/);
  assert.ok(!compile(ctx(), cmd("set", { half: "server", list: "npcs", row: 1, field: "x", value: "1" })).ok);
});

test("a client set is range-checked against the client's map: list, row and column", () => {
  const place = { position: { x: 1, y: 0, z: 1 }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } };
  const doc = { placements: [{ names: ["a.smod"], rows: [{ index: 0, placement: place }] }], maniRows: [], effects: [], objects: [], musicZones: [], soundZones: [], sounds: [], portals: [], namedBoxes: [], npcs: [] } as unknown as WorldDoc;
  const set = (list: string, row: number, field: string) => compile(ctx({ doc }), cmd("set", { half: "client", list, row, field, value: "3" }));
  const ok = set("pl:0", 0, "x");
  assert.ok(ok.ok && ok.effect.kind === "rows" && ok.effect.next);
  assert.deepEqual(ok.effect.next(NO_DRAFT).ops, [{ op: "set", list: "place0", row: 0, column: "x", value: "3" }]);
  assert.match(ok.about, /set to "3"/);
  assert.ok(set("place0", 0, "upY").ok);
  const row = set("place0", 1, "x");
  assert.ok(!row.ok && /no row 1/.test(row.why));
  const column = set("place0", 0, "colour");
  assert.ok(!column.ok && /no column "colour"/.test(column.why));
  const list = set("__proto__", 0, "x");
  assert.ok(!list.ok && /not a list/.test(list.why));
  assert.ok(!set("npcs", 0, "x").ok);
});

test("an effect carries what it was worked out on, and is refused on a map that changed since", () => {
  const raised = compile(ctx(), cmd("terrain_stroke", { tool: "raise", points: [[40, 40]], size: 8, strength: 1 }));
  assert.ok(raised.ok && raised.effect.kind === "rows" && raised.effect.next);
  assert.deepEqual(raised.effect.seen, { revision: 7, read: "abc" });
  assert.throws(() => raised.effect.next!({ ...NO_DRAFT, base: "older" }), /another reading/);
  assert.equal(staleWhy(raised.effect.seen, 7, "abc", null), null);
  assert.equal(staleWhy(raised.effect.seen, 7, "abc", "abc"), null);
  assert.match(staleWhy(raised.effect.seen, 8, "abc", null)!, /changed/);
  assert.match(staleWhy(raised.effect.seen, 7, "new", null)!, /changed/);
  assert.match(staleWhy(raised.effect.seen, 7, "abc", "older")!, /changed/);
  const hook = read("src/features/servermap/tools/useMapTools.ts");
  assert.match(hook, /seen && staleWhy\(seen, revisionOf\(l\.tableId\)/);
  // The table's half is written on the revision the effect was worked out on, which the gesture log keeps too.
  assert.match(hook, /const before = seen \? seen\.revision : revisionOf\(l\.tableId\);\s+const written = await writeServer\(parts, before\);/);
});

test("row commands make the tools' parts, and are refused with their words", () => {
  const moved = compile(ctx(), cmd("move", { things: [{ half: "server", list: "monster_areas", row: 0 }], dx: 5, dz: 0 }));
  assert.ok(moved.ok && moved.effect.kind === "rows");
  assert.equal(moved.effect.parts[0]!.kind, "set");
  assert.equal(moved.marks.rings.length, 1);
  const gone = compile(ctx(), cmd("move", { things: [{ half: "server", list: "npcs", row: 9 }], dx: 5, dz: 0 }));
  assert.ok(!gone.ok && /not on the map/.test(gone.why));
  const first = compile(ctx(), cmd("remove", { things: [{ half: "server", list: "portals", row: 0 }] }));
  assert.ok(!first.ok && /Only the last portals/.test(first.why));
  const last = compile(ctx(), cmd("remove", { things: [{ half: "server", list: "portals", row: 1 }] }));
  assert.ok(last.ok && last.effect.kind === "rows" && last.effect.parts[0]!.kind === "remove");
  const area = compile(ctx(), cmd("add_area", { list: "monster_areas", box: { x0: 40, z0: 40, x1: 50, z1: 48 } }));
  assert.ok(area.ok && area.effect.kind === "rows" && area.effect.parts[0]!.kind === "add");
  const off = compile(ctx(), cmd("add_area", { list: "monster_areas", box: { x0: 40, z0: 40, x1: 500, z1: 48 } }));
  assert.ok(!off.ok && /on the map/.test(off.why));
  const turned = compile(ctx(), cmd("turn", { things: [{ half: "server", list: "npcs", row: 0 }], degrees: 90 }));
  assert.ok(turned.ok && turned.effect.kind === "rows" && turned.effect.parts[0]!.kind === "set");
  const client = compile(ctx(), cmd("move", { things: [{ half: "client", list: "pl:0", row: 0 }], dx: 1, dz: 0 }));
  assert.ok(!client.ok && /client's map/.test(client.why));
});

test("the ground and the walls are worked out on copies; nothing of the map changes before an approval", () => {
  const c = ctx(), heights = c.terrain!.heights.slice();
  const raised = compile(c, cmd("terrain_stroke", { tool: "raise", points: [[40, 40], [60, 40]], size: 8, strength: 1 }));
  assert.ok(raised.ok && raised.effect.kind === "rows" && raised.effect.next);
  assert.deepEqual(c.terrain!.heights, heights, "the map's own heights are not touched");
  const after = raised.effect.next(NO_DRAFT);
  assert.equal(after.ops.length, 1);
  assert.equal(after.ops[0]!.op, "ground");
  assert.equal(after.base, "abc");
  const painted = compile(c, cmd("paint_slot", { points: [[40, 40]], size: 8, slot: 2 }));
  assert.ok(painted.ok);
  assert.equal(c.terrain!.materials.some((m) => m !== 0), false);
  const walled = compile(c, cmd("wall_paint", { points: [[10, 10], [12, 10]], radius: 0, wall: true }));
  assert.ok(walled.ok && walled.effect.kind === "walls");
  assert.deepEqual(walled.effect.wall, [1010, 1011, 1012]);
  const open = compile(c, cmd("wall_paint", { points: [[10, 10]], radius: 0, wall: false }));
  assert.ok(!open.ok && /changes nothing/.test(open.why));
  const rule = compile(c, cmd("scatter", { rule: "trees", list: "place2", model: "tree.smod", box: { x0: 10, z0: 10, x1: 60, z1: 60 }, density: 10, spacing: 2, seed: 7 }));
  assert.ok(rule.ok && rule.effect.kind === "rows");
  const again = compile(c, cmd("scatter", { rule: "trees", list: "place2", model: "tree.smod", box: { x0: 10, z0: 10, x1: 60, z1: 60 }, density: 10, spacing: 2, seed: 7 }));
  assert.ok(again.ok && again.effect.kind === "rows");
  assert.deepEqual(again.effect.next!(NO_DRAFT), rule.effect.next!(NO_DRAFT), "a seed gives the same places each time");
  const noField = compile(ctx({ terrain: null }), cmd("road_line", { line: "road 1", points: [[1, 1], [9, 9]], width: 6, depth: 0 }));
  assert.ok(!noField.ok && /no field/.test(noField.why));
});

test("atmosphere, stamps and notes", () => {
  const noClient = compile(ctx(), cmd("atmosphere_set", { list: "fog", row: 0, column: "start", value: 10 }));
  assert.ok(!noClient.ok && /client's map/.test(noClient.why));
  const missing = compile(ctx(), cmd("stamp_drop", { stamp: "Camp", x: 10, z: 10 }));
  assert.ok(!missing.ok && /no stamp "Camp"/.test(missing.why));
  const note = compile(ctx(), cmd("note_add", { x: 10, z: 10, text: "Check the bridge" }));
  assert.ok(note.ok && note.effect.kind === "note" && note.effect.text === "Check the bridge");
  assert.match(note.about, /at 10, 10: "Check the bridge"/);
  const rule = compile(ctx(), cmd("scatter", { rule: "trees", list: "place2", model: "tree.smod", box: { x0: 10, z0: 10, x1: 60, z1: 60 }, density: 10, spacing: 2, seed: 7 }));
  assert.ok(rule.ok && /of tree\.smod/.test(rule.about));
});

test("the panel applies only on approval, through the tools' own write, and the page loads it lazily", () => {
  const panel = read("src/features/servermap/commands/ProposalsPanel.tsx");
  assert.equal(panel.match(/tools\.write\(/g)?.length, 1);
  assert.equal(panel.match(/wallsApi\.paint\(/g)?.length, 1);
  assert.equal(panel.match(/worldApi\.noteAdd\(/g)?.length, 1);
  const approve = panel.slice(panel.indexOf("const approve = async"), panel.indexOf("// Approve all"));
  for (const call of ["tools.write(", "wallsApi.paint(", "worldApi.noteAdd("]) assert.ok(approve.includes(call), call);
  assert.match(panel, /p\.tools\.ready\(\)/);
  assert.match(approve, /if \(!current \|\| !c\?\.ok \|\| busy \|\| !p\.fresh\) return false/);
  assert.match(approve, /tools\.write\(e\.parts, e\.next, about, e\.seen\)/);
  assert.equal(panel.match(/disabled=\{busy \|\| all \|\| !p\.fresh/g)?.length, 2, "both Approve buttons wait for the map");
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /const ProposalsPanel = lazy\(\(\) => import\("\.\/commands\/ProposalsPanel"\)\)/);
  assert.doesNotMatch(page, /from "\.\/commands\//);
});
