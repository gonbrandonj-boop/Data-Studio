// The 3D view's own arithmetic, checked on made-up scenes: perspective and orthographic cameras, the handles of a place
// under those cameras (which handle is under the pointer, what a drag of it does), choosing by a rectangle, by a line
// and by a model's box, and where a pointer's ray meets a model and the ground. Every check runs the page's own
// functions (viewFrom.ts, cameraViews.ts, gizmo3d.ts, move3d.ts, modelPick.ts, tools/selection.ts, tools/groundHit.ts)
// against a result worked out another way: a point put on the screen and a ray taken back through that pixel, a known
// step along an axis, a known angle round a ring, a height read from the ground's own triangles.
//
// It is what `data-studio.exe --test-gizmos` runs in the program's page (selftest/run.ts) and what
// tests/ui/viewChecks.test.ts runs under node. Pure: no page, no file.

import * as THREE from "three";
import { VIEW_NAMES, VIEW_TURNS, awayAt, halfAt, viewOf } from "../servermap/cameraViews.ts";
import { VIEW_FOV } from "../gameview/gameView.ts";
import { handleSize, viewFrom, type ViewBox } from "../legacy/viewFrom.ts";
import { ARROW, AXES, NEAR, ON_ARROW, PLANES, RING_AT, across, dragOf, gripAt, onPlane, onSurface, ringPoints, squareCorners, type AxisName, type Drag, type RingName } from "../legacy/gizmo3d.ts";
import { fieldHeight, hitsAt, moveBy, onLevel, throughBox, type Change, type Ray, type Screen } from "../legacy/move3d.ts";
import { WORLD, X, Y, Z, add, axesOf, cross, dot, lengthOf, spun, sub, times, unit, type Axes } from "../legacy/turn3d.ts";
import { boxCorners, hitShape, hitShapeLinear, inverted, shapeOf } from "../servermap/modelPick.ts";
import { inRect, rectOf, type Picked } from "../servermap/tools/picked.ts";
import { inLasso, inRectByBounds, pickKey, type Shown } from "../servermap/tools/selection.ts";
import { groundUnder } from "../servermap/tools/groundHit.ts";
import type { Layer, Shape } from "../servermap/shapes.ts";
import type { LayerDef, V3, WorldDoc } from "../world/mapModel.ts";

/** One group of checks: how many were made, and the words of each that did not hold. */
export interface GroupReport { name: string; checks: number; failed: string[] }
export interface ViewReport { checks: number; failed: number; groups: GroupReport[] }

type P2 = { x: number; y: number };

class Tally {
  checks = 0;
  failed: string[] = [];
  ok(holds: boolean, why: string | (() => string)) {
    this.checks++;
    if (!holds) this.failed.push(typeof why === "string" ? why : why());
  }
  near(a: number | null | undefined, b: number, within: number, what: string) {
    this.ok(typeof a === "number" && Math.abs(a - b) <= within, () => `${what}: ${a} is not ${b} (within ${within})`);
  }
  same<T>(a: T, b: T, what: string) {
    this.ok(a === b, () => `${what}: ${String(a)} is not ${String(b)}`);
  }
  /** How often each kind of check was asked: one asked only where the scene allows it is counted, and the count is
   *  itself checked, so a kind that stops being asked does not pass unseen. */
  kinds = new Map<string, number>();
  asked(kind: string) {
    this.kinds.set(kind, (this.kinds.get(kind) ?? 0) + 1);
  }
}

// ---- the cameras, set up as the stage sets its own (MapStage.tsx `eye`) ---------------------------------------------

/** The edited view's box on the page: not at the page's corner, so an offset left out shows. */
const BOX: ViewBox = { left: 40, top: 30, width: 1280, height: 720 };
/** The angle is the page's own (the game's); how far back an orthographic camera stands and how far each sees are
 *  the stage's own business (MapStage.tsx) and change no result here. */
const ASPECT = BOX.width / BOX.height, FOV = VIEW_FOV, FAR = 4000, BACK = 1000;
const MID: P2 = { x: BOX.left + BOX.width / 2, y: BOX.top + BOX.height / 2 };

interface Cam {
  name: string;
  flat: boolean;
  /** How far the camera is counted from what it looks at (an orthographic one: `awayAt` of its half height). */
  away: number;
  eye: V3;
  up: V3;
  right: V3;
  screen: Screen;
  ray: (x: number, y: number) => Ray;
  view: V3;
}
/** A direction of three.js's space in the game's (z negated). */
const game = (v: THREE.Vector3): V3 => ({ x: v.x, y: v.y, z: -v.z });

/** A camera turned `down` and `round` (the stage's: order YXZ, x = -down, y = round), `away` from `focus`. */
function cameraAt(name: string, focus: V3, down: number, round: number, lens: { away: number } | { half: number }): Cam {
  const flat = "half" in lens, away = flat ? awayAt(lens.half, FOV) : lens.away;
  const cam = flat
    ? new THREE.OrthographicCamera(-lens.half * ASPECT, lens.half * ASPECT, lens.half, -lens.half, 1, BACK + FAR)
    : new THREE.PerspectiveCamera(FOV, ASPECT, 0.5, FAR);
  cam.rotation.set(-down, round, 0, "YXZ");
  const ahead = new THREE.Vector3(0, 0, -1).applyQuaternion(cam.quaternion);
  // An orthographic camera stands `BACK` behind where the perspective one would.
  cam.position.set(focus.x, focus.y, -focus.z).addScaledVector(ahead, -(away + (flat ? BACK : 0)));
  cam.updateProjectionMatrix();
  const dir = (x: number, y: number, z: number) => game(new THREE.Vector3(x, y, z).applyQuaternion(cam.quaternion));
  return { name, flat, away, eye: game(cam.position), up: dir(0, 1, 0), right: dir(1, 0, 0), ...viewFrom(cam, BOX) };
}

const apart = (a: V3, b: V3) => lengthOf(sub(a, b));
const apart2 = (a: P2, b: P2) => Math.hypot(a.x - b.x, a.y - b.y);
/** How far `p` is from the line of `ray`. */
const offRay = (p: V3, ray: Ray) => lengthOf(cross(sub(p, ray.from), unit(ray.way) ?? X));
const along = (ray: Ray, far: number) => add(ray.from, times(unit(ray.way) ?? X, far));
const toSegment = (p: P2, a: P2, b: P2) => {
  const dx = b.x - a.x, dy = b.y - a.y, t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
};
const moved = (c: Change): V3 => ({ x: c.dx, y: c.dy, z: c.dz });

