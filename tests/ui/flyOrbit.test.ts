// Flying in the old-client page's 3D view, as on the world map page (gameview/flyCamera.ts), beside its left-drag orbit
// (OrbitControls). flyCamera and OrbitControls are run on a canvas that only takes events; the viewport and the page reach
// React and WebGL, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { flyCamera } from "../../src/features/gameview/flyCamera.ts";
import { flyOrbit, place } from "../../src/features/gameview/flyOrbit.ts";
import { rebind, reset } from "../../src/lib/keyBindings.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const near = (a: number, b: number, by: number, what: string) => assert.ok(Math.abs(a - b) <= by, `${what}: ${a}, not ${b}`);

/** The viewport's camera, controls and flying, seen from `at` towards `to`. `ground`: how far the ground is, or none. */
function view(at: [number, number, number], to: [number, number, number], ground: () => number | null = () => null) {
  const global = globalThis as unknown as { window: EventTarget; WheelEvent: object };
  global.window = new EventTarget();
  global.WheelEvent = { DOM_DELTA_PIXEL: 0 };
  const canvas = Object.assign(new EventTarget(), { clientHeight: 500, setPointerCapture: () => undefined, focus: () => undefined });
  const camera = new THREE.PerspectiveCamera(45, 1, 0.5, 100000);
  camera.rotation.order = "YXZ";
  const controls = new OrbitControls(camera);
  controls.enableDamping = true;
  controls.dampingFactor = 0.12;
  camera.position.set(...at);
  controls.target.set(...to);
  controls.update();
  const follow = flyOrbit(controls, camera, ground);
  const fly = flyCamera(canvas as unknown as HTMLCanvasElement, camera, () => 100, follow);
  const send = (type: string, more: object) => void canvas.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), more));
  return {
    canvas, camera, controls, fly, follow, send,
    /** The picture, as the camera's place and turn. */
    seen: () => ({ at: camera.position.clone(), turn: camera.quaternion.clone() }),
    /** Frames with nothing pressed. */
    rest: (frames = 60) => {
      for (let i = 0; i < frames; i++) controls.update();
    },
  };
}
type View = ReturnType<typeof view>;
function stays(v: View, was: ReturnType<View["seen"]>, what: string) {
  near(v.camera.position.distanceTo(was.at), 0, 1e-3, `${what}, moved`);
  near(v.camera.quaternion.angleTo(was.turn), 0, 1e-3, `${what}, turned`);
}
const look = (v: View, across: number, down: number) => {
  v.send("lostpointercapture", {}); // the button of the look before is let go
  v.send("pointerdown", { button: 2, buttons: 2, clientX: 0, clientY: 0, pointerId: 1 });
  v.send("pointermove", { buttons: 2, clientX: across, clientY: down });
};

test("the camera stays where a look and a flight leave it, and the orbit goes on from there", () => {
  const v = view([0, 300, 400], [0, 0, 0]);
  look(v, 200, -60);
  near(v.camera.rotation.y, -0.6, 1e-3, "looked to the right");
  let was = v.seen();
  v.rest();
  stays(v, was, "after the look");
  v.send("keydown", { code: "KeyW" });
  assert.equal(v.fly.step(0.1), true);
  v.follow();
  assert.ok(v.camera.position.distanceTo(was.at) > 5, "flown");
  v.send("keyup", { code: "KeyW" });
  assert.equal(v.fly.step(0.1), false, "nothing is drawn when no key is held");
  was = v.seen();
  v.rest();
  stays(v, was, "after the flight");
  // The orbit's centre is in the middle of the picture, and turning about it keeps it there.
  const centre = v.controls.target.clone().project(v.camera);
  near(Math.hypot(centre.x, centre.y), 0, 1e-3, "the centre");
  v.controls.rotateLeft(0.01);
  assert.ok(v.camera.position.distanceTo(was.at) < 10, "the first step of an orbit is a small one");
});

