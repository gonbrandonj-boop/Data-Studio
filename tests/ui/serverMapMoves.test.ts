// Moving and turning on a server map's 3D page: the ring's and the drag's own code runs on a stand-in canvas, and what it
// writes is seen where Tauri's `invoke` sends it (window.__TAURI_INTERNALS__).
import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { arrowStep, floorAt, npcTurned, TURN_STEP } from "../../src/features/servermap/steps.ts";
import { rebind, reset } from "../../src/lib/keyBindings.ts";
import { gizmoOn, Turner, type TurnerArgs } from "../../src/features/servermap/useGizmo.ts";
import { tableWrite, useDrag } from "../../src/features/servermap/useDrag.ts";
import { layersOf, type Change, type Shape } from "../../src/features/servermap/shapes.ts";
import type { ServerMapView } from "../../src/lib/api.ts";

type Sent = { cmd: string; args: Record<string, unknown> };
const sent: Sent[] = [];
let answer: (cmd: string) => unknown = () => ({});
(globalThis as { window?: unknown }).window = Object.assign(new EventTarget(), {
  __TAURI_INTERNALS__: { invoke: async (cmd: string, args: Record<string, unknown>) => (sent.push({ cmd, args }), answer(cmd)) },
});
const win = (globalThis as unknown as { window: EventTarget }).window;
const settle = () => new Promise((r) => setTimeout(r, 0));
const event = <T extends object>(type: string, more: T) => Object.assign(new Event(type, { cancelable: true }), more);
const fakeCanvas = () => Object.assign(new EventTarget(), { style: {}, setPointerCapture() {}, releasePointerCapture() {}, getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600 }) }) as unknown as HTMLElement;

/** The page's side of the ring, with what it was told. */
function page(server: TurnerArgs["server"], over: Partial<TurnerArgs> = {}) {
  const writes: Change[] = [], said: string[] = [];
  const told = { refused: 0, locked: 0, resets: 0 };
  const args: TurnerArgs = {
    map: { floor: () => 3 }, server, setTurning: () => undefined, typing: () => false, refuse: () => void told.refused++, say: (w) => void said.push(w),
    lockedServer: () => void told.locked++, write: async (c) => (writes.push(c), true), reset: () => void told.resets++, ...over,
  };
  return { turner: new Turner(() => args), writes, said, told };
}
const NPC = { list: "npcs", row: 2, at: [1, 0, 1], angle: 1, free: true, name: "NPC 2" } as const;
const npc = (over: object = {}) => ({ ...NPC, ...over }) as unknown as NonNullable<TurnerArgs["server"]>;
const key = (name: string) => ({ key: name, code: name, ctrlKey: false, altKey: false, metaKey: false, preventDefault: () => undefined });

test("an arrow is one step along the camera's nearest quarter, ten with Shift; a turn to the left is the game's angle down", () => {
  assert.deepEqual(arrowStep("ArrowUp", false, 0), [0, 1]);
  assert.deepEqual(arrowStep("ArrowLeft", true, 0), [-10, 0]);
  assert.deepEqual(arrowStep("ArrowUp", false, Math.PI / 2 + 0.1), [-1, 0]);
  assert.equal(arrowStep("KeyX", false, 0), null);
  assert.equal(npcTurned(1, 0.25, false), 0.75);
  assert.equal(npcTurned(1, 0.25, true), 1 - TURN_STEP);
  assert.equal(floorAt([1, 5, 2], (_x, _z, below) => below), 6, "looked for from one step over it");
});

test("an NPC turns its first point's angle through the grid's row; only an NPC has the ring", () => {
  const a = page(npc());
  assert.deepEqual(a.turner.aim(), { at: [1, 0, 1], who: "npcs:2" });
  a.turner.done(0.25, false);
  assert.deepEqual(a.writes, [{ row: ["npcs", 2], edits: [{ path: ["points", 0, "angle"], text: "0.75" }] }]);
  assert.equal(page(npc({ list: "ladders" })).turner.aim(), null);
});

test("End puts the thing chosen on the floor under it", () => {
  const a = page(npc({ list: "portals", row: 1, at: [4, 9, 4], angle: null }));
  assert.equal(a.turner.key(key("End")), true);
  assert.deepEqual(a.writes, [{ row: ["portals", 1], edits: [{ path: ["y"], text: "3" }] }]);
  const hole = page(npc({ at: [4, 9, 4] }), { map: { floor: () => null } });
  hole.turner.key(key("End"));
  assert.deepEqual(hole.writes, []);
  assert.match(hole.said[0]!, /no ground under it/);
});

test("a locked row, a value typed and not saved, and an angle that is no number write nothing and say so", () => {
  const locked = page(npc({ free: false })), typing = page(npc(), { typing: () => true }), odd = page(npc({ angle: null }));
  for (const p of [locked, typing, odd]) p.turner.done(0.25, false);
  assert.deepEqual([locked.writes, typing.writes, odd.writes], [[], [], []]);
  assert.deepEqual([locked.told.locked, typing.told.refused, odd.said.length], [1, 1, 1]);
  assert.deepEqual([locked, typing, odd].map((p) => p.told.resets), [1, 1, 1], "the ring goes back");
});