// ---- perspective ----------------------------------------------------------------------------------------------------

const FOCUS: V3 = { x: 120, y: 15, z: 340 };

function perspective(t: Tally) {
  const c = cameraAt("perspective", FOCUS, 0.6, 0.7, { away: 90 });
  for (let gx = 0; gx < 5; gx++)
    for (let gy = 0; gy < 5; gy++) {
      const at = { x: BOX.left + (BOX.width * (gx + 0.5)) / 5, y: BOX.top + (BOX.height * (gy + 0.5)) / 5 }, ray = c.ray(at.x, at.y);
      t.ok(apart(ray.from, c.eye) < 1e-9, () => `the ray of the pixel ${at.x}, ${at.y} does not start at the camera`);
      for (const far of [5, 80, 900]) {
        const s = c.screen(along(ray, far));
        t.ok(!!s && apart2(s, at) < 1e-6, () => `a point ${far} along the ray of the pixel ${at.x}, ${at.y} is drawn at ${s?.x}, ${s?.y}`);
      }
    }
  const mid = c.ray(MID.x, MID.y);
  t.ok(apart(unit(mid.way) ?? X, c.view) < 1e-9, "the ray of the picture's middle is not the way the camera looks");
  const focus = c.screen(FOCUS);
  t.ok(!!focus && apart2(focus, MID) < 1e-6, "what the camera looks at is not in the picture's middle");
  // The picture is as high as its angle says: what lies `halfAt` above the middle is on its top edge.
  const top = c.screen(add(FOCUS, times(c.up, halfAt(c.away, FOV)))), side = c.screen(add(FOCUS, times(c.right, halfAt(c.away, FOV) * ASPECT)));
  t.near(top?.y, BOX.top, 1e-6, "the top edge of the perspective picture");
  t.near(top?.x, MID.x, 1e-6, "the top edge's middle");
  t.near(side?.x, BOX.left + BOX.width, 1e-6, "the right edge of the perspective picture");
  // Twice as far, a step is half as wide.
  const wide = (far: number) => {
    const p = add(c.eye, times(c.view, far)), a = c.screen(p), b = c.screen(add(p, c.right));
    return a && b ? b.x - a.x : Number.NaN;
  };
  t.near(wide(40) / wide(80), 2, 1e-9, "a step at 40 against one at 80");
  t.same(c.screen(add(c.eye, times(c.view, -10))), null, "a point behind the camera is drawn");
}

// ---- orthographic ---------------------------------------------------------------------------------------------------

/** Where each view looks, and what lies to the right in its picture, as cameraViews.ts says it in words: Top looks
 *  down, Front is seen from the south, Right from the east (the game's +x), Left from the west. */
const LOOKS: Record<string, [V3, V3]> = {
  top: [times(Y, -1), X],
  bottom: [Y, X],
  front: [Z, X],
  back: [times(Z, -1), times(X, -1)],
  right: [times(X, -1), Z],
  left: [X, times(Z, -1)],
};

function orthographic(t: Tally) {
  const half = 60, views: [string | null, number, number][] = [...VIEW_NAMES.map((v): [string, number, number] => [v, VIEW_TURNS[v].down, VIEW_TURNS[v].round]), [null, 0.5, 2.1]];
  for (const [name, down, round] of views) {
    const words = name ?? "a free turn", c = cameraAt(words, FOCUS, down, round, { half });
    t.same(viewOf(down, round), name, `the view of ${words}`);
    const looks = name === null ? undefined : LOOKS[name];
    if (looks) {
      const a = c.screen(FOCUS), b = c.screen(add(FOCUS, looks[1]));
      t.ok(apart(c.view, looks[0]) < 1e-9, () => `${words} looks ${JSON.stringify(c.view)}, not ${JSON.stringify(looks[0])}`);
      t.ok(!!a && !!b && Math.abs(b.x - a.x - BOX.height / (2 * half)) < 1e-6 && Math.abs(b.y - a.y) < 1e-6, () => `${words}: a step of ${JSON.stringify(looks[1])} does not go to the right in its picture`);
    }
    // Every ray runs the way the camera looks, each from its own place.
    const a = c.ray(BOX.left + 10, BOX.top + 10), b = c.ray(BOX.left + BOX.width - 10, BOX.top + BOX.height - 10);
    for (const ray of [a, b]) t.ok(lengthOf(cross(unit(ray.way) ?? X, c.view)) < 1e-9, `${words}: a ray does not run the way the camera looks`);
    t.ok(apart(a.from, b.from) > 1, `${words}: two pixels' rays start at one place`);
    // A step is as wide at every distance: the picture's height over twice its half height, in pixels.
    for (const far of [-300, 0, 300]) {
      const p = add(FOCUS, times(c.view, far)), from = c.screen(p), to = c.screen(add(p, c.right));
      t.near(from && to ? to.x - from.x : null, BOX.height / (2 * half), 1e-6, `${words}: a step ${far} from the middle`);
    }
    const mid = c.screen(FOCUS), top = c.screen(add(FOCUS, times(c.up, half))), side = c.screen(add(FOCUS, times(c.right, half * ASPECT)));
    t.ok(!!mid && apart2(mid, MID) < 1e-6, `${words}: what the camera looks at is not in the picture's middle`);
    t.near(top?.y, BOX.top, 1e-6, `${words}: the top edge`);
    t.near(side?.x, BOX.left + BOX.width, 1e-6, `${words}: the right edge`);
    for (const at of [{ x: BOX.left + 100, y: BOX.top + 90 }, MID, { x: BOX.left + 1100, y: BOX.top + 650 }]) {
      const s = c.screen(along(c.ray(at.x, at.y), 700));
      t.ok(!!s && apart2(s, at) < 1e-6, () => `${words}: a point on the ray of the pixel ${at.x}, ${at.y} is drawn at ${s?.x}, ${s?.y}`);
    }
    // A perspective picture from as far as `awayAt` says shows the same height there.
    const same = cameraAt(words, FOCUS, down, round, { away: awayAt(half, FOV) }).screen(add(FOCUS, times(c.up, half)));
    t.near(same?.y, BOX.top, 1e-6, `${words}: the perspective picture of the same height`);
  }
  // Top: east to the right, north up the screen. Front: east to the right, up is up.
  const from = (v: "top" | "front", step: V3) => {
    const c = cameraAt(v, FOCUS, VIEW_TURNS[v].down, VIEW_TURNS[v].round, { half }), a = c.screen(FOCUS), b = c.screen(add(FOCUS, step));
    return a && b ? { x: b.x - a.x, y: b.y - a.y } : { x: Number.NaN, y: Number.NaN };
  };
  const px = BOX.height / (2 * half);
  for (const [v, step, x, y] of [["top", X, px, 0], ["top", Z, 0, -px], ["front", X, px, 0], ["front", Y, 0, -px]] as const) {
    const by = from(v, step);
    t.ok(Math.abs(by.x - x) < 1e-6 && Math.abs(by.y - y) < 1e-6, () => `${v}: a step of ${JSON.stringify(step)} goes ${by.x}, ${by.y} on the screen, not ${x}, ${y}`);
  }
}

