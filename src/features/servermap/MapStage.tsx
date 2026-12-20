// One of the client's maps in 3D: the canvas, its camera and what is said over it. Only drawn when something changed.

import { useEffect, useRef, useState, type RefObject } from "react";
import { ArrowDownToLine, RotateCcw } from "lucide-react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import type { ClientMap, Loading } from "./legacyGround";
import { missingText } from "./clientScene";
import { flyCamera } from "../gameview/flyCamera";
import { fieldBounds, problemCovers, VIEW_FOV } from "../gameview/gameView";
import { rendererNote } from "./renderer";
import { gpuTime, type TimerGl } from "./perf/gpuTime.ts";
import type { StageInfo } from "./perf/stageInfo.ts";
import { pixelOf, type BeforeView } from "./drawShapes";
import { viewRects, VIEW_NAMES, type Split, type ViewKind } from "./splitViews.ts";
import { VIEW_TURNS, awayAt, halfAt, viewOf, type Lens, type Projection, type ViewName } from "./cameraViews.ts";
import type { GameStage, GameView } from "../gameview/useGameView";
import { FlyHint, GameViewWords } from "../gameview/GameViewWords";

/** Positions are the game's. What you add to `scene` (in three.js's space: z negated) is yours to take out again: the stage is
 *  kept when its tab is left. */
export interface StageHandle extends GameStage {
  /** Draws a picture soon. Call it after every change. */
  draw: () => void;
  /** Looks at something of this size, from where the camera looks now; not at a place that is none. */
  goTo: (x: number, y: number, z: number, size: number) => void;
  /** Looks straight down on the whole map, north (+z) up. */
  above: () => void;
  /** "game": the game's picture is under the canvas, which draws only the studio's overlays on it. */
  mode: "studio" | "game";
  /** The map's own fog start and end over a field (atmosphere/AtmospherePanel); null: the studio's clear air. */
  mapFog: [number, number] | null;
  /** The edited (perspective) view's rectangle in the canvas, as three.js counts it: CSS pixels from the lower left, `z`
   *  wide and `w` high (TransformControls' `viewport`). Always the same object; each picture sets it. */
  mainView: THREE.Vector4;
  /** `frame`, the pictures drawn so far; `calls` and `triangles`, the last one's, summed over its views (useStageStats). */
  info: Readonly<StageInfo>;
  /** How far from the camera the client's grass is drawn, in the game's steps; Infinity: however far (`setGrassFar`). */
  grassFar: number;
  setGrassFar: (steps: number) => void;
  /** What the client's map drawn here says of itself (perf/PerfPanel): the number of the map, the asset requests not
   *  answered yet, and how long its last pick and its last ground update took (null: none yet). null: no map. */
  meters: () => { number: number | null; pending: number; pick: number | null; terrain: number | null } | null;
  /** The camera the edited view is drawn with: `camera` itself, or the orthographic one that stands where it does and
   *  looks the same way. Rays, handles and sizes on the screen are counted with it, so they agree with the picture.
   *  Read it when it is used: it is brought up to date then. */
  readonly eye: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  /** How the edited view is seen and moved in, as it is now. */
  readonly lens: Lens;
  /** The game's own picture is a perspective one: an orthographic one is not taken while it is shown. */
  setProjection: (to: Projection) => void;
  /** One of the six views along an axis, orthographic, of what the camera looks at now. */
  setView: (to: ViewName) => void;
  /** On foot: the camera stands at a person's height on the ground and the fly keys walk. */
  setWalk: (on: boolean) => void;
  /** Shows only what lies between two heights (a dungeon's storey) in the studio's picture, in every view; null:
   *  everything. The game's own picture always shows all. */
  setBand: (band: readonly [number, number] | null) => void;
  /** Takes the camera to another floor where it is: what it looks at comes to height `y` (on foot, its feet). `top`:
   *  the height the floor above begins at, which the camera stays under, so it is inside the storey it goes to. */
  toHeight: (y: number, top?: number) => void;
  /** The height the camera is at, as `toHeight` counts it: of what it looks at, on foot of its feet. */
  heightNow: () => number;
  setSpeed: (to: number) => void;
  /** Slides the camera, turned and as high as it is, until it looks at the ground at `x`, `z` (the game's): a click on
   *  a small map goes there. */
  moveOver: (x: number, z: number) => void;
  /** Where the camera looks at the ground, in the game's steps: what a small map marks. */
  lookedAt: () => { x: number; y: number; z: number };
  /** Turns the camera about `about` (else what it looks at) while the left button of `down` stays held. */
  orbit: (down: PointerEvent, about?: THREE.Vector3 | null) => void;
  /** The size of a pixel one step along a ray from `eye`, in a view `high` pixels high: what is picked counts a pixel
   *  as that times its distance. shortcut: an orthographic pixel is as large at every distance, so this is exact where
   *  the camera looks and off by the depth before or behind it over the distance to there (a tenth, at most a fifth,
   *  of the picking's reach); give the picking a size of its own if that ever shows. */
  pixel: (high: number) => number;
  /** `run` after every picture, so what follows the camera is told of each move. The answer stops it. */
  watch: (run: () => void) => () => void;
}

