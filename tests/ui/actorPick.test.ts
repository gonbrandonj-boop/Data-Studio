import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { GameViewHit } from "../../src/lib/api.ts";
import { candidates, Keys, keyed, nearest, type ActorRows } from "../../src/features/gameview/actors.ts";
import { ActorLists, CATCHING_UP, OPEN_SERVER_MAP } from "../../src/features/gameview/actorPick.ts";
import { hoverLabel } from "../../src/features/gameview/gameView.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const SIZE = 256;
const npc = (x: number): ActorRows["npcs"][number] => ({ x, y: 0, z: 5, angle: 0, kind: 1, id: 1 });
const rows = (revision: number, npcs: ActorRows["npcs"], areas: ActorRows["areas"] = []): ActorRows => ({ revision, size: SIZE, walls: new Uint8Array((SIZE * SIZE) / 8), areas, npcs });
const hit = (key: number, actors: number): GameViewHit => ({ list: 255, kind: "npc", row: 0, key, actors, model: "npc.SMOD", center: [0, 0, 0], radius: 1 });
/** The list built from `r` with `keys`, sent and its key of the NPC standing at `x`. */
function send(lists: ActorLists, keys: Keys, r: ActorRows) {
  const built = keyed(nearest(candidates(r).all, [0, 0]), keys)!;
  const list = lists.sent(r.revision, built.table);
  return { list, keyAt: (x: number) => built.actors.find((a) => a.x === x)!.key };
}

test("delete NPC row 2, pick the old pixel before the list is installed: nothing; after it the right row, never the next", () => {
  const lists = new ActorLists(), keys = new Keys();
  const first = send(lists, keys, rows(1, [10, 20, 30, 40].map(npc)));
  assert.equal(lists.installed(first.list), true);
  assert.deepEqual(lists.pick(hit(first.keyAt(40), first.list), 1), { list: "npcs", row: 3, k: 0 });
  // row 2 (x 30) deleted: the NPC at 40 is row 2 now
  const second = send(lists, keys, rows(2, [10, 20, 40].map(npc)));
  assert.equal(lists.pick(hit(first.keyAt(40), first.list), 2), CATCHING_UP, "the old pixel, before the new list is installed");
  lists.installed(second.list);
  assert.deepEqual(lists.pick(hit(second.keyAt(40), second.list), 2), { list: "npcs", row: 2, k: 0 });
  assert.equal(lists.pick(hit(first.keyAt(40), first.list), 2), CATCHING_UP, "a hit of the older list");
});

test("a refused list leaves the newest installed list as it was; a hit carrying an older or a waiting list's number selects nothing", () => {
  const lists = new ActorLists(), keys = new Keys(), r = rows(1, [npc(10), npc(20)]);
  const a = send(lists, keys, r);
  lists.installed(a.list);
  const b = send(lists, keys, r);
  assert.equal(lists.pick(hit(a.keyAt(20), a.list), 1), CATCHING_UP, "a newer list is waiting");
  assert.equal(lists.pick(hit(b.keyAt(20), b.list), 1), CATCHING_UP, "the waiting list's own number");
  lists.refused(b.list);
  assert.equal(lists.newest, a.list);
  assert.deepEqual(lists.pick(hit(a.keyAt(20), a.list), 1), { list: "npcs", row: 1, k: 0 });
  assert.equal(lists.installed(a.list - 1), false, "the newest installed only rises");
  assert.equal(lists.pick(hit(a.keyAt(20), a.list), 2), CATCHING_UP, "the view's revision moved");
  assert.equal(lists.pick({ ...hit(a.keyAt(20), a.list), list: 3 }, 1), null, "a placement is not an actor");
});

test("list 255 selects npcs or monster_areas", () => {
  const lists = new ActorLists(), keys = new Keys();
  const area = { box: { x0: 10, z0: 10, x1: 20, z1: 20, y0: 0, y1: 5 }, count: 2, monsters: [[2, 4]] as [number, number][] };
  const built = keyed(candidates(rows(1, [npc(50)], [area, area])).all, keys)!;
  lists.installed(lists.sent(1, built.table));
  const monster = built.actors.filter((a) => a.kind === "monster").at(-1)!;
  assert.deepEqual(lists.pick({ ...hit(monster.key, 1), kind: "monster" }, 1), { list: "monster_areas", row: 1, k: 1 });
  assert.deepEqual(lists.pick(hit(built.actors[0]!.key, 1), 1), { list: "npcs", row: 0, k: 0 });
});

test("a monster or NPC under the pointer is named as one, with its row when the newest list knows it", () => {
  const h = hit(1, 1);
  assert.equal(hoverLabel(h), "NPC: npc.SMOD");
  assert.equal(hoverLabel({ ...h, kind: "monster" }, { row: 4, k: 2 }), "Monster 2 of monster area 4: npc.SMOD");
  assert.equal(hoverLabel(h, { row: 3, k: 0 }), "NPC row 3: npc.SMOD");
});

test("the old-client page's card says to open the server map; the pages show the tool's words as given", () => {
  assert.equal(OPEN_SERVER_MAP, "Open the server map to edit it");
  const legacy = read("src/features/legacy/LegacyMap3D.tsx"), page = read("src/features/servermap/MapPage.tsx"), hook = read("src/features/gameview/useGameActors.ts");
  assert.match(legacy, /useGameActors\(/);
  assert.match(page, /useGameActors\(/);
  assert.match(hook, /errorMessage\(e\)/, "a refused list (an older tool: OLD_TOOL) is said in the backend's words");
  assert.match(hook, /useKept<boolean>\("game-view:actors", false\)/, "the switch starts off");
  assert.match(read("src/features/gameview/GameViewBar.tsx"), /Monsters and NPCs/);
  assert.match(page, /at=\{actorChosen === CATCHING_UP \? null : ga\.known\(gv\.card\)\}/, "no row beside \"catching up\"");
});