// ---- the handles of a place -----------------------------------------------------------------------------------------

const MOVE = { move: true, turn: false }, TURN = { move: false, turn: true };
/** How long the handles' size is on the screen, in pixels: 0.18 of the distance at the game's 60 degrees, in a picture
 *  720 high (0.18 x 720 / (2 tan 30)). A change of the handles' size or of the angle shows here. */
const HANDLE_PX = 112.24;
/** How often each kind of check of the handles is asked, in the six cameras and two sets of axes below. A kind is asked
 *  only where the scene allows it (an arrow long enough on the screen, a ring that no other crosses): a change that
 *  moves a case out of what is asked changes a count, and is told. */
const ASKED: Record<string, number> = {
  "arrow taken and dragged": 31,
  "square taken": 22,
  "square dragged": 26,
  "ring taken": 23,
  "ring dragged round": 23,
  "ring on edge dragged along": 7,
  "arrow end on": 6,
  "arrow not end on": 6,
  "square on edge": 6,
  "square not on edge": 6,
  "arrow's reach": 62,
  "arrow across a square": 2,
  "ring nearly on edge turned along": 6,
  "ring that nearly faces turned round": 6,
};

/** Axes with x across the picture and y leaning out of the camera's line by `lean` (its sine): at none, the y arrow is
 *  seen end on and the xy square on edge. */
function leaning(c: Cam, lean: number): Axes {
  const y = unit(add(times(c.view, -Math.sqrt(1 - lean * lean)), times(c.up, lean))) ?? Y;
  return { x: c.right, y, z: cross(c.right, y) };
}
/** The lean at which `seen`, which grows with it, is `want`: by halving. */
function leanFor(seen: (lean: number) => number, want: number): number {
  let low = 0, high = 0.6;
  for (let i = 0; i < 60; i++) {
    const mid = (low + high) / 2;
    if (seen(mid) < want) low = mid;
    else high = mid;
  }
  return (low + high) / 2;
}
const areaOf = (q: P2[]) => Math.abs(q.reduce((sum, p, i) => sum + p.x * q[(i + 1) % q.length]!.y - q[(i + 1) % q.length]!.x * p.y, 0)) / 2;

/** An arrow seen end on and a square seen on edge are no handles, and are ones again as soon as they are seen long or
 *  wide enough: asked with the pointer where nothing else is, so that only that rule decides. */
function seenEndOn(t: Tally, c: Cam, at: V3, size: number) {
  const px = (p: V3): P2 => c.screen(p) ?? { x: Number.NaN, y: Number.NaN };
  const middle = px(at), on = (dir: V3, part: number) => px(add(at, times(dir, part * size)));
  const arrow = (lean: number) => apart2(on(leaning(c, lean).y, ARROW.from), on(leaning(c, lean).y, ARROW.to));
  for (const [long, taken] of [[NEAR - 0.5, false], [NEAR + 3, true]] as const) {
    const axes = leaning(c, leanFor(arrow, long)), tip = on(axes.y, ARROW.to);
    t.ok(apart2(tip, middle) > NEAR, `${c.name}: the tip of an arrow seen ${long} pixels long lies on the middle, where the middle is taken`);
    t.same(gripAt(tip, at, size, axes, MOVE, c.screen), taken ? "y" : null, `${c.name}: the handle at the tip of an arrow seen ${long} pixels long`);
    t.asked(taken ? "arrow not end on" : "arrow end on");
  }
  const square = (lean: number) => areaOf(squareCorners(at, size, leaning(c, lean), "xy").map(px));
  for (const [area, taken] of [[NEAR * NEAR - 8, false], [NEAR * NEAR * 2.5, true]] as const) {
    const axes = leaning(c, leanFor(square, area)), p = px(add(at, add(times(axes.x, 0.375 * size), times(axes.y, 0.47 * size))));
    // Inside the square and not right on the x arrow beside it: the square is what is asked. Seen on edge it is none,
    // and the arrow beside it is taken where it is within reach.
    const beside = toSegment(p, on(axes.x, ARROW.from), on(axes.x, ARROW.to));
    t.ok(beside > ON_ARROW, `${c.name}: the pointer inside a square of ${area} square pixels is right on the arrow beside it`);
    t.same(gripAt(p, at, size, axes, MOVE, c.screen), taken ? "xy" : beside <= NEAR ? "x" : null, `${c.name}: the handle inside a square of ${area} square pixels`);
    t.asked(taken ? "square not on edge" : "square on edge");
  }
}

/** How deep `p` lies inside the four-cornered shape `q` (its distance to the nearest side); none when it is outside. */
function insideBy(p: P2, q: P2[]): number | null {
  let sign = 0, least = Infinity;
  for (let i = 0; i < q.length; i++) {
    const a = q[i]!, b = q[(i + 1) % q.length]!, side = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    if (side === 0 || (sign !== 0 && Math.sign(side) !== sign)) return null;
    sign = Math.sign(side);
    least = Math.min(least, toSegment(p, a, b));
  }
  return least;
}