test("a glide of the orbit that a look ends does not go on under it", () => {
  const v = view([0, 300, 400], [0, 0, 0]);
  v.controls.rotateLeft(0.5); // the damping spreads it over the frames after
  look(v, 10, 0);
  const was = v.seen();
  v.rest();
  stays(v, was, "after the look");
});

test("straight down and straight up keep the way the picture is turned", () => {
  for (const down of [5000, -5000]) {
    const v = view([0, 300, 400], [0, 0, 0]);
    look(v, 300, 0);
    look(v, 0, down);
    near(Math.abs(v.camera.rotation.x), Math.PI / 2, 1e-3, "straight");
    near(v.camera.rotation.y, -0.9, 1e-3, "turned");
    const was = v.seen();
    v.rest();
    stays(v, was, "at rest");
  }
});

test("Look straight down: north is up, whatever glide was going on, and a look from there has no roll", () => {
  const v = view([400, 300, 0], [0, 0, 0]);
  v.controls.rotateLeft(0.5);
  place(v.controls, new THREE.Vector3(512, 2000, -512 + 1e-3), new THREE.Vector3(512, 0, -512));
  v.rest();
  // The same picture as with the camera's up at -z (the client's +z), as before the view could fly.
  const was = v.camera.clone();
  was.up.set(0, 0, -1);
  was.lookAt(512, 0, -512);
  near(v.camera.quaternion.angleTo(was.quaternion), 0, 1e-3, "the picture");
  look(v, 0, -100);
  near(v.camera.rotation.z, 0, 1e-6, "the roll");
  near(v.camera.rotation.y, 0, 1e-3, "still north");
});

test("the orbit's centre: the ground looked at; without one the old centre, until the camera passes it", () => {
  const onGround = view([0, 300, 400], [0, 0, 0], () => 250);
  look(onGround, 50, 0);
  near(onGround.controls.getDistance(), 250, 1e-6, "on the ground");
  const v = view([0, 0, 400], [0, 0, 0]);
  const wheel = () => v.send("wheel", { deltaY: -100, deltaMode: 0 });
  wheel(); // 15 nearer: 0.15 of the height, 100
  near(v.camera.position.z, 385, 1e-6, "gone forward");
  near(v.controls.target.length(), 0, 1e-6, "the old centre");
  for (let i = 0; i < 40; i++) wheel();
  near(v.camera.position.z, -215, 1e-6, "past it");
  assert.ok(v.controls.target.z < v.camera.position.z, "the centre stays ahead");
});

test("no key reaches the page while a look or a slide is held, so none moves, turns or takes back; let go, all do", () => {
  const v = view([0, 300, 400], [0, 0, 0]);
  const keys = [{ code: "ArrowUp" }, { code: "ArrowLeft", shiftKey: true }, { code: "PageUp" }, { code: "PageDown" }, { code: "BracketLeft" }, { code: "BracketRight" }, { code: "KeyZ", ctrlKey: true }, { code: "KeyF" }];
  /** The keys that go on from the canvas to the page's own handlers (useMove3D, MapPage, WorldInspector), or that the
   *  webview would act on (Ctrl+R). */
  const heard = () =>
    keys.filter((key) => {
      const e = Object.assign(new Event("keydown", { bubbles: true, cancelable: true }), key);
      (v.canvas as EventTarget).dispatchEvent(e);
      return !e.cancelBubble || !e.defaultPrevented;
    });
  assert.deepEqual(heard(), keys, "nothing held");
  const ends: [string, () => void][] = [
    ["let go, also beside the canvas: the capture ends", () => v.send("lostpointercapture", {})],
    ["let go while another button is down", () => v.send("pointermove", { buttons: 1, clientX: 0, clientY: 0 })],
    ["the window lost the focus", () => v.send("blur", {})],
  ];
  for (const [button, buttons] of [[2, 2], [1, 4]] as const)
    for (const [how, end] of ends) {
      v.send("pointerdown", { button, buttons, clientX: 0, clientY: 0, pointerId: 1 });
      assert.deepEqual(heard(), [], `button ${button} held`);
      v.send("pointermove", { buttons, clientX: 5, clientY: 5 });
      assert.deepEqual(heard(), [], `button ${button} held and moved`);
      end();
      assert.deepEqual(heard(), keys, how);
    }
  v.send("pointerdown", { button: 0, buttons: 1, clientX: 0, clientY: 0, pointerId: 1 });
  assert.deepEqual(heard(), keys, "the left button holds no key back");
});

