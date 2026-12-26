// A three.js viewport for read-only model and effect previews: orbit camera fitted to the model, textured or
// shaded meshes, wireframe, grid and axes. Geometry arrives already converted to three.js's right-handed space.
// A row's model, a file's mesh and the record editor's stage are all drawn here. When the graphics card takes the
// drawing away, the view is made anew with what it showed, where it looked.

import { useEffect, useRef, useState } from "react";
import { Pause, RotateCw } from "lucide-react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { alphaCut } from "./alphaCut";
import { put } from "./meshBuffers.ts";
import { viewPicture } from "./modelPicture";
import { drawnBox as pictureBox } from "../lib/legacy/iconPicture";
import { distanceOf, drawnBox, FOV, groundOf, halfTurns, riseOf, stageLight, type StageLight } from "./stage.ts";
import { drawLens, freeAt, pickAt, placeOf, seenParts, spotAt, type PressAt, type SeenPart, type Spot, type StagePick } from "./stagePick.ts";

/** What a lens shows: see `ViewportHandle.setLens`. */
export interface StageLens { to: HTMLCanvasElement; at: [number, number, number]; spot?: Spot | null; factor: number }
import type { Studio } from "./stageStudio.ts";
import { lessMotion } from "../lib/motion.ts";
import { useMotion } from "../lib/useMotion.ts";
import { useTheme } from "../lib/useTheme.ts";
import { NO_REMAKES, afterLoss } from "./viewRemake.ts";

export interface ViewTexture {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
  /** The texture has transparent texels: cut them out (alpha test), as the client draws alpha-tested parts. */
  alpha: boolean;
}

export interface ViewMesh {
  name: string;
  /** This mesh's own alpha byte, before the model's. */
  alphaMode?: number;
  positions: Float32Array;
  normals?: Float32Array | null;
  uvs?: Float32Array | null;
  indices: Uint32Array;
  /** Shows its texture as it is, without light. */
  unlit?: boolean;
  texture?: ViewTexture | null;
}

/** Frees a mesh's GPU resources, including a texture held aside while texturing is off. */
function disposeMesh(o: THREE.Object3D) {
  if (!(o instanceof THREE.Mesh)) return;
  o.geometry.dispose();
  const m = o.material as THREE.MeshStandardMaterial;
  const held = m.userData.map as THREE.Texture | null | undefined;
  held?.dispose();
  if (m.map && m.map !== held) m.map.dispose();
  m.dispose();
}

export interface ViewOptions {
  wireframe: boolean;
  grid: boolean;
  textured: boolean;
  /** Draw both faces (some effect meshes are single-sided cards). */
  doubleSided: boolean;
}

/** A side a stage's model is looked at from: `angle` is three quarters on. */
export type ViewSide = "front" | "side" | "back" | "top" | "angle";
const SIDES: Record<Exclude<ViewSide, "top">, number> = { front: 0, angle: Math.PI / 4, side: Math.PI / 2, back: Math.PI };

export interface ViewportHandle {
  fit: () => void;
  /** The model from one side, the camera where a fit puts it: turned by so much, or seen from above. A stage's model stops turning. */
  face: (to: ViewSide) => void;
  /** What is shown now as a WebP picture (a data URL) whose longer side is at most `size`, see-through around a stage's model and cut to it; null without one. */
  snapshot: (size: number) => string | null;
  /** What is shown now as a `side` x `side` picture of RGBA bytes for an icon: the model alone, cut out, see-through around it; null without one.
   *  With `"framed"` for the margin nothing is cut or moved: the view's middle square as the camera frames it. */
  picture: (side: number, margin?: number | "framed") => Uint8ClampedArray | null;
  /** The camera turned round the line it looks along by so much (radians), until told otherwise: the picture rolls. */
  setRoll: (radians: number) => void;
  /** The camera moved, on the line it looks along and across it, until what is drawn stands in the middle of the
   *  view's middle square with `margin` of that square's side clear around it. False: nothing is drawn. */
  fill: (margin: number) => boolean;
  /** The camera as near as `percent` says, on the line it looks along: 100 is where a fit puts it, 200 half as far. */
  zoomTo: (percent: number) => void;
  /** Where the camera stands now; null while nothing is drawn. */
  camera: () => CameraView | null;
  /** The camera put back where `camera` read it, for the model it was read of. A stage's model stops turning. */
  setCamera: (to: CameraView) => void;
  /** The view in terms of its own model, so that another stage with another model can be given the same one (two
   *  models compared with their cameras linked); null while nothing is drawn. */
  pose: () => StagePose | null;
  /** The view given as `pose` read it of this or another stage. A stage's model stops turning. */
  setPose: (to: Omit<StagePose, "reach">) => void;
  /** The model's own X, Y and Z as the camera sees them now: each `[right, up, towards the eye]`, of length one;
   *  null while nothing is drawn. */
  axes: () => [V3, V3, V3] | null;
  /** How far a stage's model is turned from where a fit puts it, in radians from -π to π; null while nothing is drawn. */
  turn: () => number | null;
  /** A stage's model turned so far from where a fit puts it; it stops turning by itself. */
  setTurn: (radians: number) => void;
  /** A stage's model turns by itself, or stands. */
  spin: (on: boolean) => void;
  /** The camera moved round what it looks at: `yaw` turns a stage's model (elsewhere the camera goes round), `pitch`
   *  lifts the camera (radians); with `pan`, the view is slid instead, by these parts of the camera's distance. */
  nudge: (yaw: number, pitch: number, pan?: boolean) => void;
  /** The model's surface under a point of the window (client pixels); null: nothing of the model there. */
  pick: (clientX: number, clientY: number) => StagePick | null;
  /** A point under the pointer where the model is not, on the sheet through what the camera looks at that faces
   *  the eye; in the model's own space. */
  free: (clientX: number, clientY: number) => V3 | null;
  /** Where a point of the model (its own space) is in the window, whether it is before the eye (behind it the
   *  place means nothing), and whether the picture shows it. */
  place: (at: V3) => { x: number; y: number; front: boolean; seen: boolean } | null;
  /** Where a place picked on the surface is now, and its triangle's corners: a motion moves them. Null: that part
   *  is not drawn. */
  spot: (spot: Spot) => { at: V3; corners: [V3, V3, V3] } | null;
  /** Of each part drawn, one place the picture shows now (for the parts' labels); a part behind the others has none. */
  seen: () => SeenPart[];
  /** The picture round a point of the model, `factor` times as large, drawn into `to` with every picture of the
   *  view from now on; with `spot`, round that place of the surface wherever a motion has it. Null: no longer;
   *  with `of`, only if the lens is still the one drawn into that canvas (the view has one lens, and whoever had it
   *  before must not end the next one's). */
  setLens: (lens: StageLens | null, of?: HTMLCanvasElement) => void;
  /** The camera brought to look at a point of the model, as near as `percent` of where a fit puts it; it glides
   *  there unless less motion is asked for. A stage's model stops turning. */
  aimAt: (at: V3, percent: number) => void;
}