interface Stage extends StageHandle {
  canvas: HTMLCanvasElement;
  /** The map's size as the page knows it, in steps (0: none): the field From above and `overview` frame while the stage
   *  has no map of its own. */
  side: number;
  /** Looks at the whole map, as when it is first shown; with no bounds (no map, no `side`) the camera stays. */
  overview: () => void;
  map: ClientMap | null;
  number: number | null;
  /** The id of what the map came from. */
  source: string | null;
  /** The renderer ANGLE reports (WEBGL_debug_renderer_info), or null. */
  renderer: string | null;
  /** The graphics card dropped it. */
  lost: boolean;
  onLost: () => void;
  show: (map: ClientMap) => void;
  /** Stops the load and frees the map. */
  clear: () => void;
  stop: AbortController;
  resize: (width: number, height: number) => void;
  dispose: () => void;
  setMode: (mode: StageHandle["mode"]) => void;
  /** The views chosen (splitViews.ts); the game view always has one. */
  split: Split;
  setSplit: (split: Split) => void;
  /** After each picture. */
  onDrawn: () => void;
}

/** The last map is kept for coming back to its tab. Another map, project or client index frees it. */
let kept: Stage | null = null;
let project = useApp.getState().projectRun;
useApp.subscribe((s) => {
  if (s.projectRun === project) return;
  project = s.projectRun;
  if (kept?.canvas.isConnected) kept.clear();
  else drop();
});
const drop = () => {
  kept?.dispose();
  kept = null;
};

/** As far as the air stays clear, and from there to nothing, over a field. */
const CLEAR = 900, HAZE = 3500;
/** Where each look-only view looks from (three.js's space) and what is up in it: from above, north (-z) is up, as in
 *  `above`; the front is the south, where a map is first seen from; the side is the east. */
const FROM: Record<Exclude<ViewKind, "main">, { from: [number, number, number]; up: [number, number, number] }> = {
  above: { from: [0, 1, 0], up: [0, 0, -1] }, front: { from: [0, 0, 1], up: [0, 1, 0] }, side: { from: [1, 0, 0], up: [0, 1, 0] },
};
/** The least height the look-only views count with (the fly camera's), and the least the edited camera is taken to look
 *  down by: flatter than that, what it looks at would be at the horizon. */
const NEAREST = 8, FLATTEST = 0.5;
/** How high the eyes are over the floor on foot, in steps. No evidence of the game's own was looked for: a ruling. */
const EYE_HEIGHT = 1.7;
/** How far behind `camera` an orthographic view's own camera stands, in steps: more than any map is across, so what is
 *  beside and behind the place looked at is in the picture, and near enough for a ray to reach the ground
 *  (tools/groundHit.ts looks 12,000 steps along one). */
const BACK = 4000;
/** How far under the floor above the camera stays when it goes into a storey. */
const HEADROOM = 0.5;
/** Nothing is cut from the picture. */
const NO_CUT: THREE.Plane[] = [];
/** `b` as a three.js box; null for none. */
const boxOf = (b: { min: [number, number, number]; max: [number, number, number] } | null) => b && new THREE.Box3(new THREE.Vector3(...b.min), new THREE.Vector3(...b.max));

/** The game view's picture: clear where nothing is drawn, the map's ground drawn first and into depth only, so the overlays
 *  hide behind hills. Undone right after, so the studio view is as it was. */