/** A ring is turned round while it faces the pointer's ray, and along its line once it is seen nearly on edge: asked a
 *  little to each side of where the page changes from the one rule to the other, with one drag whose two answers
 *  differ. */
function ringSwitch(t: Tally, c: Cam, at: V3, size: number) {
  const px = (p: V3): P2 => c.screen(p) ?? { x: Number.NaN, y: Number.NaN };
  const middle = px(at), down = { x: middle.x + 30, y: middle.y - 20 }, now = { x: middle.x + 55, y: middle.y + 15 };
  const from = c.ray(down.x, down.y), to = c.ray(now.x, now.y), way = unit(to.way) ?? c.view;
  const beside = unit(cross(way, c.up)) ?? X, y = unit(cross(way, beside)) ?? Y;
  for (const [facing, round] of [[0.1, false], [0.2, true]] as const) {
    // The ring's axis leans `facing` towards the ray of the pointer where the drag ends, which is what the page asks.
    const dir = unit(add(times(beside, Math.sqrt(1 - facing * facing)), times(way, facing))) ?? X;
    const turn = dragOf("rx", { from, to, down, now }, at, { x: dir, y, z: cross(dir, y) }, c.view, c.screen, size), angle = turn?.spin?.angle;
    // Along its line: the pointer's way along the ring's near side, over the ring's radius on the screen.
    const far = px(add(at, times(unit(cross(c.view, dir)) ?? X, RING_AT * size))), line = { x: far.x - middle.x, y: far.y - middle.y };
    const along = ((now.x - down.x) * line.x + (now.y - down.y) * line.y) / (line.x * line.x + line.y * line.y);
    // Round: what the place showed towards the pointer where the drag began, it shows towards it where the drag ended.
    const a = onPlane(from, at, dir), b = onPlane(to, at, dir), began = a && unit(sub(a, at)), ended = b && unit(sub(b, at));
    const shows = began && turn ? moveBy({ position: at, forward: began, up: dir }, turn).forward : null;
    const follows = !!shows && !!ended && apart(shows, ended) < 1e-6;
    const words = `${c.name}: a ring that faces the pointer's ray by ${facing}`;
    if (round) {
      t.ok(typeof angle === "number" && Math.abs(angle - along) > 0.02, `${words}: turned round or along its line, the drag gives the same turn, and the check says nothing`);
      t.ok(follows, () => `${words} is not turned round: the place shows ${JSON.stringify(shows)} towards the pointer, not ${JSON.stringify(ended)} (turned by ${angle})`);
    } else {
      t.ok(!follows, `${words}: turned along its line the place follows the pointer round as well, and the check says nothing`);
      t.near(angle, along, 1e-9, `${words}, nearly on edge, dragged along its line`);
    }
    t.asked(round ? "ring that nearly faces turned round" : "ring nearly on edge turned along");
  }
}