type V3 = [number, number, number];

/** A view by its model's own measures: `turn`, how far a stage's model is turned from where a fit puts it (radians);
 *  `from`, where the camera stands from what it looks at (length one); `zoom`, how near, in percent of where a fit
 *  puts it; `slide`, what it looks at from what a fit looks at, in parts of the fit's distance; `reach`, that
 *  distance itself: the larger the model, the farther a fit stands. */
export interface StagePose { turn: number; from: V3; zoom: number; slide: V3; reach: number }

/** The camera's place, what it looks at, and how far a stage's model is turned (radians). */
export interface CameraView {
  at: V3;
  to: V3;
  turn: number;
}

/** The ground and the axes of one file's mesh: the grid lies under the mesh and the axes stand at the file's own
 *  origin, so a move or a turn typed beside the view can be measured against them. */
export interface ViewFloor {
  /** One square of the grid, and how many there are along a side. */
  cell: number;
  cells: number;
  /** The middle of the grid: under the mesh, at its lowest point. */
  at: V3;
  /** How long the axes are drawn. */
  axes: number;
}

/** A walk through the model in place of the orbit. Asked on every drawn frame where the eye is. */
export interface ViewWalk {
  tick: (seconds: number) => { from: V3; at: V3; body: { at: V3; yaw: number } | null };
  /** The pointer was dragged over the view by this many pixels. */
  turn: (dx: number, dy: number) => void;
  /** How tall the mark of the walker is drawn. */
  mark: number;
}

const NONE: ReadonlySet<number> = new Set();
/** The camera where its orbit has it, then turned round the line it looks along by the view's roll. The orbit sets
 *  the camera upright every time, so the roll is given again after each of its updates. */
function aimed(c: { controls: OrbitControls; camera: THREE.PerspectiveCamera; roll: number }) {
  c.controls.update();
  if (c.roll) (c.camera.rotateZ(c.roll), c.camera.updateMatrixWorld());
}
/** The colour of a part that is not the chosen one where the rest is dimmed (the design's `#556d87`,
 *  `viewport11.jsx:11`): laid over a part's own texture, and alone where it has none. */
const DIM = { textured: 0x556d87, plain: 0x556d87 };
const AXES: V3[] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
/** The field of view of one file's mesh, in degrees: its looks along the axes are measured for it. */
const FILE_FOV = 50;
/** The mark of a walker: how wide its cone is for its height. */
const MARK_WIDE = 0.375;

const BACKDROP = {
  dark: { clear: 0x0c0c0f, grid: 0x3a3a42, gridFine: 0x24242a, gold: 0xe2bf76 },
  light: { clear: 0xdfe6e5, grid: 0x8a9694, gridFine: 0xc3cccc, gold: 0x8f5d00 },
};
const currentLook = (): keyof typeof BACKDROP => (document.documentElement.classList.contains("light") ? "light" : "dark");
/** A full turn in 40 seconds. */
const TURN = (Math.PI * 2) / 40;
/** How far, in pixels, a press may slip and still be a press on the picture; how long the camera glides to a point. */
const PRESS_SLACK = 4;
const GLIDE_MS = 235;
const UP = new THREE.Vector3(0, 1, 0);
const mayTurn = () => !lessMotion();
const makeGrid = (look: (typeof BACKDROP)["dark"], floor?: ViewFloor) => {
  if (!floor) return new THREE.GridHelper(10, 20, look.grid, look.gridFine);
  const grid = new THREE.GridHelper(floor.cell * floor.cells, floor.cells, look.grid, look.gridFine);
  grid.position.set(...floor.at); // under the mesh, at its lowest point
  return grid;
};

/** The turn lock: the camera keeps the bearing it has now, or is free again. */
function holdTurn(orbit: OrbitControls, on: boolean) {
  const now = orbit.getAzimuthalAngle();
  orbit.minAzimuthAngle = on ? now : -Infinity;
  orbit.maxAzimuthAngle = on ? now : Infinity;
}