function gameOnly(renderer: THREE.WebGLRenderer, scene: THREE.Scene, map: ClientMap | null): () => void {
  const undo: (() => void)[] = [];
  const set = <T extends object, K extends keyof T>(o: T, key: K, value: T[K]) => {
    const was = o[key];
    o[key] = value;
    undo.push(() => void (o[key] = was));
  };
  set(scene, "background", null);
  const alpha = renderer.getClearAlpha();
  renderer.setClearAlpha(0);
  undo.push(() => renderer.setClearAlpha(alpha));
  map?.group.traverse((o) => {
    if (!(o instanceof THREE.Mesh)) return;
    set(o, "renderOrder", -1); // before every overlay, which then cannot draw where a hill is in front
    for (const m of [o.material].flat() as THREE.Material[]) set(m, "colorWrite", false);
  });
  return () => undo.reverse().forEach((f) => f());
}

function makeStage(): Stage {
  const canvas = document.createElement("canvas");
  canvas.className = "absolute inset-0 size-full";
  canvas.tabIndex = -1; // takes the keys once clicked, or when Enter or Escape leaves a field of the panel; Tab passes it by
  canvas.role = "img";
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: "high-performance" });
  const gl = renderer.getContext(), unmasked = gl.getExtension("WEBGL_debug_renderer_info");
  const value: unknown = unmasked ? gl.getParameter(unmasked.UNMASKED_RENDERER_WEBGL) : null, named = typeof value === "string" ? value : null; // which Direct3D ANGLE runs on
  renderer.setClearAlpha(1); // the studio view clears opaque, as without `alpha`; the game view clears to nothing (gameOnly)
  // The game picture's field of view in both views, so the overlays lie on it.
  const scene = new THREE.Scene(), camera = new THREE.PerspectiveCamera(VIEW_FOV, 1, 1, 8000), lights = new THREE.Group(), box = new THREE.Box3();
  camera.rotation.order = "YXZ";
  scene.add(lights);
  let frame = 0, before = 0;
  const flat = new THREE.OrthographicCamera(), canvasSize = new THREE.Vector2(), mainView = new THREE.Vector4(0, 0, 1, 1);
  const info: StageInfo = { frame: 0, calls: 0, triangles: 0, cpu: 0, gpu: null, gpuMeasured: false, shown: null, instances: null, textures: 0, geometries: 0 };
  const card = gpuTime(gl as unknown as TimerGl);
  info.gpuMeasured = card.measured;
  // The edited view as an orthographic one: `camera` stays where it is and is what flies; this one is set from it.
  // `away`: how far ahead `camera` looks at what the picture is of: where a perspective picture of `half` is taken from.
  const ortho = new THREE.OrthographicCamera(), seen = { projection: "perspective" as Projection, half: 100, away: 100, walk: false }, watchers = new Set<() => void>();

  /** The planes a storey shown alone is cut by (`setBand`). */
  let cut: THREE.Plane[] = NO_CUT;
  const height = () => {
    const { x, y, z } = camera.position;
    return y - (stage.map?.floor(x, -z, y) ?? Math.min(box.min.y, y));
  };
  /** A look-only view's camera: straight at the point the edited camera looks at on level ground (as far ahead as it is
   *  high; the flatter it looks the further, to twice), showing as much as the edited camera sees at that distance. */
  const ahead = () => camera.getWorldDirection(new THREE.Vector3());
  /** How far ahead the camera looks at something: where its view meets level ground (as far as it is high; the flatter
   *  it looks the further, to twice), or what an orthographic picture was last set to. */
  const reach = () => (seen.projection === "orthographic" ? seen.away : Math.max(NEAREST, height()) / Math.max(-ahead().y, FLATTEST));
  const focus = () => ahead().multiplyScalar(reach()).add(camera.position);
  /** The height of what the camera looks at: of the dungeon floor its view meets (of those shown), else of `focus`. */
  const lookedHeight = () => {
    const { x, y, z } = camera.position, way = ahead();
    return stage.map?.rayFloor?.([x, y, -z], [way.x, way.y, -way.z])?.y ?? focus().y;
  };
  /** The edited view's camera, up to date. An orthographic one stands `BACK` behind `camera`. */
  const eye = () => {
    if (seen.projection === "perspective") return camera;
    const aspect = mainView.z / mainView.w;
    [ortho.top, ortho.bottom, ortho.right, ortho.left] = [seen.half, -seen.half, seen.half * aspect, -seen.half * aspect];
    [ortho.near, ortho.far] = [1, BACK + camera.far];
    ortho.quaternion.copy(camera.quaternion);
    ortho.position.copy(camera.position).addScaledVector(ahead(), -BACK);
    ortho.updateProjectionMatrix();
    ortho.updateMatrixWorld();
    return ortho;
  };
  const lookFrom = (kind: Exclude<ViewKind, "main">, aspect: number) => {
    const away = reach(), half = seen.projection === "orthographic" ? seen.half : halfAt(away, camera.fov), { from, up } = FROM[kind];
    const focus = ahead().multiplyScalar(away).add(camera.position);
    [flat.top, flat.bottom, flat.right, flat.left] = [half, -half, half * aspect, -half * aspect];
    [flat.near, flat.far] = [1, 2 * camera.far]; // it stands beyond the map, and sees to beyond it
    flat.up.set(...up);
    flat.position.set(...from).multiplyScalar(camera.far).add(focus);
    flat.lookAt(focus);
    flat.updateProjectionMatrix();
    return flat;
  };
  let rectsOf: { split: Split; width: number; high: number; views: ReturnType<typeof viewRects> } = { split: "one", width: -1, high: -1, views: [] };
  const running: (() => void)[] = [];
  const render = () => {
    const began = performance.now();
    card.begin();
    const ratio = Math.min(devicePixelRatio, 2);
    if (renderer.getPixelRatio() !== ratio) renderer.setPixelRatio(ratio);
    const split: Split = stage.mode === "game" ? "one" : stage.split; // the game's own picture has one view
    const { x: width, y: high } = renderer.getSize(canvasSize);
    // The views' rectangles change only with the split and the canvas: they are not made again for each picture.
    if (rectsOf.split !== split || rectsOf.width !== width || rectsOf.high !== high) rectsOf = { split, width, high, views: viewRects(split, width, high) };
    const views = rectsOf.views, main = views[0]!;
    if (canvas.dataset.split !== split) canvas.dataset.split = split; // pointers are measured by it (splitViews.ts), with the camera of the same picture
    mainView.set(main.x, high - main.y - main.height, main.width, main.height);
    camera.aspect = main.width / main.height;
    const up = Math.max(0, height());
    camera.near = THREE.MathUtils.clamp(up / 50, 0.3, 30);
    camera.updateProjectionMatrix();
    // Set one by one here and below: a pair made to be taken apart is still a list made for every picture.
    if (scene.fog instanceof THREE.Fog) {
      scene.fog.near = stage.mapFog ? stage.mapFog[0] : CLEAR + 2 * up; // from above, all is clear
      scene.fog.far = stage.mapFog ? stage.mapFog[1] : CLEAR + 2 * up + HAZE;
    }
    renderer.clippingPlanes = stage.mode === "game" ? NO_CUT : cut; // a storey shown alone, in the studio's picture
    const undo = stage.mode === "game" ? gameOnly(renderer, scene, stage.map) : null;
    renderer.setScissorTest(views.length > 1);
    info.calls = info.triangles = 0;
    info.shown = info.instances = null;
    for (const v of views) {
      const from = v.kind === "main" ? eye() : lookFrom(v.kind, v.width / v.height), low = high - v.y - v.height;
      // What this view sees of the placed models is what it draws of them; the main view's count is the one said.
      const saw = stage.map?.seen(from, stage.mode === "game" ? Infinity : stage.grassFar) ?? null;
      if (saw && v === main) ((info.shown = saw.shown), (info.instances = saw.total));
      if (from !== camera && scene.fog instanceof THREE.Fog) ((scene.fog.near = from.far), (scene.fog.far = 2 * from.far)); // from that far the air would hide the map
      renderer.setViewport(v.x, low, v.width, v.height);
      renderer.setScissor(v.x, low, v.width, v.height);
      // What sets itself for the view about to be drawn (the labels: those it does not show are not drawn at all).
      for (const child of scene.children) (child.userData.beforeView as BeforeView | undefined)?.(from, v.height);
      renderer.render(scene, from);
      info.calls += renderer.info.render.calls;
      info.triangles += renderer.info.render.triangles;
    }
    info.frame++;
    undo?.();
    card.end();
    info.gpu = card.ms;
    info.textures = renderer.info.memory.textures;
    info.geometries = renderer.info.memory.geometries;
    stage.onDrawn();
    // A watcher may stop itself or start another while they run: they are run from a list that is kept, not made anew.
    running.length = 0;
    for (const run of watchers) running.push(run);
    for (const run of running) run();
    info.cpu = performance.now() - began;
  };
  const tick = (now: number) => {
    frame = 0;
    const flying = fly.step(before ? Math.min(0.1, (now - before) / 1000) : 0);
    before = flying ? now : 0;
    render();
    if (flying) draw();
  };
  const draw = () => {
    if (!frame && !stage.lost) frame = requestAnimationFrame(tick);
  };
  const look = (at: THREE.Vector3, away: number, down: number, turn: number) => {
    camera.rotation.set(-down, turn, 0);
    camera.position.copy(at).add(new THREE.Vector3(0, 0, away).applyEuler(camera.rotation));
    // An orthographic picture shows as much of it as a perspective one from there would.
    if (seen.projection === "orthographic") [seen.away, seen.half] = [away, halfAt(away, camera.fov)];
    draw();
  };
  const setProjection = (to: Projection) => {
    if (seen.projection === to || (to === "orthographic" && stage.mode === "game")) return;
    if (to === "orthographic") {
      [seen.away, seen.walk] = [reach(), false];
      seen.half = halfAt(seen.away, camera.fov);
    } // back: `camera` already stands where a perspective picture shows as much (`zoom`)
    seen.projection = to;
    draw();
  };
  /** How far away something this wide and high fills the canvas. */
  const distance = (width: number, high: number) => Math.max(high, width / camera.aspect) / 2 / Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
  /** The map's bounds: its own once shown, else the field of the size the page knows, else none: an empty
   *  box would put the camera at -Infinity. */
  const bounds = () => (!box.isEmpty() ? box : boxOf(fieldBounds(stage.side)));
  /** Looks at the whole of `b`, from its side and above. */
  const fit = (b: THREE.Box3) => {
    const size = b.getSize(new THREE.Vector3());
    camera.far = Math.max(8000, size.length() * 4);
    look(b.getCenter(new THREE.Vector3()), distance(size.x, size.z) * 1.1, 0.9, 0);
  };

  const light = (field: boolean) => {
    lights.clear();
    lights.add(new THREE.HemisphereLight(0xffffff, field ? 0x9a927e : 0xb8b0a0, field ? 2.1 : 3));
    if (field) {
      const sun = new THREE.DirectionalLight(0xfff2d8, 1.7);
      sun.position.set(-0.5, 1, 0.6);
      lights.add(sun);
    }
    scene.background = new THREE.Color(field ? 0xa9c6df : 0x15171c);
    scene.fog = field ? new THREE.Fog(0xb3cce6) : null;
  };

  const stage: Stage = {
    scene, camera, canvas, draw, renderer: named, info, mainView, split: "one",
    grassFar: Infinity,
    setGrassFar: (steps) => {
      const far = steps > 0 ? steps : Infinity;
      if (far !== stage.grassFar) ((stage.grassFar = far), draw());
    },
    meters: () => (stage.map ? { number: stage.number, pending: stage.map.pending(), pick: stage.map.timed.pick, terrain: stage.map.timed.terrain } : null),
    get eye() {
      return eye();
    },
    get lens() {
      const flat = seen.projection === "orthographic";
      return { projection: seen.projection, view: flat ? viewOf(-camera.rotation.x, camera.rotation.y) : null, half: seen.half, walk: seen.walk, speed: fly.speed() };
    },
    setProjection,
    setView: (to) => {
      if (stage.mode === "game") return;
      const at = focus(), { down, round } = VIEW_TURNS[to];
      setProjection("orthographic");
      // Not `look`: the picture stays as large as it was made.
      camera.rotation.set(-down, round, 0);
      camera.position.copy(at).add(new THREE.Vector3(0, 0, seen.away).applyEuler(camera.rotation));
      draw();
    },
    setBand: (band) => {
      cut = band ? [new THREE.Plane(new THREE.Vector3(0, 1, 0), -band[0]), new THREE.Plane(new THREE.Vector3(0, -1, 0), band[1])] : NO_CUT;
      draw();
    },
    heightNow: () => (seen.walk ? camera.position.y - EYE_HEIGHT : lookedHeight()),
    toHeight: (y, top) => {
      if (!Number.isFinite(y)) return;
      const over = seen.walk ? EYE_HEIGHT : camera.position.y - lookedHeight();
      camera.position.y = y + (top === undefined || seen.walk ? over : Math.min(over, Math.max(EYE_HEIGHT, top - y - HEADROOM)));
      draw();
    },
    setWalk: (on) => {
      if (seen.walk === on) return;
      if (on) setProjection("perspective");
      seen.walk = on;
      const y = on ? feet(camera.position) : null;
      if (y !== null) camera.position.y = y;
      if (on) camera.rotation.x = 0; // on foot one looks ahead, not at the ground the camera was over
      draw();
    },
    pixel: (high) => (seen.projection === "orthographic" ? (2 * seen.half) / high / (BACK + seen.away) : pixelOf(camera, high)),
    setSpeed: (to) => fly.setSpeed(to),
    orbit: (down, about) => fly.orbit(down, about ?? focus()),
    moveOver: (x, z) => {
      if (!Number.isFinite(x) || !Number.isFinite(z)) return;
      // How far ahead the camera looks goes by the ground under it, which is another after the slide: a few times.
      for (let i = 0; i < 3; i++) {
        const at = focus();
        camera.position.x += x - at.x;
        camera.position.z += -z - at.z;
      }
      const y = seen.walk ? feet(camera.position) : null;
      if (y !== null) camera.position.y = y;
      draw();
    },
    lookedAt: () => {
      const at = focus();
      return { x: at.x, y: at.y, z: -at.z };
    },
    watch: (run) => (watchers.add(run), () => void watchers.delete(run)),
    map: null, number: null, source: null, side: 0, lost: false, onLost: () => undefined, stop: new AbortController(), mode: "studio", mapFog: null, onDrawn: () => undefined,
    setMode: (mode) => {
      if (stage.mode === mode) return;
      if (mode === "game") setProjection("perspective"); // the game draws a perspective picture only
      stage.mode = mode;
      draw();
    },
    setSplit: (split) => {
      if (stage.split === split) return;
      stage.split = split;
      draw();
    },
    goTo: (x, y, z, size) => {
      if (![x, y, z, size].every(Number.isFinite)) return;
      // An orthographic view keeps the axis it looks along; a perspective one comes down to see the thing from its side.
      look(new THREE.Vector3(x, y, -z), distance(size, size) * 1.6, seen.projection === "orthographic" ? -camera.rotation.x : THREE.MathUtils.clamp(-camera.rotation.x, 0.35, 1), camera.rotation.y);
    },
    above: () => {
      const b = bounds();
      if (!b) return;
      const size = b.getSize(new THREE.Vector3()), centre = b.getCenter(new THREE.Vector3()).setY(b.max.y);
      look(centre, distance(size.x, size.z) * 1.04, Math.PI / 2, 0);
    },
    overview: () => {
      const b = bounds();
      if (b) fit(b);
    },
    show: (map) => {
      if (stage.map === map) return draw();
      stage.map = map;
      scene.add(map.group);
      light(map.field);
      box.setFromObject(map.group);
      if (box.isEmpty()) box.set(new THREE.Vector3(0, 0, -100), new THREE.Vector3(100, 10, 0));
      fit(box);
    },
    clear: () => {
      stage.stop.abort();
      stage.map?.dispose();
      stage.map = stage.number = stage.source = null;
      cut = NO_CUT; // a storey shown alone was that map's
      box.makeEmpty(); // a map gone leaves no bounds
      draw();
    },
    resize: (width, high) => {
      if (!width || !high) return;
      renderer.setSize(width, high, false);
      render(); // at once: the new size wiped the canvas; the camera's shape is its view's, set there
    },
    dispose: () => {
      stage.lost = true; // it says so itself below, and nothing is drawn any more
      stage.onLost = () => undefined;
      cancelAnimationFrame(frame);
      fly.dispose();
      stage.clear();
      canvas.remove();
      card.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
  /** Where the eyes are on foot over `at`; null where the map has no floor. */
  const feet = (at: THREE.Vector3) => {
    const floor = stage.map?.floor(at.x, -at.z, at.y) ?? null;
    return floor === null ? null : floor + EYE_HEIGHT;
  };
  const fly = flyCamera(canvas, camera, height, draw, () => mainView.w, {
    half: () => (seen.projection === "orthographic" ? seen.half : null),
    // `camera` goes as near as a perspective picture of that much is taken from, so what follows it (the game's
    // picture, the monsters drawn near it, the way back to a perspective view) is of what is seen.
    zoom: (by) => {
      const half = THREE.MathUtils.clamp(seen.half * by, 1, camera.far), away = awayAt(half, camera.fov);
      camera.position.addScaledVector(ahead(), seen.away - away);
      [seen.half, seen.away] = [half, away];
    },
    feet: () => (seen.walk ? feet : null),
  });
  canvas.addEventListener("webglcontextlost", () => {
    stage.lost = true;
    stage.onLost();
  });
  return stage;
}

/** Where a map comes from; `id` tells its loads apart. */
export interface MapSource { id: string; load: (stop: AbortSignal) => Promise<ClientMap> }

/** `onMap`: the map once it is there, and null when it is gone. `loaded`: it was not kept, so the camera shows the whole of
 *  it. `handle` is set before that. `box`: this 3D box, and `view` the game view in it (useGameView, MapPage's);
 *  `onStudio`: [Studio view] once the game view stopped. `side`: the map's size as the page knows it, framed until the map
 *  is there. `split`: the views the studio's picture is shown in (splitViews.ts). */
export default function MapStage({ number, handle, onMap, source, box, view, onStudio, side, split = "one" }: { number: number; handle: RefObject<StageHandle | null>; onMap: (map: ClientMap | null, loaded?: boolean) => void; source: MapSource; box: RefObject<HTMLDivElement | null>; view: GameView; onStudio: () => void; side: number; split?: Split }) {
  const stage = useRef<Stage | null>(null), tell = useRef(onMap);
  tell.current = onMap;
  const drawn = useRef(view.drawn);
  drawn.current = view.drawn;
  const run = useApp((s) => s.projectRun);
  const [again, setAgain] = useState(0);
  const [loading, setLoading] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [models, setModels] = useState<Loading | null>(null);
  const [missing, setMissing] = useState<string[]>([]);
  const [drawnOn, setDrawnOn] = useState<ReturnType<typeof rendererNote> | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (kept?.lost) drop();
    let mine: Stage;
    try {
      mine = kept ??= makeStage();
    } catch (e) {
      return setProblem(`The studio draws the map on Direct3D 11 only, and this PC could not start it: ${errorMessage(e)}`);
    }
    mine.onLost = () => setProblem("The graphics card stopped drawing the map.");
    const ahead = new THREE.Vector3();
    mine.onDrawn = () => drawn.current(mine.camera.position, mine.camera.getWorldDirection(ahead));
    stage.current = mine;
    setDrawnOn(rendererNote(mine.renderer));
    handle.current = mine;
    box.current!.prepend(mine.canvas);
    const size = new ResizeObserver(([e]) => mine.resize(e!.contentRect.width, e!.contentRect.height));
    size.observe(box.current!, { box: "device-pixel-content-box" }); // also when the window goes to a sharper screen
    return () => {
      size.disconnect();
      stage.current = null;
      handle.current = null;
      mine.onLost = () => undefined;
      mine.onDrawn = () => undefined;
      mine.setMode("studio"); // a kept stage comes back as the studio view
      mine.canvas.remove();
      if (mine.source === null || mine.lost) drop();
    };
  }, [again, handle, box]);
  useEffect(() => stage.current?.setMode(view.look), [view.look, again]);
  useEffect(() => stage.current?.setSplit(split), [split, again]);

  useEffect(() => {
    const mine = stage.current;
    if (!mine) return;
    if (mine.number !== number) mine.clear(); // the map of another tab
    mine.side = side;
    if (!mine.map) mine.overview(); // the camera starts over the whole field, not at its corner
    const stop = new AbortController();
    mine.canvas.ariaLabel = `Map ${number} in 3D`;
    setProblem(null);
    setNote(null);
    setLoading(true);
    void (async () => {
      try {
        const same = mine.map !== null && mine.number === number && mine.source === source.id;
        if (!same) {
          mine.clear();
          mine.stop = stop;
          mine.number = number;
          mine.show(await source.load(stop.signal));
          mine.source = source.id;
        }
        const map = mine.map!;
        setNote(map.note);
        // The models come in behind the ground: each one drawn as it comes.
        map.onChange = () => (setModels(map.loading), setMissing([...map.missing]), mine.draw());
        map.onChange();
        tell.current(map, !same);
        setLoading(false);
      } catch (e) {
        if (stop.signal.aborted) return;
        setLoading(false);
        mine.clear();
        tell.current(null);
        setProblem(errorMessage(e));
      }
    })();
    return () => {
      stop.abort();
      if (mine.map) mine.map.onChange = () => undefined;
      if (mine.source === null) mine.clear();
      setModels(null);
      setMissing([]);
      tell.current(null);
    };
  }, [number, run, again, source]);

  const chip = "rounded-md bg-bg-0/90 px-2 py-1 text-xs text-text-1", says = view.seen;
  return (
    <div ref={box} data-game-box className="relative min-h-0 flex-1 overflow-hidden bg-bg-0">
      {/* The look-only views: each lies over its part of the canvas and takes the pointer there, so the canvas, its camera
          and the page's tools hear nothing of it. */}
      {viewRects(view.look === "game" ? "one" : split, 100, 100).map((v) => v.kind !== "main" && (
        <div
          key={v.kind} title={`${VIEW_NAMES[v.kind]}: this view only shows the map. Choose and edit in the view at the top left.`}
          className={`absolute cursor-default border-line ${v.x ? "border-l" : ""} ${v.y ? "border-t" : ""}`} style={{ left: `${v.x}%`, top: `${v.y}%`, width: `${v.width}%`, height: `${v.height}%` }}
          onClick={(x) => x.stopPropagation()} onContextMenu={(x) => x.preventDefault()}
        >
          <span className="absolute top-1 left-1 bg-bg-0/90 px-1.5 py-0.5 text-xs text-text-1">{VIEW_NAMES[v.kind]}</span>
        </div>
      ))}
      {problem && problemCovers(says) ? (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-bg-0/90 p-6 text-center text-sm text-text-1" role="alert">
          <p className="max-w-xl">{problem}</p>
          <Button icon={RotateCcw} onClick={() => setAgain(again + 1)}>Load again</Button>
        </div>
      ) : (
        <div className="pointer-events-none absolute inset-x-3 bottom-3 flex items-end justify-between gap-3">
          <div className="flex flex-col items-start gap-2">
            {problem && (
              <div role="alert" className="pointer-events-auto flex max-w-md flex-col items-start gap-2 rounded-md border border-line bg-bg-0/95 p-3 text-sm text-text-1">
                <p>{problem}</p>
                <Button icon={RotateCcw} onClick={() => setAgain(again + 1)}>Load again</Button>
              </div>
            )}
            <GameViewWords view={view} onStudio={onStudio} />
            <p role="status" className={loading ? chip : "sr-only"}>{loading ? "Loading the map…" : "The map is loaded"}</p>
            {models && <p className={chip} role="status">{`Loading the models: ${models.done} of ${models.total}`}</p>}
            {note && <p className={`${chip} max-w-xl`}>{note}</p>}
            {missing.length > 0 && (
              <details className={`${chip} pointer-events-auto max-w-md`}>
                <summary className="cursor-pointer text-warn">{missingText(missing)}</summary>
                <ul className="mt-1 max-h-60 overflow-auto break-all" data-selectable>{missing.map((m, i) => <li key={i}>{m}</li>)}</ul>
              </details>
            )}
            {drawnOn && <p className={`${chip} max-w-xl ${drawnOn.kind === "fine" || drawnOn.kind === "unknown" ? "" : "text-warn"}`}>{drawnOn.words}</p>}
            <FlyHint />
          </div>
          <div className="pointer-events-auto flex items-end gap-2">
            {!models && (
              <Button icon={RotateCcw} onClick={() => (stage.current?.clear(), setAgain(again + 1))} title="Read the map and its models again, for files that changed or were missing">
                Load again
              </Button>
            )}
            <Button icon={ArrowDownToLine} onClick={() => stage.current?.above()}>From above</Button>
          </div>
        </div>
      )}
    </div>
  );
}