function handles(t: Tally) {
  const cams = [
    cameraAt("perspective", FOCUS, 0.6, 0.7, { away: 90 }),
    cameraAt("perspective from below", FOCUS, -0.4, -2.3, { away: 35 }),
    cameraAt("top", FOCUS, VIEW_TURNS.top.down, VIEW_TURNS.top.round, { half: 60 }),
    cameraAt("front", FOCUS, VIEW_TURNS.front.down, VIEW_TURNS.front.round, { half: 60 }),
    cameraAt("right", FOCUS, VIEW_TURNS.right.down, VIEW_TURNS.right.round, { half: 25 }),
    cameraAt("orthographic, turned", FOCUS, 0.5, 2.1, { half: 60 }),
  ];
  const own = axesOf(spun(spun({ forward: Z, up: Y }, { axis: Y, angle: 0.7 }), { axis: X, angle: 0.3 }), true);
  const at = FOCUS;
  for (const c of cams) {
    // The handles keep their size on the screen: the page's own rule (viewFrom.ts `handleSize`, asked as the page's
    // `follow` asks it: an orthographic picture with the distance its height stands for).
    const size = handleSize(c.eye, { x: at.x, y: at.y, z: -at.z }, c.flat ? c.away : null);
    const px = (p: V3): P2 => c.screen(p) ?? { x: Number.NaN, y: Number.NaN };
    t.near(apart2(px(at), px(add(at, times(c.right, size)))), HANDLE_PX, 0.01, `${c.name}: the handles' size on the screen, in pixels`);
    seenEndOn(t, c, at, size);
    ringSwitch(t, c, at, size);
    for (const [whose, axes] of [["the world's", WORLD], ["the place's own", own]] as [string, Axes][]) {
      const words = `${c.name}, ${whose} axes`;
      const drag = (a: P2, b: P2): Drag => ({ from: c.ray(a.x, a.y), to: c.ray(b.x, b.y), down: a, now: b });
      const done = (grip: Parameters<typeof dragOf>[0], a: P2, b: P2) => dragOf(grip, drag(a, b), at, axes, c.view, c.screen, size);
      const arrows = AXES.map((k) => ({ k, from: px(add(at, times(axes[k], ARROW.from * size))), to: px(add(at, times(axes[k], ARROW.to * size))) }));
      const middle = px(at), squares = PLANES.map((g) => ({ g, corners: squareCorners(at, size, axes, g).map(px) }));

      // The middle: a free move, in the plane that faces the camera, and the place stays under the pointer.
      t.same(gripAt(middle, at, size, axes, MOVE, c.screen), "free", `${words}: the handle at the middle`);
      const to = { x: middle.x + 70, y: middle.y - 45 }, free = done("free", middle, to);
      t.ok(!!free && Math.abs(dot(moved(free), c.view)) < 1e-6, `${words}: a free move leaves the plane that faces the camera`);
      t.ok(!!free && apart2(px(add(at, moved(free))), to) < 1e-4, `${words}: after a free move the place is not under the pointer`);

      for (const { k, from, to: tip } of arrows) {
        const dir = axes[k], seen = apart2(from, tip), on = (part: number) => add(at, times(dir, part * size));
        if (seen <= NEAR) {
          // Seen end on it lies on the middle and is no handle.
          t.ok(gripAt(px(on(0.8)), at, size, axes, MOVE, c.screen) !== k, `${words}: the ${k} arrow, seen end on, is taken`);
          continue;
        }
        if (seen < 4 * NEAR) continue; // near the limit: neither is asked
        t.asked("arrow taken and dragged");
        t.same(gripAt(px(on(0.8)), at, size, axes, MOVE, c.screen), k, `${words}: the handle on the ${k} arrow`);
        // Dragged along itself by three steps, it moves three steps along its axis.
        const three = done(k, px(on(0.6)), px(add(on(0.6), times(dir, 3))));
        t.ok(!!three && apart(moved(three), times(dir, 3)) < 1e-6, () => `${words}: the ${k} arrow dragged three steps along moves ${JSON.stringify(three)}`);
        // Dragged aside as well, it still moves along its axis only.
        const a = px(on(0.6)), u = { x: (tip.x - from.x) / seen, y: (tip.y - from.y) / seen }, aside = done(k, a, { x: a.x + 25 * u.x - 40 * u.y, y: a.y + 25 * u.y + 40 * u.x });
        t.ok(!!aside && lengthOf(cross(moved(aside), dir)) < 1e-6 && Math.abs(dot(moved(aside), dir)) > 1e-3, () => `${words}: the ${k} arrow dragged aside moves ${JSON.stringify(aside)}`);
        // Its reach: taken a pixel inside `NEAR` of its line and not a pixel outside, asked beside it where no other
        // handle is (not the middle, not another arrow, not in or at a square).
        const tip8 = px(on(0.8)), alone = (p: P2) =>
          apart2(p, middle) > NEAR + 2 &&
          arrows.every((w) => w.k === k || apart2(w.from, w.to) <= NEAR || toSegment(p, w.from, w.to) > NEAR + 2) &&
          squares.every((q) => insideBy(p, q.corners) === null && q.corners.every((corner, i) => toSegment(p, corner, q.corners[(i + 1) % 4]!) > 2));
        for (const side of [1, -1]) {
          const off = (by: number): P2 => ({ x: tip8.x - side * by * u.y, y: tip8.y + side * by * u.x }), inside = off(NEAR - 1), outside = off(NEAR + 1);
          if (!alone(inside) || !alone(outside)) continue;
          t.asked("arrow's reach");
          t.same(gripAt(inside, at, size, axes, MOVE, c.screen), k, `${words}: the handle ${NEAR - 1} pixels beside the ${k} arrow`);
          t.same(gripAt(outside, at, size, axes, MOVE, c.screen), null, `${words}: the handle ${NEAR + 1} pixels beside the ${k} arrow`);
        }
      }

      // Where an arrow crosses a square on the screen, the arrow is taken only right on its line (`ON_ARROW` pixels);
      // a little further from it, still inside the square, the square is.
      for (const q of squares) {
        if (areaOf(q.corners) < 4 * NEAR * NEAR) continue;
        for (const w of arrows) {
          const long = apart2(w.from, w.to);
          if (long <= NEAR) continue;
          const u = { x: (w.to.x - w.from.x) / long, y: (w.to.y - w.from.y) / long };
          const others = (p: P2) =>
            apart2(p, middle) > NEAR + 1 &&
            arrows.every((o) => o.k === w.k || apart2(o.from, o.to) <= NEAR || toSegment(p, o.from, o.to) > NEAR + 1) &&
            squares.every((o) => o.g === q.g || (insideBy(p, o.corners) === null && o.corners.every((corner, i) => toSegment(p, corner, o.corners[(i + 1) % 4]!) > 1)));
          let found = false;
          for (let part = 0.3; part < 0.96 && !found; part += 0.05) {
            const base = px(add(at, times(axes[w.k], part * size)));
            for (const side of [1, -1]) {
              const off = (by: number): P2 => ({ x: base.x - side * by * u.y, y: base.y + side * by * u.x }), on = off(ON_ARROW - 1), beside = off(ON_ARROW + 1);
              if (found || (insideBy(on, q.corners) ?? 0) < 1 || (insideBy(beside, q.corners) ?? 0) < 1 || !others(on) || !others(beside)) continue;
              found = true;
              t.asked("arrow across a square");
              t.same(gripAt(on, at, size, axes, MOVE, c.screen), w.k, `${words}: the handle ${ON_ARROW - 1} pixels beside the ${w.k} arrow, inside the ${q.g} square`);
              t.same(gripAt(beside, at, size, axes, MOVE, c.screen), q.g, `${words}: the handle ${ON_ARROW + 1} pixels beside the ${w.k} arrow, inside the ${q.g} square`);
            }
          }
        }
      }

      for (const g of PLANES) {
        const a = axes[g[0] as AxisName], b = axes[g[1] as AxisName], n = cross(a, b), inPlane = (u: number, v: number) => add(at, add(times(a, u), times(b, v)));
        const mid = px(inPlane(0.375 * size, 0.375 * size)), area = areaOf(squareCorners(at, size, axes, g).map(px));
        const onArrow = arrows.some((w) => apart2(w.from, w.to) > NEAR && toSegment(mid, w.from, w.to) <= NEAR);
        if (area >= 4 * NEAR * NEAR && !onArrow) {
          t.asked("square taken");
          t.same(gripAt(mid, at, size, axes, MOVE, c.screen), g, `${words}: the handle in the ${g} square`);
        }
        // Dragged from one point of its plane to another, the place moves by what lies between them.
        if (Math.abs(dot(unit(c.ray(mid.x, mid.y).way) ?? X, n)) > 0.2) {
          t.asked("square dragged");
          const p0 = inPlane(0.3 * size, 0.3 * size), by = add(times(a, 2), times(b, -1.5)), slid = done(g, px(p0), px(add(p0, by)));
          t.ok(!!slid && apart(moved(slid), by) < 1e-6, () => `${words}: the ${g} square dragged by ${JSON.stringify(by)} moves ${JSON.stringify(slid)}`);
        }
      }

      for (const k of AXES) {
        const g = `r${k}` as RingName, dir = axes[k], [e1, e2] = across(dir), r = RING_AT * size;
        const on = (angle: number) => add(at, add(times(e1, Math.cos(angle) * r), times(e2, Math.sin(angle) * r)));
        const s = px(on(0.9)), facing = Math.abs(dot(unit(c.ray(s.x, s.y).way) ?? X, dir));
        // Where two rings cross on the screen the nearer is taken: asked only where this one is alone.
        const crossed = AXES.some((o) => {
          if (o === k) return false;
          const pts = ringPoints(at, size, axes, `r${o}` as RingName).map(px);
          return pts.some((p, i) => toSegment(s, p, pts[(i + 1) % pts.length]!) <= NEAR + 1);
        });
        if (!crossed) {
          t.asked("ring taken");
          t.same(gripAt(s, at, size, axes, TURN, c.screen), g, `${words}: the handle on the ring about ${k}`);
        }
        const vertical = dir.x === 0 && dir.z === 0 && dir.y === 1;
        // What the place shows towards `towards` before a change shows, after it, towards what this gives: the change
        // applied as the page applies one (move3d `moveBy`).
        const turnedBy = (towards: V3, change: Change | null) => (change && moveBy({ position: at, forward: towards, up: dir }, change).forward) || null;
        // Dragged 0.7 round, it turns by 0.7 about its axis: the plain turn about the world's vertical, else a spin.
        if (facing >= 0.3) {
          t.asked("ring dragged round");
          const turn = done(g, px(on(0.4)), px(on(1.1)));
          t.near(vertical ? turn?.turn : turn?.spin?.angle, 0.7, 1e-6, `${words}: the ring about ${k} dragged 0.7 round`);
          if (!vertical) t.ok(!!turn?.spin && apart(turn.spin.axis, dir) < 1e-12 && turn.turn === 0, `${words}: the ring about ${k} turns about another axis`);
          // The place turns the way the pointer went: what it showed towards the pointer where the drag began, it
          // shows towards the pointer where the drag ended.
          const began = unit(sub(on(0.4), at)) ?? X, ended = unit(sub(on(1.1), at)) ?? X, shows = turnedBy(began, turn);
          t.ok(!!shows && apart(shows, ended) < 1e-6, () => `${words}: the ring about ${k} dragged 0.7 round leaves the place showing ${JSON.stringify(shows)} towards the pointer's side, not ${JSON.stringify(ended)}`);
        } else if (Math.abs(dot(c.view, dir)) < 1e-9 && c.flat) {
          // Seen on edge the ring is a line. The pointer dragged half the ring's radius along it turns the place by
          // half a radian, and the ring's near side goes with the pointer.
          t.asked("ring on edge dragged along");
          const radius = apart2(px(at), px(add(at, times(c.right, r)))), far = px(add(at, times(unit(cross(c.view, dir)) ?? X, r))), mid = px(at);
          const by = { x: (far.x - mid.x) / 2, y: (far.y - mid.y) / 2 }, down = { x: mid.x + 3, y: mid.y + 4 };
          const turn = done(g, down, { x: down.x + by.x, y: down.y + by.y });
          t.near(vertical ? turn?.turn : turn?.spin?.angle, Math.hypot(by.x, by.y) / radius, 1e-9, `${words}: the ring about ${k}, seen on edge, dragged half its radius along`);
          const near = times(c.view, -1), shows = turnedBy(near, turn), was = px(add(at, times(near, r))), now = shows && px(add(at, times(shows, r)));
          t.ok(!!now && Math.abs((now.x - was.x) * by.x + (now.y - was.y) * by.y - Math.hypot(by.x, by.y) * radius * Math.sin(0.5)) < 1e-6, () => `${words}: the near side of the ring about ${k}, seen on edge, goes ${now && now.x - was.x}, ${now && now.y - was.y} for a pointer that went ${by.x}, ${by.y}`);
        }
      }
    }
  }
  for (const [kind, often] of Object.entries(ASKED)) t.same(t.kinds.get(kind) ?? 0, often, `how often "${kind}" is asked`);
  for (const [kind, often] of t.kinds) t.ok(kind in ASKED, `"${kind}" is asked ${often} times and not counted`);
}