export function ModelViewport({
  meshes,
  options,
  handle,
  selected,
  hidden = NONE,
  apart = null,
  afloat = false,
  still = false,
  dimRest = false,
  overlay = null,
  fitKey,
  alphaMode,
  stage = false,
  turned = 0,
  held = false,
  zoom = true,
  floor,
  aim,
  turnLock = false,
  walk = null,
  studio,
  onZoom,
  onDraw,
  onTurning,
  onPress,
}: {
  meshes: ViewMesh[];
  options: ViewOptions;
  handle?: React.RefObject<ViewportHandle | null>;
  /** Index of a highlighted mesh, or null. */
  selected?: number | null;
  /** Indices of meshes hidden from the parts list (kept apart from the geometry, so hiding one rebuilds nothing). */
  hidden?: ReadonlySet<number>;
  /** How far each mesh is drawn from its own place: x, y and z for each, in the meshes' order (the exploded view).
   *  Left out or null: every mesh at its own place. */
  apart?: ArrayLike<number> | null;
  /** A stage whose model stands in the air (read once): no floor under it takes its shadow. */
  afloat?: boolean;
  /** A stage that is a picture of the model, not a place to work at (read once): the model does not turn by itself
   *  and no button offers it, since nothing there can be pressed to stop it. */
  still?: boolean;
  /** With a mesh selected, every other mesh is drawn dim, and the selected one as it is (without the tint a
   *  selected mesh has elsewhere). */
  dimRest?: boolean;
  /** Line segments drawn over the model (pairs of xyz points), e.g. a skeleton. */
  overlay?: Float32Array | null;
  /** The camera is fitted when this changes (not on every animation frame); without it, whenever geometry is rebuilt. */
  fitKey?: string;
  /** The item record's alpha byte, when a record opened the model: the client's alpha rule, [`alphaCut`]. */
  alphaMode?: number;
  /** The record editor's stage (read once): lit like a studio (stage.ts), what is behind the canvas shows through, and the model turns
   *  slowly. A press on it stops that; the button starts it again, and so does a double click unless Windows asks for less motion. */
  stage?: boolean;
  /** How far a stage's model is turned when the camera is fitted, in radians. */
  turned?: number;
  /** A stage's model is a weapon or a shield, not a body. */
  held?: boolean;
  /** Off (read once): the wheel scrolls the page. */
  zoom?: boolean;
  /** One file's mesh (read once): its ground and its own axes, which a fit of the camera leaves where they are. */
  floor?: ViewFloor;
  /** The camera is put at the middle of what is shown plus `from`, whenever this changes. The turn lock is lifted
   *  for the move and then holds the new bearing. */
  aim?: { from: V3; n: number };
  /** The view does not turn round: the orbit keeps its bearing. */
  turnLock?: boolean;
  /** Walking in place of the orbit; null: the orbit. */
  walk?: ViewWalk | null;
  /** A stage's lamps arranged another way, or its picture brighter or darker (stageStudio.ts); left out, the stage's own light. */
  studio?: Studio;
  /** Told how near the camera is whenever that changes, in whole percent of where a fit puts it. */
  onZoom?: (percent: number) => void;
  /** Called after every picture drawn: what follows the camera (the axes beside the stage) reads the handle then. */
  onDraw?: () => void;
  /** A stage whose caller has its own button for the turning: told whether the model turns, and the stage draws no
   *  button of its own (the handle's `spin` is the caller's). */
  onTurning?: (on: boolean) => void;
  /** The picture was pressed with the main button and let go where it was pressed (no drag): where, in client
   *  pixels, and with which keys held. */
  onPress?: (at: PressAt) => boolean | void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const ctx = useRef<{
    renderer: THREE.WebGLRenderer;
    scene: THREE.Scene;
    camera: THREE.PerspectiveCamera;
    controls: OrbitControls;
    root: THREE.Group;
    /** The stage's light; its model turns by `angle` round the upright line through `middle`. */
    light: StageLight | null;
    middle: THREE.Vector3;
    /** What a fit looks at: the middle of what it framed. */
    home: THREE.Vector3;
    angle: number;
    /** The camera turned round the line it looks along (the icon capture's roll), in radians; 0 everywhere else. */
    roll: number;
    turning: boolean;
    /** How far a fit put the camera, and the zoom last told to `onZoom`; 0: not yet. */
    fitted: number;
    zoomSaid: number;
    grid: THREE.GridHelper;
    axes: THREE.AxesHelper;
    lines: THREE.LineSegments;
    marker: THREE.Mesh | null;
    frame: number;
    dirty: boolean;
    /** The picture round a point of the model, drawn magnified into a canvas of the caller's with every picture. */
    lens: StageLens | null;
    /** The camera on its way to where `aimAt` sent it: where it and what it looks at were and will be, since when. */
    glide: { from: [THREE.Vector3, THREE.Vector3]; to: [THREE.Vector3, THREE.Vector3]; start: number } | null;
  } | null>(null);
  const [turning, setTurning] = useState(() => stage && !still && mayTurn());
  // Less motion chosen in Settings while a model turns: it stops, and turns again only when asked to.
  const [motion] = useMotion();
  useEffect(() => {
    if (motion === "less") setTurning(false);
  }, [motion]);
  // The graphics card can take the drawing away (a driver restart, too many views at once). The renderer is then
  // made anew: `era` counts them, and everything drawn is put into the new one where the camera looked.
  const [era, setEra] = useState(0);
  const [lost, setLost] = useState(false);
  const remakes = useRef(NO_REMAKES);
  const looked = useRef<{ position: THREE.Vector3; target: THREE.Vector3 } | null>(null);
  const walking = useRef(walk);
  walking.current = walk;
  const locked = useRef(turnLock);
  locked.current = turnLock;

  // One renderer per viewport, and a new one after the drawing was lost.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: stage });
    let closing = false;
    const onLost = (e: Event) => {
      e.preventDefault();
      if (closing) return; // this view's own end
      // Made anew at once; a view that keeps losing its drawing says so and waits to be asked.
      const { next, anew } = afterLoss(remakes.current, performance.now());
      remakes.current = next;
      if (anew) setEra((n) => n + 1);
      else setLost(true);
    };
    const onRestored = () => (setLost(false), setEra((n) => n + 1));
    renderer.domElement.addEventListener("webglcontextlost", onLost);
    renderer.domElement.addEventListener("webglcontextrestored", onRestored);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, stage ? 2 : Infinity));
    renderer.setClearColor(BACKDROP[currentLook()].clear, stage ? 0 : 1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    el.appendChild(renderer.domElement);
    renderer.domElement.style.display = "block";
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(stage ? FOV : floor ? FILE_FOV : 45, 1, 0.01, 10000);
    camera.position.set(3, 2, 3);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.12;
    controls.enableZoom = zoom;
    renderer.domElement.addEventListener("pointerdown", () => setTurning(false)); // not the wheel
    const light = stage ? stageLight(renderer, scene, afloat) : null;
    if (!light) {
      scene.add(new THREE.HemisphereLight(0xf2efe8, 0x2a2a30, 1.6));
      const sun = new THREE.DirectionalLight(0xffffff, 1.4);
      sun.position.set(3, 6, 4);
      scene.add(sun);
    }
    const root = new THREE.Group();
    scene.add(root);
    const grid = makeGrid(BACKDROP[currentLook()], floor);
    scene.add(grid);
    // A file's axes stand at its own origin (X red, Y green, Z blue); otherwise they are put at the model's corner.
    const axes = new THREE.AxesHelper(floor ? floor.axes : 1);
    scene.add(axes);
    const lines = new THREE.LineSegments(
      new THREE.BufferGeometry(),
      new THREE.LineBasicMaterial({ color: BACKDROP[currentLook()].gold, depthTest: false, transparent: true, opacity: 0.95 }),
    );
    lines.renderOrder = 10;
    lines.visible = false;
    scene.add(lines);
    const state: NonNullable<typeof ctx.current> = { renderer, scene, camera, controls, root, light, middle: new THREE.Vector3(), home: new THREE.Vector3(),angle: 0, roll: 0, turning: false, fitted: 0, zoomSaid: 0, grid, axes, lines, marker: null, frame: 0, dirty: true, lens: lensAsked.current, glide: null };
    ctx.current = state;
    // A walk: a drag over the view turns the walker's head.
    let dragged: { x: number; y: number } | null = null;
    // A press that is let go where it began is a press on the picture, not a drag of the camera.
    let pressed: { id: number; x: number; y: number } | null = null;
    const down = (e: PointerEvent) => {
      el.focus({ preventScroll: true }); // keys go to the view the user pointed at, not to what was focused before
      state.glide = null; // the hand has the camera
      pressed = e.button === 0 && e.isPrimary ? { id: e.pointerId, x: e.clientX, y: e.clientY } : null;
      if (walking.current) dragged = { x: e.clientX, y: e.clientY };
    };
    const move = (e: PointerEvent) => {
      if (!dragged || !walking.current) return;
      walking.current.turn(e.clientX - dragged.x, e.clientY - dragged.y);
      dragged = { x: e.clientX, y: e.clientY };
    };
    const up = (e: PointerEvent) => {
      dragged = null;
      const was = pressed;
      pressed = null;
      if (was && was.id === e.pointerId && Math.hypot(e.clientX - was.x, e.clientY - was.y) < PRESS_SLACK)
        pressTaken.current = [pressTaken.current[1], pressTold.current?.({ x: e.clientX, y: e.clientY, shift: e.shiftKey, alt: e.altKey }) === true];
    };
    // The wheel has the camera as the hand has: a glide under way ends where it is.
    const wheeled = () => void (state.glide = null);
    renderer.domElement.addEventListener("wheel", wheeled, { passive: true });
    renderer.domElement.addEventListener("pointerdown", down);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    controls.addEventListener("change", () => {
      state.dirty = true;
      tellZoom();
    });
    const resize = () => {
      const w = el.clientWidth;
      const h = el.clientHeight;
      if (w === 0 || h === 0) return;
      // The screen's scale is read again: a window moved to a screen of another scale was drawn blurred until reopened.
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, stage ? 2 : Infinity));
      renderer.setSize(w, h);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      state.dirty = true;
    };
    const ro = new ResizeObserver(resize);
    ro.observe(el);
    resize();
    let last = performance.now();
    const loop = () => {
      state.frame = requestAnimationFrame(loop);
      const now = performance.now();
      const walker = walking.current;
      let body = false;
      if (walker) {
        const seen = walker.tick(Math.min((now - last) / 1000, 0.1));
        camera.position.set(...seen.from);
        camera.lookAt(...seen.at);
        if (seen.body) {
          // The cone's tip looks down -z, where a walker with yaw 0 looks.
          if (!state.marker) {
            state.marker = new THREE.Mesh(new THREE.ConeGeometry(walker.mark * MARK_WIDE, walker.mark, 12).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: BACKDROP[currentLook()].gold }));
            scene.add(state.marker);
          }
          state.marker.position.set(...seen.body.at);
          state.marker.rotation.set(0, seen.body.yaw, 0);
          body = true;
        }
        state.dirty = true;
      } else {
        aimed(state);
      }
      if (state.marker && state.marker.visible !== body) {
        state.marker.visible = body;
        state.dirty = true;
      }
      if (state.turning && root.children.length > 0) turnTo(state.angle + (Math.min(now - last, 100) / 1000) * TURN); // no jump after a pause
      last = now;
      const glide = state.glide;
      if (glide) {
        // Eased in and out, to where it was sent; then the camera is the orbit's again.
        const t = Math.min((now - glide.start) / GLIDE_MS, 1);
        const k = t * t * (3 - 2 * t);
        camera.position.lerpVectors(glide.from[0], glide.to[0], k);
        controls.target.lerpVectors(glide.from[1], glide.to[1], k);
        aimed(state);
        if (t >= 1) state.glide = null;
        state.dirty = true;
        tellZoom();
      }
      if (state.dirty) {
        state.dirty = false;
        // The lens first: its picture is taken off the view's own canvas, which is then drawn as it is shown.
        if (state.lens) drawLens(state, state.lens.to, (state.lens.spot && spotAt(state, state.lens.spot)?.at) || state.lens.at, state.lens.factor);
        renderer.render(scene, camera);
        drawTold.current?.();
      }
    };
    loop();
    return () => {
      closing = true;
      looked.current = { position: camera.position.clone(), target: controls.target.clone() };
      cancelAnimationFrame(state.frame);
      ro.disconnect();
      renderer.domElement.removeEventListener("webglcontextlost", onLost);
      renderer.domElement.removeEventListener("webglcontextrestored", onRestored);
      renderer.domElement.removeEventListener("pointerdown", down);
      renderer.domElement.removeEventListener("wheel", wheeled);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (state.marker) {
        state.marker.geometry.dispose();
        (state.marker.material as THREE.Material).dispose();
      }
      controls.dispose();
      root.traverse(disposeMesh);
      light?.dispose();
      state.grid.geometry.dispose();
      (state.grid.material as THREE.Material).dispose();
      axes.dispose();
      lines.geometry.dispose();
      (lines.material as THREE.Material).dispose();
      renderer.dispose();
      // Release the WebGL context now: each tab switch mounts a new viewport, and browsers cap live contexts.
      renderer.forceContextLoss();
      renderer.domElement.remove();
      ctx.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [era]);

  useEffect(() => {
    if (ctx.current) ctx.current.turning = turning;
  }, [turning, era]);
  const drawTold = useRef(onDraw);
  drawTold.current = onDraw;
  const turningTold = useRef(onTurning);
  turningTold.current = onTurning;
  const pressTold = useRef(onPress);
  pressTold.current = onPress;
  /** Whether each of the last two presses on the picture was taken by a tool: a double click made of such a press
   *  is the tool's, and frames nothing (however slow the system's double click is set). */
  const pressTaken = useRef<[boolean, boolean]>([false, false]);
  /** The lens asked for: a view made anew (the graphics card took the old one) draws it again. */
  const lensAsked = useRef<StageLens | null>(null);
  useEffect(() => turningTold.current?.(turning), [turning]);

  // A theme change repaints the live scene: no rebuild, no new camera.
  const [theme] = useTheme();
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    const look = BACKDROP[theme];
    c.light?.setLook(theme);
    c.renderer.setClearColor(look.clear, stage ? 0 : 1);
    const next = makeGrid(look, floor);
    next.scale.copy(c.grid.scale);
    next.position.copy(c.grid.position);
    next.visible = c.grid.visible;
    c.scene.remove(c.grid);
    c.grid.geometry.dispose();
    (c.grid.material as THREE.Material).dispose();
    c.scene.add(next);
    c.grid = next;
    (c.lines.material as THREE.LineBasicMaterial).color.set(look.gold);
    c.root.children.forEach(applyMaterial); // the selected part's tint
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [theme]);
  // A stage lit another way: the same lamps set anew, nothing rebuilt. Without the choice nothing is set here.
  useEffect(() => {
    const c = ctx.current;
    if (!c?.light || !studio) return;
    c.light.setLook(theme, studio);
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [theme, era, studio?.light, studio?.gain, studio?.turn]);

  function turnTo(angle: number) {
    const c = ctx.current;
    if (!c) return;
    c.angle = angle;
    c.root.rotation.y = angle;
    c.root.position.copy(c.middle).negate().applyAxisAngle(UP, angle).add(c.middle);
    c.dirty = true;
  }

  const zoomTold = useRef(onZoom);
  zoomTold.current = onZoom;
  /** Reads refs only: the orbit's listener may keep the first one made. */
  function tellZoom() {
    const c = ctx.current;
    if (!c || !zoomTold.current || !(c.fitted > 0)) return;
    const percent = Math.round((c.fitted / Math.max(c.camera.position.distanceTo(c.controls.target), 1e-9)) * 100);
    if (percent === c.zoomSaid) return;
    c.zoomSaid = percent;
    zoomTold.current(percent);
  }
  const zoomTo = (percent: number) => {
    const c = ctx.current;
    if (!c || !(c.fitted > 0) || !(percent > 0) || !Number.isFinite(percent)) return;
    c.glide = null; // sent elsewhere: a glide under way ends here
    const way = c.camera.position.clone().sub(c.controls.target);
    const far = way.length();
    if (!(far > 0)) return;
    c.camera.position.copy(c.controls.target).add(way.multiplyScalar((c.fitted * 100) / percent / far));
    c.controls.update();
    c.dirty = true;
    tellZoom();
  };

  const fit = () => {
    const c = ctx.current;
    if (!c) return;
    c.glide = null;
    turnTo(0); // measured as it is stored
    c.root.updateMatrixWorld();
    // Frame the visible parts only.
    const box = new THREE.Box3();
    for (const o of c.root.children) if (o.visible) box.expandByObject(o);
    if (box.isEmpty() && c.lines.visible) box.expandByObject(c.lines);
    if (box.isEmpty()) return;
    if (stage) box.min.y = groundOf(box.min.y, box.max.y);
    const size = box.getSize(new THREE.Vector3());
    const center = box.getCenter(new THREE.Vector3());
    const radius = Math.max(size.length() / 2, 1e-3);
    const dist = stage ? distanceOf(size, c.camera.aspect, held) : radius / Math.sin((c.camera.fov * Math.PI) / 360);
    c.fitted = dist;
    c.camera.near = dist / 1000;
    c.camera.far = dist * 100;
    c.camera.position.copy(center).add((stage ? new THREE.Vector3(0, riseOf(size, held), 1) : new THREE.Vector3(0.6, 0.45, 0.9)).normalize().multiplyScalar(dist));
    c.camera.updateProjectionMatrix();
    c.controls.target.copy(center);
    c.home.copy(center);
    c.controls.update();
    if (!floor) {
      // Grid at the model's feet, scaled to it.
      const step = Math.pow(10, Math.floor(Math.log10(radius)));
      c.grid.scale.setScalar(Math.max(radius * 0.4, step * 0.1));
      c.grid.position.set(center.x, box.min.y, center.z);
      c.axes.scale.setScalar(radius * 0.5);
      c.axes.position.set(box.min.x, box.min.y, box.min.z);
    }
    if (c.light) {
      c.middle.set(center.x, 0, center.z);
      c.light.place(c.grid.position, size);
      turnTo(turned);
    }
    c.dirty = true;
    tellZoom();
  };
  const snapshot = (size: number) => {
    const c = ctx.current;
    const from = c?.renderer.domElement;
    const picture = document.createElement("canvas");
    const paint = picture.getContext("2d", { willReadFrequently: true });
    if (!c || !from || !paint || c.root.children.length === 0 || c.renderer.getContext().isContextLost()) return null;
    const draw = (x: number, y: number, w: number, h: number, most: number) => {
      const by = Math.min(1, most / Math.max(w, h));
      picture.width = Math.max(1, Math.round(w * by));
      picture.height = Math.max(1, Math.round(h * by));
      paint.imageSmoothingQuality = "high";
      paint.drawImage(from, x, y, w, h, 0, 0, picture.width, picture.height);
    };
    c.renderer.render(c.scene, c.camera); // the canvas can only be read in the tick that drew it
    draw(0, 0, from.width, from.height, 300); // what is drawn is looked for on a small copy
    const box = drawnBox(paint.getImageData(0, 0, picture.width, picture.height).data, picture.width);
    if (!box) return null;
    const across = from.width / picture.width, down = from.height / picture.height;
    draw(box.x * across, box.y * down, box.w * across, box.h * down, size);
    return picture.toDataURL("image/webp");
  };
  const picture = (side: number, margin?: number | "framed") => {
    const c = ctx.current;
    if (!c || c.root.children.length === 0) return null;
    if (c.roll) aimed(c); // asked in the tick that moved the camera, the roll is not on it yet
    const taken = viewPicture(c.renderer, c.scene, c.camera, [c.grid, c.axes, c.lines, ...(c.marker ? [c.marker] : [])], side, margin);
    c.dirty = true;
    return taken;
  };
  const setRoll = (radians: number) => {
    const c = ctx.current;
    if (!c || !Number.isFinite(radians) || c.roll === radians) return; // asked again with the same roll: no drawing
    c.roll = radians;
    c.dirty = true;
  };
  /** Measured on the picture itself, a few times over: the nearer the camera, the more a part near the eye gains. */
  const fill = (margin: number) => {
    const c = ctx.current;
    if (!c || c.root.children.length === 0 || !(c.fitted > 0) || !(margin >= 0 && margin < 0.5)) return false;
    c.glide = null;
    const side = 192, half = Math.tan((c.camera.fov * Math.PI) / 360) * Math.min(1, c.camera.aspect);
    let found = false;
    // Until it stands still: a model cut by the picture's edge is first stepped back from, since its box says
    // too little there; nine passes at most.
    for (let i = 0; i < 9; i++) {
      aimed(c);
      const seen = viewPicture(c.renderer, c.scene, c.camera, [c.grid, c.axes, c.lines, ...(c.marker ? [c.marker] : [])], side, "framed");
      const box = seen && pictureBox(seen, side, 255);
      if (!box) break;
      found = true;
      const way = c.camera.position.clone().sub(c.controls.target), far = way.length();
      // The middle of what is drawn, from the picture's middle: right and up, in parts of half the picture.
      const right = ((box.x + box.width / 2) / side) * 2 - 1, up = 1 - ((box.y + box.height / 2) / side) * 2;
      const cut = box.x <= 0 || box.y <= 0 || box.x + box.width >= side || box.y + box.height >= side;
      const by = new THREE.Vector3(right * half, up * half, 0).applyQuaternion(c.camera.quaternion).multiplyScalar(far);
      const k = Math.max(cut ? 1.6 : 0, Math.max(box.width, box.height) / side / (1 - 2 * margin));
      if (!Number.isFinite(k) || k <= 0) break;
      c.controls.target.add(by);
      c.camera.position.copy(c.controls.target).add(way.multiplyScalar(k));
      if (!cut && Math.abs(k - 1) < 0.012 && Math.abs(right) < 0.012 && Math.abs(up) < 0.012) break;
    }
    aimed(c);
    c.dirty = true;
    tellZoom();
    return found;
  };
  const face = (to: ViewSide) => {
    const c = ctx.current;
    if (!c) return;
    fit();
    c.turning = false;
    setTurning(false);
    if (to === "top") {
      const far = c.camera.position.distanceTo(c.controls.target);
      c.camera.position.copy(c.controls.target).add(new THREE.Vector3(0, far, far * 0.002)); // straight down has no up to hold
      c.controls.update();
    } else turnTo(turned + SIDES[to]);
    c.dirty = true;
  };
  const camera = (): CameraView | null => {
    const c = ctx.current;
    if (!c || c.root.children.length === 0 || !(c.fitted > 0)) return null;
    return { at: c.camera.position.toArray() as V3, to: c.controls.target.toArray() as V3, turn: c.angle };
  };
  const setCamera = (to: CameraView) => {
    const c = ctx.current;
    if (!c || !(c.fitted > 0) || ![...to.at, ...to.to, to.turn].every(Number.isFinite)) return;
    c.glide = null;
    c.turning = false;
    setTurning(false);
    turnTo(to.turn);
    c.camera.position.fromArray(to.at);
    c.controls.target.fromArray(to.to);
    c.controls.update();
    c.dirty = true;
    tellZoom();
  };
  const drawnNow = () => {
    const c = ctx.current;
    return c && c.root.children.length > 0 && c.fitted > 0 ? c : null;
  };
  const pose = (): StagePose | null => {
    const c = drawnNow();
    if (!c) return null;
    const way = c.camera.position.clone().sub(c.controls.target), far = way.length();
    if (!(far > 0)) return null;
    return { turn: halfTurns(c.angle - turned), from: way.divideScalar(far).toArray() as V3, zoom: (c.fitted / far) * 100, slide: c.controls.target.clone().sub(c.home).divideScalar(c.fitted).toArray() as V3, reach: c.fitted };
  };
  const setPose = (to: Omit<StagePose, "reach">) => {
    const c = drawnNow();
    const from = new THREE.Vector3(...to.from);
    if (!c || ![to.turn, to.zoom, ...to.from, ...to.slide].every(Number.isFinite) || !(to.zoom > 0) || !(from.length() > 0)) return;
    c.glide = null;
    c.turning = false;
    setTurning(false);
    turnTo(turned + to.turn);
    c.controls.target.copy(c.home).add(new THREE.Vector3(...to.slide).multiplyScalar(c.fitted));
    c.camera.position.copy(c.controls.target).add(from.normalize().multiplyScalar((c.fitted * 100) / to.zoom));
    c.controls.update();
    c.dirty = true;
    tellZoom();
  };
  const axes = (): [V3, V3, V3] | null => {
    const c = drawnNow();
    if (!c) return null;
    const eye = c.camera.quaternion.clone().invert();
    return AXES.map((axis) => new THREE.Vector3(...axis).applyQuaternion(c.root.quaternion).applyQuaternion(eye).toArray() as V3) as [V3, V3, V3];
  };
  const turn = () => {
    const c = drawnNow();
    return c ? halfTurns(c.angle - turned) : null;
  };
  const setTurn = (radians: number) => {
    const c = drawnNow();
    if (!c || !Number.isFinite(radians)) return;
    c.turning = false;
    setTurning(false);
    turnTo(turned + radians);
  };
  const nudge = (yaw: number, pitch: number, pan = false) => {
    const c = drawnNow();
    if (!c || !Number.isFinite(yaw) || !Number.isFinite(pitch)) return;
    c.glide = null;
    const from = c.camera.position.clone().sub(c.controls.target);
    if (pan) {
      // Slid along the picture's own right and up, by parts of how far the camera stands.
      const by = new THREE.Vector3(-yaw, pitch, 0).applyQuaternion(c.camera.quaternion).multiplyScalar(from.length());
      c.camera.position.add(by);
      c.controls.target.add(by);
    } else {
      if (stage) (c.turning = false, setTurning(false), turnTo(c.angle + yaw));
      const round = new THREE.Spherical().setFromVector3(from);
      if (!stage) round.theta -= yaw;
      round.phi = Math.min(Math.PI - 0.02, Math.max(0.02, round.phi - pitch)); // never over the top: there is no up there
      c.camera.position.copy(c.controls.target).add(new THREE.Vector3().setFromSpherical(round));
    }
    c.controls.update();
    c.dirty = true;
  };
  const setLens = (lens: StageLens | null, of?: HTMLCanvasElement) => {
    if (lens === null && of && lensAsked.current?.to !== of) return; // another has the lens by now: it is not this one's to end
    lensAsked.current = lens;
    const c = ctx.current;
    if (!c) return;
    c.lens = lens;
    c.dirty = true;
  };
  const aimAt = (at: V3, percent: number) => {
    const c = drawnNow();
    if (!c || !at.every(Number.isFinite) || !(percent > 0) || !Number.isFinite(percent)) return;
    c.turning = false;
    setTurning(false);
    c.root.updateMatrixWorld(true);
    const target = c.root.localToWorld(new THREE.Vector3(...at));
    const way = c.camera.position.clone().sub(c.controls.target);
    if (!(way.length() > 0)) return;
    const eye = target.clone().add(way.setLength((c.fitted * 100) / percent));
    if (lessMotion()) {
      c.glide = null;
      c.camera.position.copy(eye);
      c.controls.target.copy(target);
      c.controls.update();
      tellZoom();
    } else c.glide = { from: [c.camera.position.clone(), c.controls.target.clone()], to: [eye, target], start: performance.now() };
    c.dirty = true;
  };
  if (handle)
    handle.current = {
      fit, face, snapshot, picture, zoomTo, camera, setCamera, axes, turn, setTurn, spin: setTurning, nudge, setLens, aimAt,
      setRoll, fill, pose, setPose,
      pick: (x, y) => (drawnNow() ? pickAt(drawnNow()!, x, y) : null),
      free: (x, y) => (drawnNow() ? freeAt(drawnNow()!, x, y, drawnNow()!.controls.target) : null),
      place: (at) => (drawnNow() ? placeOf(drawnNow()!, at) : null),
      spot: (spot) => (drawnNow() ? spotAt(drawnNow()!, spot) : null),
      seen: () => (drawnNow() ? seenParts(drawnNow()!) : []),
    };

  const look = useRef({ options, selected, alphaMode, dimRest });
  look.current = { options, selected, alphaMode, dimRest };
  function applyMaterial(o: THREE.Object3D, i: number) {
    if (!(o instanceof THREE.Mesh)) return;
    const { options: opt, selected: sel, alphaMode: mode, dimRest: dim } = look.current;
    const mat = o.material as THREE.MeshStandardMaterial | THREE.MeshBasicMaterial;
    const map = mat.userData.map as THREE.DataTexture | null;
    mat.map = opt.textured ? map : null;
    mat.color.set(opt.textured && map ? 0xffffff : 0xd8d2c4);
    // The exploded view: with a part chosen, every other part is drawn dim and blue-grey under its own texture.
    if (dim && sel != null && sel !== i) mat.color.set(opt.textured && map ? DIM.textured : DIM.plain);
    mat.alphaTest = opt.textured && map ? alphaCut((mat.userData.alphaMode as number | undefined) ?? mode, mat.userData.alpha === true) : 0;
    mat.wireframe = opt.wireframe;
    mat.side = opt.doubleSided ? THREE.DoubleSide : THREE.FrontSide;
    // Where the rest is dimmed, the chosen part is the one drawn as it is: it needs no tint of its own.
    if (mat instanceof THREE.MeshStandardMaterial) mat.emissive.set(sel === i && !dim ? 0x3a2c10 : 0x000000);
    else if (sel === i && !dim) mat.color.set(BACKDROP[currentLook()].gold); // no light to add: tinted instead
    mat.needsUpdate = true;
  }

  // Geometry: rebuilt when the meshes change, or updated in place when only vertex data changed (animation frames:
  // same meshes, same textures, same buffer sizes), so playback re-uploads no textures.
  const shown = useRef<{ meshes: ViewMesh[]; era: number } | null>(null);
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    // A renderer made anew holds nothing of what the one before it drew.
    const prev = shown.current?.era === era ? shown.current.meshes : null;
    shown.current = { meshes, era };
    const sameShape =
      prev !== null &&
      prev !== meshes &&
      prev.length === meshes.length &&
      c.root.children.length === meshes.length &&
      meshes.every((m, i) => prev[i]!.texture === m.texture && prev[i]!.positions.length === m.positions.length);
    if (sameShape) {
      c.root.children.forEach((o, i) => {
        if (!(o instanceof THREE.Mesh)) return;
        const m = meshes[i]!;
        const g = o.geometry as THREE.BufferGeometry;
        put(g, "position", m.positions, 3);
        if (m.normals && m.normals.length === m.positions.length) put(g, "normal", m.normals, 3);
        else g.computeVertexNormals();
        if (m.uvs && m.uvs.length / 2 === m.positions.length / 3) put(g, "uv", m.uvs, 2);
        put(g, "index", m.indices, 1);
        g.computeBoundingBox();
        g.computeBoundingSphere();
      });
      c.dirty = true;
      return;
    }
    for (const child of [...c.root.children]) {
      c.root.remove(child);
      disposeMesh(child);
    }
    const maps = new Map<ViewTexture, THREE.DataTexture>(); // one picture on several meshes is one on the graphics card
    meshes.forEach((m, i) => {
      const g = new THREE.BufferGeometry();
      put(g, "position", m.positions, 3);
      if (m.normals && m.normals.length === m.positions.length) put(g, "normal", m.normals, 3);
      if (m.uvs && m.uvs.length / 2 === m.positions.length / 3) put(g, "uv", m.uvs, 2);
      put(g, "index", m.indices, 1);
      if (!g.getAttribute("normal")) g.computeVertexNormals();
      g.computeBoundingSphere();
      let map = (m.texture && maps.get(m.texture)) ?? null;
      if (m.texture && !map) {
        // Row 0 of the texture is sampled at v = 0, which is the client's (Direct3D) convention: no flip.
        map = new THREE.DataTexture(m.texture.rgba, m.texture.width, m.texture.height, THREE.RGBAFormat);
        map.colorSpace = THREE.SRGBColorSpace;
        map.wrapS = THREE.RepeatWrapping;
        map.wrapT = THREE.RepeatWrapping;
        map.magFilter = THREE.LinearFilter;
        map.minFilter = THREE.LinearMipmapLinearFilter;
        map.generateMipmaps = true;
        map.needsUpdate = true;
        maps.set(m.texture, map);
      }
      const mat = m.unlit ? new THREE.MeshBasicMaterial({ toneMapped: false }) : new THREE.MeshStandardMaterial({ color: 0xd8d2c4, roughness: 0.85, metalness: 0.0 });
      mat.userData.map = map;
      mat.userData.alpha = m.texture?.alpha ?? false;
      mat.userData.alphaMode = m.alphaMode;
      const mesh = new THREE.Mesh(g, mat);
      mesh.name = m.name;
      mesh.userData.index = i;
      mesh.visible = !hidden.has(i);
      mesh.castShadow = mesh.receiveShadow = stage;
      applyMaterial(mesh, i);
      c.root.add(mesh);
    });
    if (fitKey === undefined) fit();
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [meshes, era]);

  // Overlay lines.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    if (overlay && overlay.length >= 6) {
      put(c.lines.geometry, "position", overlay, 3);
      c.lines.geometry.computeBoundingBox();
      c.lines.geometry.computeBoundingSphere();
      c.lines.visible = true;
    } else {
      c.lines.visible = false;
    }
    c.dirty = true;
  }, [overlay, era]);

  // Parts drawn away from their own places (the exploded view): three numbers a part, which rebuild nothing. It
  // follows the geometry above, whose rebuilding makes the parts anew at their own places, and comes before the
  // fit below, which frames the parts where they are drawn.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    c.root.children.forEach((o, i) => o.position.set(apart?.[i * 3] ?? 0, apart?.[i * 3 + 1] ?? 0, apart?.[i * 3 + 2] ?? 0));
    c.dirty = true;
  }, [apart, meshes, era]);

  // Fit when the fit key changes (after the geometry and overlay above are in place).
  useEffect(() => {
    if (fitKey !== undefined) fit();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitKey]);

  // A look asked for: from the middle of what is shown, whatever the turn lock holds.
  useEffect(() => {
    const c = ctx.current;
    if (!c || !aim || walk) return;
    c.root.updateMatrixWorld();
    const box = new THREE.Box3();
    for (const o of c.root.children) if (o.visible) box.expandByObject(o);
    const centre = box.isEmpty() ? new THREE.Vector3() : box.getCenter(new THREE.Vector3());
    const far = Math.hypot(...aim.from);
    c.controls.minAzimuthAngle = -Infinity;
    c.controls.maxAzimuthAngle = Infinity;
    c.camera.near = far / 1000;
    c.camera.far = far * 100;
    c.camera.updateProjectionMatrix();
    c.controls.target.copy(centre);
    c.camera.position.copy(centre).add(new THREE.Vector3(...aim.from));
    c.controls.update();
    holdTurn(c.controls, locked.current);
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [aim, !walk, fitKey]);
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    holdTurn(c.controls, turnLock);
    c.controls.enabled = !walk;
  }, [turnLock, !walk, era]);

  // After the drawing was lost and made anew: the camera looks from where it did.
  useEffect(() => {
    const c = ctx.current;
    const was = looked.current;
    if (!c || !was || era === 0) return;
    fit();
    c.controls.target.copy(was.target);
    c.camera.position.copy(was.position);
    c.controls.update();
    holdTurn(c.controls, locked.current);
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [era]);

  // Display options and selection: material state only, applied to every mesh (and to new meshes as they are built).
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    c.root.children.forEach((o, i) => applyMaterial(o, i));
    c.grid.visible = options.grid;
    c.axes.visible = options.grid;
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [options, selected, alphaMode, dimRest, era]);

  // Visibility from the parts list.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    c.root.children.forEach((o, i) => {
      o.visible = !hidden.has(i);
    });
    c.dirty = true;
  }, [hidden, era]);

  /** Said in place of a drawing that the graphics card keeps taking away. */
  const again = lost && (
    <div role="alert" className="studio-hud absolute inset-x-4 top-4 z-10 flex items-center gap-3 rounded-sm px-3 py-2 text-xs text-text-1">
      <span className="min-w-0 flex-1">The graphics card took this view's drawing away more than once. Nothing of the model was changed.</span>
      <button type="button" className="h-7 shrink-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-text-0 hover:border-gold" onClick={() => ((remakes.current = NO_REMAKES), setLost(false), setEra((n) => n + 1))}>
        Draw it again
      </button>
    </div>
  );
  if (!stage)
    return (
      <div className="relative h-full min-h-0 w-full" data-view-era={era}>
        <div ref={host} tabIndex={-1} className="h-full min-h-0 w-full outline-none" aria-label={floor ? "Mesh view" : undefined} onDoubleClick={walk ? undefined : fit} />
        {again}
      </div>
    );
  const label = turning ? "Stop turning the model" : "Keep the model turning";
  return (
    <div className="relative h-full min-h-0 w-full" data-view-era={era}>
      {again}
      <div ref={host} className="h-full w-full" onDoubleClick={() => !pressTaken.current.some(Boolean) && (fit(), setTurning(!still && mayTurn()))} />
      {!onTurning && !still && (
        <button type="button" aria-label={label} title={label} onClick={() => setTurning(!turning)} className="studio-hud absolute right-4 bottom-4 grid size-8 place-items-center rounded-full text-text-1 transition-colors hover:border-gold hover:text-gold">
          {turning ? <Pause className="size-3.5" aria-hidden /> : <RotateCw className="size-3.5" aria-hidden />}
        </button>
      )}
    </div>
  );
}
