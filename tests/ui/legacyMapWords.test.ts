// What an old client's map page says of portals and named boxes is what the official games do. The page's environment cards reach React, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { buildLayers, describe, readMapValue, type WorldDoc } from "../../src/features/world/mapModel.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = { x: 0, y: 0, z: 0 };
const portal = { minimum: v, maximum: v, radius: Math.PI / 2, destinationMap: 303, faction: -1, destination: v };
const world = (extra: object) =>
  readMapValue("world", { portals: [{ ...portal, ...extra }], namedBoxes: [{ minimum: v, maximum: v, angle: 0, name: "Gate", type: 2 }] }) as WorldDoc;
const rows = (doc: WorldDoc) => new Map(describe(doc, { layer: "portals", row: 0 }, [])!.values);

test("an old client's portal shows its turn in degrees, its levels and its whole map number", () => {
  const old = rows(world({ minLevel: 1, maxLevel: 60 }));
  assert.match(old.get("Turn of its effect")!, /\(90°\)/);
  assert.equal(old.get("Levels"), "1 to 60");
  assert.equal(old.get("Destination map"), "303");
  assert.equal(old.has("Radius"), false);
});

test("the named boxes and the environment cards say what the official game does", () => {
  assert.match(buildLayers(world({ minLevel: 1, maxLevel: 60 }), [], null).find((l) => l.id === "boxes")!.note!, /entry picture/);
  const page = read("src/features/legacy/LegacyMap.tsx");
  assert.match(page, /buildLayers\(doc, lists, zoneMap\)/);
  assert.match(page, /<WorldEnvironment /);
});