// ---- choosing by a rectangle, a line and a model's box --------------------------------------------------------------

const EMPTY_DOC: WorldDoc = {
  kind: "world", field: true, extent: 1024, layers: [], water: "", layout: "", placements: [], maniAssets: [], maniRows: [], effectFile: "", effects: [],
  objects: [], musicAssets: [], musicZones: [], soundAssets: [], soundZones: [], sounds: [], portals: [], namedBoxes: [], npcs: [], skyClouds: [], colors: [], fogStart: 0, fogEnd: 0,
};
const layerOf = (id: string, rows: number[]): LayerDef => ({ id, label: id, group: "", color: "", shapes: [], rows, total: rows.length, note: "", defaultVisible: true });
const keys = (picks: readonly Picked[]) => picks.map(pickKey).sort().join(" ");

function choosing(t: Tally) {
  // Twenty-five NPCs ten steps apart round the middle, row by row from the south-west; a portal on a layer switched off.
  const spot = (i: number, j: number): [number, number, number] => [FOCUS.x + 10 * i, FOCUS.y, FOCUS.z + 10 * j];
  const stand = (list: Shape["list"], row: number, place: [number, number, number]): Shape => ({ list, row, text: "", boxes: [], at: place, guard: false, path: [] });
  const npcs: Shape[] = [];
  for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) npcs.push(stand("npcs", (j + 2) * 5 + i + 2, spot(i, j)));
  const server = (extra: Shape[] = []): Layer[] => [{ list: "npcs", count: npcs.length + extra.length, on: true, shapes: [...npcs, ...extra] }, { list: "portals", count: 1, on: false, shapes: [stand("portals", 0, spot(0, 0))] }];
  const off = (dx: number, dz: number): V3 => ({ x: FOCUS.x + dx, y: FOCUS.y, z: FOCUS.z + dz });
  const rows = (list: number[]) => list.map((r) => `s:npcs:${r}`).sort().join(" ");

  const top = cameraAt("top", FOCUS, VIEW_TURNS.top.down, VIEW_TURNS.top.round, { half: 60 });
  const px = (c: Cam, p: V3): P2 => c.screen(p) ?? { x: Number.NaN, y: Number.NaN };
  // From above a rectangle on the screen is one on the ground: twelve steps round the middle hold the inner nine.
  const inner = rectOf(px(top, off(-12, 12)), px(top, off(12, -12))), nine = [6, 7, 8, 11, 12, 13, 16, 17, 18];
  t.same(keys(inRect(inner, top.screen, server(), null)), rows(nine), "top: the rows inside a rectangle of twelve steps");
  t.same(keys(inRectByBounds(inner, top.screen, { server: server(), client: null }, () => null)), rows(nine), "top: the rows whose place meets that rectangle");
  // A line drawn five steps round the middle holds the middle one; round them all, all; two points hold nothing.
  const line = (r: number) => [off(r, 0), off(0, r), off(-r, 0), off(0, -r)].map((p) => px(top, p));
  const shown: Shown = { server: server(), client: null };
  t.same(keys(inLasso(line(5), top.screen, shown)), rows([12]), "top: the rows inside a line five steps round the middle");
  t.same(inLasso(line(45), top.screen, shown).length, 25, "top: the rows inside a line round them all");
  t.same(inLasso(line(45).slice(0, 2), top.screen, shown).length, 0, "top: the rows inside a line of two points");

  // In perspective the whole picture holds what is in front of the camera and inside it: not what stands behind the
  // camera (it would be drawn inside, mirrored), nor what stands far aside.
  const c = cameraAt("perspective", FOCUS, 0.6, 0.7, { away: 90 }), behind = add(c.eye, times(c.view, -20)), aside = add(FOCUS, times(c.right, 500));
  const more = server([stand("npcs", 25, [behind.x, behind.y, behind.z]), stand("npcs", 26, [aside.x, aside.y, aside.z])]);
  const whole = { x0: BOX.left, y0: BOX.top, x1: BOX.left + BOX.width, y1: BOX.top + BOX.height };
  t.same(keys(inRect(whole, c.screen, more, null)), rows(npcs.map((n) => n.row)), "perspective: the rows inside the whole picture");

  // A building forty steps east whose model reaches fifteen steps each way: a rectangle beside its place, over its
  // wall, takes it by its box and not by its place.
  const place = off(40, 0), at = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, place.x, place.y, place.z, 1];
  const doc: WorldDoc = { ...EMPTY_DOC, objects: [{ model: "house.smod", placement: { position: place, forward: Z, up: Y } }], portals: [{ minimum: off(-40, -40), maximum: { ...off(-30, -30), y: FOCUS.y + 8 }, radius: 0, destinationMap: 0, faction: 0, destination: FOCUS }] };
  const layers = [layerOf("objects", [0]), layerOf("portals", [0])], client = { doc, layers: [layers[0]!] };
  const wall = rectOf(px(top, off(22, 5)), px(top, off(28, -5)));
  t.same(keys(inRect(wall, top.screen, server(), client)), "", "top: the rows whose place is in a rectangle over the building's wall");
  t.same(keys(inRectByBounds(wall, top.screen, { server: server(), client }, (s) => (s.layer === "objects" ? boxCorners([-15, 0, -15, 15, 10, 15], at) : null))), "c:objects:0", "top: the rows whose box meets that rectangle");

  // A click: the mark within reach of the pointer, and with boxes the box the ray passes through.
  for (const cam of [top, c]) {
    const mark = px(cam, place), click = (p: P2, boxes: boolean) => hitsAt(doc, layers, p, cam.screen, cam.ray(p.x, p.y), boxes).map((s) => `${s.layer}:${s.row}`).join(" ");
    t.same(click({ x: mark.x + 3, y: mark.y + 2 }, false), "objects:0", `${cam.name}: a click three pixels from a mark`);
    t.same(click({ x: mark.x + 30, y: mark.y + 20 }, false), "", `${cam.name}: a click thirty pixels from a mark`);
    const box = px(cam, { ...off(-35, -35), y: FOCUS.y + 4 });
    t.same(click(box, true), "portals:0", `${cam.name}: a click through a portal's box`);
    t.same(click(box, false), "", `${cam.name}: that click with the boxes not asked for`);
  }
  // A box turned about its minimum corner is met where it is drawn, and missed just beside it.
  const turned = { minimum: off(-20, 20), maximum: { ...off(-8, 26), y: FOCUS.y + 5 }, angle: 0.5 }, cos = Math.cos(0.5), sin = Math.sin(0.5);
  const local = (lx: number, lz: number): V3 => ({ x: turned.minimum.x + lx * cos + lz * sin, y: FOCUS.y + 2, z: turned.minimum.z - lx * sin + lz * cos });
  const through = (p: V3) => throughBox(top.ray(px(top, p).x, px(top, p).y), turned);
  t.near(through(local(6, 3)), 12 * 6 * 5, 1e-6, "top: the size of a turned box the ray passes through");
  t.same(through(local(13, 3)), null, "top: a ray a step beside a turned box");
  t.same(through({ ...off(-14, 23), x: turned.minimum.x + 11 }), null, "top: a ray through where the box would lie unturned");
}