test("the 3D view flies: one fly camera, the wheel and the right and middle buttons its own, every step drawn", () => {
  const viewport = read("src/components/TerrainViewport.tsx");
  assert.match(viewport, /flyCamera\(canvas, camera, height, \(\) => follow\(\)\)/);
  assert.match(viewport, /controls\.mouseButtons = \{ LEFT: THREE\.MOUSE\.ROTATE, MIDDLE: null, RIGHT: null \};/);
  assert.match(viewport, /canvas\.tabIndex = -1;/, "takes the keys, and Tab passes it by");
  assert.match(viewport, /fly\.step\(before \? Math\.min\(0\.1, \(now - before\) \/ 1000\) : 0\)/);
  assert.match(viewport, /fly\.dispose\(\);/);
  // The camera has no roll, which a look would keep: straight down too has y up.
  assert.doesNotMatch(viewport, /camera\.up\.set/);
  assert.match(read("src/features/servermap/MapStage.tsx"), /from "\.\.\/gameview\/flyCamera";/);
});

test("the keys: the canvas keeps the focus while the right button looks, and the selected place still takes its keys", () => {
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /if \(x\.button === 0 && x\.target instanceof HTMLCanvasElement\) x\.currentTarget\.focus/);
  assert.match(page, /x\.target === document\.activeElement\) x\.currentTarget\.focus/, "after a press the box, whose name says the keys, has the focus");
  assert.match(page, /if \(x\.buttons\) return;/, "a left click during a look picks nothing");
  assert.match(read("src/features/legacy/useMove3D.ts"), /if \(x\.target !== x\.currentTarget && !\(x\.target instanceof HTMLCanvasElement\)\) return;/);
});

test("the pages say how to fly in the same words, under the game view's", () => {
  const words = read("src/features/gameview/GameViewWords.tsx");
  assert.match(words, /Right mouse to look, \{say\("flyForward", "flyLeft", "flyBack", "flyRight"\)\} and \{say\("flyDown", "flyUp"\)\} to fly, wheel for speed/);
  assert.match(read("src/features/legacy/LegacyMap3D.tsx"), /<GameViewWords [^>]*=> setChosen\(false\)\} \/>\s*<FlyHint \/>/);
  assert.match(read("src/features/servermap/MapStage.tsx"), /<FlyHint \/>/);
  assert.match(read("src/features/world/map3d.tsx"), /<FlyHint \/>/);
});

test("the fly keys are the ones in force: a changed key flies, and the old one does not", () => {
  const v = view([0, 300, 400], [0, 0, 0]);
  assert.equal(rebind("flyForward", { code: "KeyI", ctrl: false, shift: false, alt: false }), null);
  look(v, 0, 0);
  v.send("keydown", { code: "KeyW" });
  assert.equal(v.fly.step(0.1), false, "W is no fly key now");
  v.send("keydown", { code: "KeyI" });
  assert.equal(v.fly.step(0.1), true);
  near(v.camera.position.x, 0, 1e-6, "straight on");
  assert.ok(v.camera.position.z < 400, "forward");
  v.send("keyup", { code: "KeyI" });
  assert.equal(v.fly.step(0.1), false);
  reset();
  v.send("keydown", { code: "KeyW" });
  assert.equal(v.fly.step(0.1), true);
});