test("the ring's drag is one change; Escape and a lost focus put it back and write nothing", () => {
  const camera = new THREE.PerspectiveCamera(50, 4 / 3, 0.1, 1000), p = page(npc());
  const g = gizmoOn(new THREE.Scene(), camera, fakeCanvas(), () => undefined, () => p.turner);
  const aim = p.turner.aim()!;
  g.put(aim.at, aim.who);
  const drag = () => {
    g.controls.dispatchEvent({ type: "mouseDown", mode: "rotate" });
    g.controls.object!.rotateY(0.5);
  };
  drag();
  win.dispatchEvent(event("keydown", { key: "Escape" }));
  drag();
  win.dispatchEvent(new Event("blur"));
  g.controls.dispatchEvent({ type: "mouseUp", mode: "rotate" });
  assert.deepEqual([p.writes.length, g.dragging()], [0, false]);
  g.reset();
  drag();
  g.controls.dispatchEvent({ type: "mouseUp", mode: "rotate" });
  assert.equal(p.writes.length, 1);
  assert.ok(Math.abs(Number(p.writes[0]!.edits[0]!.text) - 0.5) < 1e-6);
  g.reset();
  drag();
  g.dispose();
  assert.equal(p.writes.length, 1);
  assert.match(p.said[0]!, /NPC 2 was not turned: the map was read again during the drag/);
});

test("an area's drag moves it and its corner resizes it, each through the grid's row", async () => {
  const box = { x0: 10, z0: 10, x1: 30, z1: 30, y0: 0, y1: 5 };
  const view: ServerMapView = { size: 512, number: 1, editable: ["monster_areas"], areas: [{ text: "Area 0", box, count: 0, monsters: [] }], npcs: [], portals: [], respawns: [], ladders: [], named: [], issues: [] };
  const shape = () => layersOf(view, new Set(["monster_areas"]))[0]!.shapes[0]! as Shape;
  const columns = Object.keys(box).map((k) => ({ key: k })), cells = Object.values(box).map((n) => ({ text: String(n) }));
  answer = (cmd) => (cmd === "table_view" ? { count: 1, columns, rows: [{ cells }] } : { revision: 1 });
  const canvas = fakeCanvas(), floor = { field: true, floor: () => 0 };
  const write = tableWrite(9, view, { list: "monster_areas", row: 0 }, 1, async (run) => (await run(), true));
  const dragOn = async (from: [number, number], to: [number, number]) => {
    let drag: ReturnType<typeof useDrag> | null = null;
    const Probe = () => ((drag = useDrag({ view, map: floor, shape: shape(), handle: { current: null }, aim: (x) => ({ ray: { from: [x.clientX, 100, x.clientY], way: [0, -1, 0] }, pixel: 0.001 }), fresh: true, typing: () => false, refuse: () => assert.fail("refused"), locked: () => assert.fail("locked"), write })), null);
    renderToString(createElement(Probe));
    drag!.onDown({ button: 0, clientX: from[0], clientY: from[1], target: canvas, pointerId: 1 } as unknown as Parameters<NonNullable<typeof drag>["onDown"]>[0]);
    canvas.dispatchEvent(event("pointermove", { buttons: 1, clientX: to[0], clientY: to[1] }));
    canvas.dispatchEvent(event("pointerup", {}));
    for (let i = 0; i < 5; i++) await settle();
  };
  await dragOn([20, 20], [25, 22]);
  await dragOn([10, 10], [6, 4]);
  const set = sent.filter((s) => s.cmd === "table_set_fields").map((s) => s.args.edits);
  assert.deepEqual(set, [
    [{ path: ["x0"], text: "15" }, { path: ["x1"], text: "35" }, { path: ["z0"], text: "12" }, { path: ["z1"], text: "32" }],
    [{ path: ["x0"], text: "6" }, { path: ["z0"], text: "4" }],
  ]);
});

test("the key that puts a thing on the ground is the one in force; the ring's message is no key of the keyboard's", () => {
  const a = page(npc({ list: "portals", row: 1, at: [4, 9, 4], angle: null }));
  assert.equal(rebind("ground", { code: "KeyG", ctrl: true, shift: false, alt: false }), null);
  assert.equal(a.turner.ground(key("End")), false);
  assert.equal(a.turner.ground(key("KeyG")), false, "not without Ctrl");
  assert.equal(a.turner.ground(key("KeyE")), false, "the ring's message is `key`'s");
  assert.deepEqual(a.writes, []);
  assert.equal(a.turner.ground({ ...key("KeyG"), ctrlKey: true }), true);
  assert.deepEqual(a.writes, [{ row: ["portals", 1], edits: [{ path: ["y"], text: "3" }] }]);
  reset();
  assert.equal(a.turner.ground(key("End")), true);
});