// ---- where a ray meets a model and the ground -----------------------------------------------------------------------

function surfaces(t: Tally) {
  // A hill of 12 by 12 cells, five steps each, cut into the triangles a field draws (move3d.ts `fieldHeight`).
  const side = 13, cell = 5, heights = new Float32Array(side * side), positions: number[] = [], indices: number[] = [];
  for (let r = 0; r < side; r++)
    for (let col = 0; col < side; col++) {
      heights[r * side + col] = 6 * Math.sin(col * 0.9) * Math.cos(r * 0.7) + 0.4 * col;
      positions.push(col * cell, heights[r * side + col]!, r * cell);
    }
  for (let r = 0; r + 1 < side; r++)
    for (let col = 0; col + 1 < side; col++) {
      const a = r * side + col, b = a + 1, d = a + side, e = d + 1;
      indices.push(a, b, d, e, d, b);
    }
  const ground = { side, heights, cell }, high = (x: number, z: number) => fieldHeight(ground, x, z);
  const shape = shapeOf([{ positions, indices }]);
  t.ok(!!shape, "the hill is no shape");
  if (!shape) return;
  t.same(high(10, 15), heights[3 * side + 2]!, "the ground's height at a corner of its cells");
  t.same(high(-1, 5), null, "the ground's height outside it");

  const put = (m: readonly number[], p: V3): V3 => ({ x: m[0]! * p.x + m[4]! * p.y + m[8]! * p.z + m[12]!, y: m[1]! * p.x + m[5]! * p.y + m[9]! * p.z + m[13]!, z: m[2]! * p.x + m[6]! * p.y + m[10]! * p.z + m[14]! });
  const cos = Math.cos(0.6), sin = Math.sin(0.6);
  const placed: [string, number[]][] = [["as it is", [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]], ["moved and turned", [cos, 0, -sin, 0, 0, 1, 0, 0, sin, 0, cos, 0, 200, -7, 90, 1]]];
  const samples: [number, number][] = [[7.3, 11.1], [22.5, 40.2], [48.9, 13.7], [33.3, 33.4], [55.1, 52.6]];
  const on = (x: number, z: number): V3 => ({ x, y: high(x, z) ?? Number.NaN, z });
  const cameras = (focus: V3) => [
    cameraAt("top", focus, VIEW_TURNS.top.down, VIEW_TURNS.top.round, { half: 45 }),
    cameraAt("perspective", focus, 0.6, 0.7, { away: 90 }),
    cameraAt("orthographic, turned", focus, 0.5, 2.1, { half: 45 }),
  ];

  for (const [how, m] of placed) {
    const back = inverted(m);
    t.ok(!!back, `the hill ${how}: its placing has no inverse`);
    if (!back) continue;
    for (const c of cameras(put(m, on(30, 30)))) {
      const words = `the hill ${how}, ${c.name}`;
      for (const [x, z] of samples) {
        const seen = put(m, on(x, z)), s = c.screen(seen);
        if (!s) {
          t.ok(false, `${words}: the point over ${x}, ${z} is behind the camera`);
          continue;
        }
        const aim = c.ray(s.x, s.y), ray: Ray = { from: aim.from, way: unit(aim.way) ?? X };
        const far = hitShape(shape, m, ray), plain = hitShapeLinear(shape, m, ray);
        t.ok(far !== null && plain !== null && Math.abs(far - plain) < 1e-9, () => `${words}: the ray to ${x}, ${z} meets the hill at ${far}, every triangle in turn at ${plain}`);
        if (far === null) continue;
        // What is met lies on the hill, and is not behind the point aimed at.
        const hit = along(ray, far), own = put(back, hit);
        t.near(own.y, high(own.x, own.z) ?? Number.NaN, 1e-5, `${words}: the height of what the ray to ${x}, ${z} meets`);
        t.ok(far <= dot(sub(seen, ray.from), ray.way) + 1e-6, `${words}: the ray to ${x}, ${z} meets the hill behind the point aimed at`);
        if (c.name === "top") t.ok(apart(hit, seen) < 1e-6, `${words}: straight down the ray to ${x}, ${z} meets another point`);
      }
      const beside = c.screen(add(put(m, on(30, 30)), times(c.right, 200)));
      const past = beside && c.ray(beside.x, beside.y);
      t.ok(!!past && hitShape(shape, m, past) === null && hitShapeLinear(shape, m, past) === null, `${words}: a ray two hundred steps beside the hill meets it`);
    }
  }

  // The ground under the pointer, as the tools follow a ray to it (tools/groundHit.ts).
  const floor = { floor: (x: number, z: number) => high(x, z) };
  for (const c of cameras(on(30, 30)))
    for (const [x, z] of samples) {
      const seen = on(x, z), s = c.screen(seen);
      if (!s) {
        t.ok(false, `the ground, ${c.name}: the point over ${x}, ${z} is behind the camera`);
        continue;
      }
      const aim = c.ray(s.x, s.y), way = unit(aim.way) ?? X;
      const met = groundUnder({ ray: { from: [aim.from.x, aim.from.y, aim.from.z], way: [way.x, way.y, way.z] }, pixel: 1 }, floor);
      const words = `the ground, ${c.name}: the ray to ${x}, ${z}`;
      t.ok(!!met && offRay(met, aim) < 1e-6, `${words} meets the ground off its line`);
      // The first ground on its way: not ground behind the point aimed at.
      t.ok(!!met && dot(sub(met, aim.from), way) <= dot(sub(seen, aim.from), way) + 0.1, `${words} meets ground behind the point aimed at`);
      t.near(met?.y, met ? (high(met.x, met.z) ?? Number.NaN) : Number.NaN, 0.05, `${words}: the height where it meets the ground`);
      if (c.name === "top") t.ok(!!met && Math.abs(met.x - x) < 1e-6 && Math.abs(met.z - z) < 1e-6 && Math.abs(met.y - seen.y) < 0.01, `${words} meets another point straight down`);
      // A level: where the ray crosses the height of the point aimed at is that point.
      const level = onLevel(aim, seen.y);
      t.ok(!!level && Math.abs(level.x - x) < 1e-6 && Math.abs(level.z - z) < 1e-6, `${words} crosses its level elsewhere`);
    }

  // A place dragged over the ground follows the pointer and keeps its height over the floor.
  const from = on(10, 10), to = on(25, 40), dragged = onSurface({ ...from, y: from.y + 2 }, from, to, high);
  t.ok(!!dragged && dragged.dx === 15 && dragged.dz === 30 && Math.abs(dragged.dy - (to.y - from.y)) < 1e-9 && dragged.turn === 0, () => `a place dragged over the ground moves ${JSON.stringify(dragged)}`);
  t.same(onSurface(from, from, null, high), null, "a place dragged over no ground");
}

// ---- all of it ------------------------------------------------------------------------------------------------------

const GROUPS: [string, (t: Tally) => void][] = [
  ["perspective", perspective],
  ["orthographic", orthographic],
  ["handles", handles],
  ["selection", choosing],
  ["surface picking", surfaces],
];

/** Every check of the view, group by group. A group that stops with an error is failed, with the error's words. */
export function viewChecks(): ViewReport {
  const groups = GROUPS.map(([name, run]): GroupReport => {
    const t = new Tally();
    try {
      run(t);
    } catch (e) {
      t.ok(false, `stopped: ${e instanceof Error ? e.message : String(e)}`);
    }
    return { name, checks: t.checks, failed: t.failed };
  });
  return { checks: groups.reduce((n, g) => n + g.checks, 0), failed: groups.reduce((n, g) => n + g.failed.length, 0), groups };
}
