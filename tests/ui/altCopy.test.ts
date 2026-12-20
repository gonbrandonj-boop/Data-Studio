// Alt held when a move drag starts ("duplicate and move"): the thing stays where it is and a copy of it goes where the
// drag ends, as one undo step of each half; a copy that cannot be made is refused in words and nothing changes; a drag
// without Alt is what it was. The rules are run (tools/altCopy.ts); the wiring of the hooks and the page is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { ServerMapView } from "../../src/lib/api.ts";
import { NO_DRAFT, redoStep, undoStep, type MapDraft } from "../../src/lib/legacy/mapEditApi.ts";
import { moveInTurn, OTHER_READING, TAKEN_OUT, withBoxes } from "../../src/features/legacy/move3d.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";
import { copiedRows, movedRows } from "../../src/features/servermap/tools/serverRows.ts";
import { copyLinks, copyRow, copyStep, copyWhy, movesWhole, NEEDS_3D, pairs, placeCopied } from "../../src/features/servermap/tools/altCopy.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const flat = { field: true, floor: () => 0 };
const mark = (x: number, z: number) => ({ text: "", x, y: 0, z });

function view(editable = ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"]): ServerMapView {
  return {
    size: 100, number: 1, editable,
    areas: [{ text: "", box: { x0: 10, z0: 10, x1: 20, z1: 20, y0: 0, y1: 5 }, count: 1, monsters: [[1, 7]] }],
    npcs: [{ ...mark(30, 30), angle: 0, guard: true, path: [[30, 0, 30], [40, 0, 30]], kind: 1, id: 2 }],
    portals: [mark(50, 50)], respawns: [{ text: "", boxes: [{ x0: 0, z0: 0, x1: 4, z1: 4, y0: 0, y1: 0 }] }], ladders: [mark(60, 60)], named: [], issues: [],
  } as unknown as ServerMapView;
}

const v3 = (x: number, y: number, z: number) => ({ x, y, z });
const at = (x: number) => ({ position: v3(x, 7, x), forward: v3(0, 0, 1), up: v3(0, 1, 0) });
function doc(): WorldDoc {
  return {
    kind: "world", field: true, extent: 100, layers: [], water: "", layout: "", maniAssets: [], maniRows: [], effectFile: "", effects: [{ position: v3(1, 0, 1), forward: v3(0, 0, 1), up: v3(0, 1, 0), sequence: 0 }],
    placements: [{ names: ["house.smod"], rows: [{ index: 0, placement: at(1) }, { index: 0, placement: at(2) }] }],
    objects: [{ model: "ladder.smod", placement: at(60) }], musicAssets: [], musicZones: [], soundAssets: [], soundZones: [], sounds: [{ asset: 0, center: v3(5, 0, 5), radius: 1 }],
    portals: [{ minimum: v3(49, 0, 49), maximum: v3(51, 2, 51), radius: 0, destinationMap: 0, faction: 0, destination: v3(0, 0, 0) }],
    namedBoxes: [], npcs: [{ type: 1, id: 2, position: v3(30, 0, 30) }], skyClouds: [], colors: [], fogStart: 0, fogEnd: 0,
  };
}
const POSITION = /^(x|y|z|[xyz][01])$/;

test("a server row: the copy is the row made again after the last, by the drag's step; the row itself is not written", () => {
  for (const row of [{ list: "monster_areas", row: 0 }, { list: "portals", row: 0 }, { list: "ladders", row: 0 }, { list: "respawn_areas", row: 0 }] as const) {
    const parts = copiedRows(view(), [row], 3, -2, flat);
    assert.ok(Array.isArray(parts), row.list);
    assert.equal(parts.length, 1, "one part: one undo step of the table");
    const [copy] = parts;
    assert.deepEqual([copy!.kind, (copy as { list: unknown }).list, (copy as { duplicate: unknown }).duplicate], ["add", [row.list], row.row], "the session copies the whole row: every value but those set here is the row's");
    assert.ok(copy!.kind === "add" && copy.edits.length > 0 && copy.edits.every((e) => POSITION.test(String(e.path.at(-1)))), "only its place is set");
    assert.ok(!parts.some((p) => p.kind === "set"), "nothing is written into the row that was dragged: it stays where it was");
  }
  // A guard goes with every point of its way; a drag without Alt writes the row and adds none.
  const guard = copiedRows(view(), [{ list: "npcs", row: 0 }], 3, 0, flat);
  assert.ok(Array.isArray(guard) && guard[0]!.kind === "add" && guard[0].edits.map((e) => e.path.join(".")).join() === "points.0.x,points.1.x");
  assert.deepEqual(movedRows(view(), [{ list: "portals", row: 0 }], 3, 0, flat).map((p) => p.kind), ["set"], "a plain drag is a move of the row");
});

