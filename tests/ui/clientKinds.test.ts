// The client half of a server map's page: a switch for each kind with its count, portals shown and zones and named boxes
// by choice, the card of the place chosen, and when a new reading of the file lets it go. The rules are run; the hook
// reaches React, three.js and Tauri, so its wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { buildLayers, readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { cardOf, clientShown, clientSwitches, keptAfter, lookOf, rowOf } from "../../src/features/servermap/clientKinds.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const placed = (x: number) => ({ position: v(x, 0, x), forward: v(0, 0, 1), up: v(0, 1, 0) });
function doc(): WorldDoc {
  return {
    ...(readMapValue("world", {}) as WorldDoc),
    placements: [{ names: ["house.smod"], rows: [{ index: 0, placement: placed(1) }, { index: 0, placement: placed(2) }] }],
    effects: [{ ...placed(6), sequence: 3 }],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }],
    portals: [{ minimum: v(0, 0, 0), maximum: v(4, 4, 2), radius: 1, destinationMap: 7, faction: 2, destination: v(1, 2, 3) }],
    namedBoxes: [{ name: "inn", type: 2, minimum: v(1, 0, 1), maximum: v(3, 2, 3), angle: 0 }],
    musicZones: [{ asset: 0, minimum: v(0, 0, 0), maximum: v(1, 1, 1), angle: 0, originalValue: 0 }],
    npcs: [{ type: 1, id: 5, position: v(9, 0, 9) }],
  };
}

test("each kind has its switch with its count; portals and effects are shown, placed models' dots, zones and named boxes by choice", () => {
  const layers = buildLayers(doc(), [], null), shown = clientShown(layers, {});
  for (const id of ["effects", "sounds", "portals", "npcs"]) assert.equal(shown[id], true, id);
  for (const id of ["pl:0", "music", "soundZones", "boxes", "labels"]) assert.equal(shown[id], false, id);
  const switches = clientSwitches(layers, shown);
  assert.deepEqual(switches.map((s) => s.id), ["pl:0", "effects", "music", "sounds", "boxes", "portals", "npcs"], "only kinds the file has rows of");
  assert.deepEqual(switches.find((s) => s.id === "pl:0"), { id: "pl:0", name: "List 0", colour: "#c6a15b", count: 2, on: false });
  // A switch turned by hand stays.
  const turned = clientShown(layers, { portals: false, boxes: true });
  assert.equal(turned.portals, false);
  assert.equal(turned.boxes, true);
});

test("the card says the place's kind, row, name and values", () => {
  const d = doc(), layers = buildLayers(d, [], null);
  const card = cardOf(d, { layer: "portals", row: 0 }, layers, []);
  assert.equal(card?.kind, "Portals");
  assert.equal(card?.row, 0);
  assert.equal(card?.name, "Portal 0 → map 7");
  assert.ok(card?.values.some(([k]) => k === "Destination map"));
  assert.equal(cardOf(d, { layer: "pl:0", row: 1 }, layers, [])?.name, "house.smod");
  assert.equal(cardOf(d, { layer: "pl:0", row: 9 }, layers, []), null, "a row that is not there");
});

test("a new reading keeps the place chosen while its row is the same as shown, and lets it go otherwise", () => {
  const before = doc(), sel = { layer: "pl:0", row: 1 };
  assert.equal(keptAfter(sel, before, doc()), sel, "the same values");
  const moved = doc();
  moved.placements[0]!.rows[1] = { index: 0, placement: placed(3) };
  assert.equal(keptAfter(sel, before, moved), null, "changed by something else: it may be another place now");
  assert.equal(keptAfter(sel, moved, moved), sel, "the page's own move, saved, keeps it");
  const shorter = doc();
  shorter.placements[0]!.rows.pop();
  assert.equal(keptAfter(sel, before, shorter), null, "the row is gone");
  assert.equal(rowOf(before, { layer: "boxes", row: 0 }), before.namedBoxes[0]);
});

test("Look at it: a mark's place, a box's middle, turned about its minimum corner", () => {
  const d = doc();
  assert.deepEqual(lookOf(d, { layer: "npcs", row: 0 }), { at: v(9, 0, 9), size: 8 });
  assert.deepEqual(lookOf(d, { layer: "portals", row: 0 }), { at: v(2, 0, 1), size: 8 });
  d.namedBoxes[0] = { ...d.namedBoxes[0]!, minimum: v(0, 0, 0), maximum: v(20, 1, 0), angle: Math.PI / 2 };
  const turned = lookOf(d, { layer: "boxes", row: 0 });
  assert.ok(turned && Math.abs(turned.at.x) < 1e-9 && Math.abs(turned.at.z + 10) < 1e-9 && turned.size === 20);
});

test("the page's hook: kept switches, End's floor, the card and boxes picked only when the page asks", () => {
  const hook = read("src/features/servermap/useClientPlaces.ts");
  assert.match(hook, /useKept<Record<string, boolean>>\(CLIENT_KEPT, \{\}\)/);
  assert.match(hook, /snap, floor, \.\.\.handles,\n/, "End's floor reaches the handles");
  assert.match(hook, /mv\.pick\(x, down, boxes, byModel\)/, "boxes and models' bodies only when the page asks");
  assert.match(hook, /keptAfter\(s, was\.doc, doc\)/);
  // The card writes nothing itself: a number typed in it is a move of the handles' own hook (move3d `typedChange`).
  const card = read("src/features/servermap/ClientCard.tsx");
  assert.doesNotMatch(card, /invoke\(|mapEditApi|<input/, "no edit of its own");
  assert.match(card, /=> onMove\(\(was\) => typedChange\(was, field, text\)\)/, "worked out on the row in its turn");
  const typed = read("src/features/servermap/TypedNumber.tsx");
  assert.match(typed, /kept \|\| setText\(\(now\) => now \?\? text\)/, "a refused value comes back to its field");
  assert.doesNotMatch(typed, /useEffect|invoke\(/, "the field writes nothing and is never wiped by a render");
  assert.match(card, /key=\{of \+ "yaw"\}/, "the yaw's text is its place's too");
  assert.doesNotMatch(card, /useEffect/, "what is typed is never wiped by a render");
  assert.match(card, /key=\{of \+ k\}/, "a field's text never moves to another place");
  assert.match(hook, /const place = useMemo\(\(\) => \(sel && movable \? placeOf\(shownDoc, sel\) : null\), \[sel, movable, shownDoc\]\)/, "typed only where the handles move it");
});