test("a server row that cannot be added: refused in words, no part to write", () => {
  const refused = copiedRows(view(["npcs"]), [{ list: "portals", row: 0 }], 3, 0, flat);
  assert.equal(typeof refused, "string");
  assert.match(refused as string, /portals of this map cannot be added to here/);
});

test("Alt copies where a drag moves the whole shape: not at a corner block (a resize) or a later point of a guard's way", () => {
  assert.equal(movesWhole({ corner: null }), true);
  assert.equal(movesWhole({ corner: 2 }), false);
  assert.equal(movesWhole({ corner: null, point: 1 }), false);
  assert.equal(movesWhole(null), false);
});

test("a client place: one edit adds the copy where the drag ends; the row dragged keeps every value; one Undo, one Redo", () => {
  const d = doc(), sel = { layer: "pl:0", row: 1 };
  const by = copyStep(at(2), { dx: 3.25, dy: 0, dz: -1.5, turn: 0 });
  assert.deepEqual(by, { x: 3.25, y: 0, z: -1.5 });
  const out = placeCopied(d, "sha", sel, by)(NO_DRAFT);
  assert.equal(out.ops.length, 1);
  assert.deepEqual(out.ops[0], { op: "add", list: "place0", name: "house.smod", like: null, place: [5.25, 7, 0.5, 0, 0, 1, 0, 1, 0] });
  assert.equal(out.base, "sha");
  const after = withBoxes(d, out.ops);
  assert.deepEqual(after.placements[0]!.rows.slice(0, 2), d.placements[0]!.rows, "the rows that were there are as they were");
  assert.equal(copyRow(after, "pl:0"), 2, "the copy is the last of its list: it is the one selected");
  assert.deepEqual(after.placements[0]!.rows[2], { index: 0, placement: { position: v3(5.25, 7, 0.5), forward: v3(0, 0, 1), up: v3(0, 1, 0) } }, "the same file and facing, at the new place and the row's own height");
  const undone = undoStep(out);
  assert.deepEqual(undone.ops, [], "Undo takes the copy out, and the row was never moved");
  assert.deepEqual(redoStep(undone).ops, out.ops, "Redo puts the copy back where it was dropped");
  // Ctrl (or the Snap switch): the copy ends on whole steps, as a move does.
  assert.deepEqual(copyStep(at(2), { dx: 3.25, dy: 0, dz: -1.6, turn: 0, snap: true }), { x: 3, y: 0, z: -2 });
});

test("a client NPC or portal on a page of its own: the row added and its place are one step", () => {
  const d = doc();
  const npc = placeCopied(d, "sha", { layer: "npcs", row: 0 }, { x: 4, y: 0, z: 0 })(NO_DRAFT);
  assert.deepEqual(npc.ops.map((o) => o.op), ["appendRow", "set"]);
  assert.deepEqual(npc.joined, [1]);
  const after = withBoxes(d, npc.ops);
  assert.deepEqual(after.npcs, [{ type: 1, id: 2, position: v3(30, 0, 30) }, { type: 1, id: 2, position: v3(34, 0, 30) }], "its type and id are the row's; the row stays");
  assert.equal(copyRow(after, "npcs"), 1);
  assert.deepEqual(undoStep(npc).ops, []);
  const portal = withBoxes(d, placeCopied(d, "sha", { layer: "portals", row: 0 }, { x: 0, y: 0, z: 5 })(NO_DRAFT).ops);
  assert.deepEqual([portal.portals[0], portal.portals[1]!.minimum, copyRow(portal, "portals")], [d.portals[0], v3(49, 0, 54), 1]);
  assert.equal(copyRow(withBoxes(d, placeCopied(d, "sha", { layer: "objects", row: 0 }, { x: 1, y: 0, z: 0 })(NO_DRAFT).ops), "objects"), 1);
});

test("the copy is worked out on the row as the edits before it leave it", () => {
  const d = doc(), sel = { layer: "pl:0", row: 0 };
  const moved = moveInTurn(d, "sha", sel, { dx: 10, dy: 0, dz: 0, turn: 0 })(NO_DRAFT);
  const out = placeCopied(d, "sha", sel, { x: 1, y: 0, z: 0 })(moved);
  assert.deepEqual(out.ops.length, 2);
  assert.deepEqual((out.ops[1] as { place: number[] }).place.slice(0, 3), [12, 7, 1], "from where the move before it put the row");
  assert.deepEqual(undoStep(out).ops, moved.ops, "Undo takes the copy alone: the move before it is another step");
});

test("a client copy that cannot be made is refused in words and the tab's edits are as they were", () => {
  const d = doc();
  // The client keeps the count of these in its file.
  for (const layer of ["sounds", "mani", "soundZones"]) {
    assert.match(copyWhy(d, "sha", { layer, row: 0 }, false) ?? "", /keep their count/, layer);
    assert.throws(() => placeCopied(d, "sha", { layer, row: 0 }, { x: 1, y: 0, z: 0 })(NO_DRAFT), /keep their count/, layer);
  }
  // An effect row is copied like a placed model's: the game keeps no count of them (FORMAT_SPEC.md, section 7).
  for (const layer of ["pl:0", "objects", "npcs", "portals", "effects"]) assert.equal(copyWhy(d, "sha", { layer, row: 0 }, false), null, layer);
  assert.match(copyWhy(d, "sha", { layer: "pl:0", row: 9 }, false) ?? "", /names no file/, "a row that is not there");
  // One thing with a server map's row, and no tool row to copy both halves: the client's half is never copied alone.
  assert.deepEqual(["npcs", "portals", "objects", "pl:0", "sounds"].map(pairs), [true, true, true, false, false]);
  assert.equal(copyWhy(d, "sha", { layer: "npcs", row: 0 }, true), NEEDS_3D);
  // The tab's edits take a file out, or began on another reading: no row is added to them.
  const before: MapDraft = { ...NO_DRAFT, base: "sha", ops: [{ op: "delete", list: "place0", at: 0 }] };
  assert.throws(() => placeCopied(d, "sha", { layer: "pl:0", row: 0 }, { x: 1, y: 0, z: 0 })(before), new RegExp(TAKEN_OUT.slice(0, 30)));
  assert.throws(() => placeCopied(d, "sha", { layer: "pl:0", row: 0 }, { x: 1, y: 0, z: 0 })({ ...NO_DRAFT, base: "other" }), new RegExp(OTHER_READING.slice(0, 30)));
  assert.equal(before.ops.length, 1, "a refused copy leaves the list as it was");
});

test("a drag without Alt is the move it was", () => {
  const d = doc(), out = moveInTurn(d, "sha", { layer: "pl:0", row: 1 }, { dx: 3, dy: 0, dz: 0, turn: 0 })(NO_DRAFT);
  assert.deepEqual(out.ops, [{ op: "set", list: "place0", row: 1, column: "x", value: "5" }]);
  const hook = read("src/features/legacy/useMove3D.ts"), gestures = read("src/features/servermap/tools/gestures.ts");
  assert.match(hook, /const copies = x\.altKey && typeof grip === "string" && !grip\.startsWith\("r"\);/, "Alt copies on a handle that moves the place: its rings and the size dots work as without Alt");
  assert.match(hook, /copies \? copy\(sel, copyStep\(was, change\)\) : send\(sel, change\)/);
  assert.match(gestures, /copies \? a\.copyAll\(step\.x, step\.z\) : a\.moveAll\(step\.x, step\.z\)/);
  assert.match(gestures, /const held = at\.move, copies = x\.altKey;/);
  assert.deepEqual(read("src/features/servermap/useDrag.ts").match(/.*altKey.*/g), ["    if (!step || x.ctrlKey || x.altKey || x.metaKey) return;"], "the server shape's own drag knows no Alt (its arrow keys only step without it): the tool row takes an Alt press on the shape before it");
});

test("the wiring: Alt on a handle is the handle's press, elsewhere the camera's; both halves are copied by the tool row", () => {
  const page = read("src/features/servermap/MapPage.tsx"), tools = read("src/features/servermap/tools/useMapTools.ts"), hook = read("src/features/legacy/useMove3D.ts"), gestures = read("src/features/servermap/tools/gestures.ts");
  assert.match(page, /if \(g\.hot\(\) \|\| cp\.mv\.holds\(x\) \|\| t\.holds\(x\)\) return false;\n\s+x\.stopPropagation\(\);/, "the press is left alone, not stopped, before the camera takes it");
  assert.match(page, /onPointerDownCapture=\{\(x\) => orbit\(x\) \|\| \(cp\.mv\.pointer\.onPointerDownCapture\(x\), x\.isPropagationStopped\(\) \|\| t\.onPointerDownCapture\(x\)\)\}/);
  assert.match(read("src/features/servermap/useGizmo.ts"), /hot: \(\) => !!gizmo\.current\?\.controls\.axis,/);
  // The tool row's copy is Duplicate's own write (`pasteBy`): both halves, or neither, as one step of the gesture log.
  assert.match(tools, /const made = await pasteBy\(\{ x: dx, y: 0, z: dz \}, \{ picks: l\.client\.doc \? withHalves\(all, l\.view, l\.client\.doc\) : \[\.\.\.all\] \}\);/);
  assert.match(tools, /if \(\(!dx && !dz\) \|\| !l\.view\) return false;/, "a drag that ends where it began makes no copy");
  assert.match(tools, /if \(!\(await both\(parts, next, `\$\{from\.picks\.length\} thing\$\{from\.picks\.length === 1 \? "" : "s"\} added`\)\)\) return null;/);
  assert.match(tools, /copyLinks\.set\(id, \(dx, dz, all\) => copyAll\(dx, dz, all\)\);/);
  assert.match(tools, /copyLinks\.delete\(id\)/);
  // With Alt the server shape chosen is held where a drag moves it whole, before useDrag would move the row itself.
  assert.match(gestures, /if \(s && grip && x\.altKey && movesWhole\(grip\)\) return \{ move: \{ x: grip\.at\[0\], y: grip\.at\[1\], z: grip\.at\[2\] \}, ray: aimed\.ray \};/);
  assert.match(gestures, /a\.mode in DRAWN\) \? l\.aim\(x\) : null/, "no handle while a box is drawn: Alt is the camera's there");
  // A client place: a thing that is one with a server row goes through the page's tool row, else it is one edit of the tab's list.
  assert.match(hook, /const noCopy = \(sel: MapSel\) => copyWhy\(doc, read, sel, halved\(sel\.layer\) && !copyLinks\.has\(mapTable!\)\);/);
  assert.match(hook, /const why = noCopy\(sel\), link = halved\(sel\.layer\) \? copyLinks\.get\(mapTable!\) : undefined;\n\s+if \(why\) return \(toast\("warn", `No copy was made: \$\{why\}`, "message"\), false\);/);
  assert.match(hook, /const why = copies && !shownOp \? noCopy\(sel\) : null;\n\s+if \(why\) return \(toast\("warn", `No copy was made: \$\{why\}`, "message"\), end\(false\)\);/, "refused as the drag begins: nothing moves");
  assert.match(hook, /\(stays \? doc : shown, \{ layer, row \}\)/, "the row's handles stay where it is while its copy is dragged");
  assert.match(hook, /await edit\(placeCopied\(file, read, sel, by\), "No copy was made: "\)/);
  assert.match(hook, /if \(made === "client"\) onSelect\(\{ layer: sel\.layer, row: copyRow\(withBoxes\(file, store\.get\(\)\.ops\), sel\.layer\) \}\);/, "the copy is the one selected");
  assert.equal(copyLinks.size, 0);
});
