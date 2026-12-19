// Turning an NPC on a server map's 3D page: E shows a ring around the selected one (three.js's TransformControls on a
// stand-in at its place), W hides it, Ctrl snaps; End puts an NPC, a portal or a ladder on the ground. Both looks: the
// stage's canvas lies over the game's picture with its camera, so the ring is drawn and dragged there too. Escape, a lost
// pointer or a lost focus put the ring back and write nothing. What is written goes through the grid's row, as a drag's
// does (useDrag.ts `tableWrite`).

import { useEffect, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";
import { floorAt, npcTurned, TURN_STEP, type V3 } from "./steps.ts";
import { matches } from "../../lib/keyBindings.ts";
import type { Change, Kind } from "./shapes.ts";
import type { StageHandle } from "./MapStage";
import { awayAt } from "./cameraViews.ts";

type Lost = "read" | "chosen";
/** What hears the ring's drags; a turn is in radians about three.js's +y. */
interface GizmoCalls {
  start: () => void;
  done: (turn: number, snap: boolean) => void;
  back: () => void;
  /** The drag was ended by the page, not the user: `read`, the map read again; `chosen`, the thing changed. */
  lost: (turn: number, why: Lost) => void;
}
interface Gizmo {
  controls: TransformControls;
  /** Stands at `at` (the game's) for `who`; hidden without a place. A drag of another `who`, or of nothing, is put back. */
  put: (at: V3 | null, who?: string) => void;
  dragging: () => boolean;
  /** The last press of the mouse was on the ring: it is no click. */
  pressed: () => boolean;
  /** Back where it was put, unturned. */
  reset: () => void;
  dispose: () => void;
}

/** Less than this in a camera's matrix is a float's leftover of a zero. */
const EXACT = 1e-9;

/** The ring on `canvas`, drawn into `scene` by `camera`; `calls` hears its drags. */
export function gizmoOn(scene: THREE.Scene, camera: THREE.Camera, canvas: HTMLElement, draw: () => void, calls: () => GizmoCalls, /** The Snap switch: as Ctrl held. */ snap: () => boolean = () => false): Gizmo {
  const off = new AbortController(), stand = new THREE.Object3D();
  let place: THREE.Vector3 | null = null, owner: string | undefined, ctrl = false, pressed = false, up = false;
  let held: { turn: THREE.Quaternion; off: AbortController } | null = null;
  // Before the controls' own: a press clears `pressed` and a button going up is told apart from a lost pointer.
  canvas.addEventListener("pointerdown", () => ((pressed = false), (up = false)), { signal: off.signal });
  canvas.addEventListener("pointerup", () => (up = true), { signal: off.signal });
  const controls = new TransformControls(camera, canvas), helper = controls.getHelper();
  controls.setSpace("world");
  controls.setMode("rotate");
  controls.showE = controls.showXYZE = controls.showX = controls.showZ = false; // about the vertical only
  scene.add(stand, helper);

  const turned = (h: NonNullable<typeof held>): number => {
    const q = h.turn.clone().invert().multiply(stand.quaternion), turn = 2 * Math.atan2(q.y, q.w);
    return turn > Math.PI ? turn - 2 * Math.PI : turn <= -Math.PI ? turn + 2 * Math.PI : turn;
  };
  const back = () => {
    if (place) stand.position.copy(place);
    stand.quaternion.identity();
    stand.updateMatrixWorld();
    draw();
  };
  /** Ends a drag before its button goes up: `then` hears where it was. */
  const stop = (then: (turn: number) => void) => {
    const h = held;
    if (!h) return;
    held = null;
    h.off.abort();
    const turn = turned(h);
    if (controls.dragging) {
      controls.reset();
      controls.pointerUp(null); // its mouseUp finds no drag
    }
    back();
    then(turn);
  };
  const snapping = () => ctrl || snap(), snaps = () => controls.setRotationSnap(snapping() ? TURN_STEP : null);
  window.addEventListener("keydown", (k) => k.key === "Control" && ((ctrl = true), snaps()), { signal: off.signal });
  window.addEventListener("keyup", (k) => k.key === "Control" && ((ctrl = false), snaps()), { signal: off.signal });
  window.addEventListener("blur", () => ((ctrl = false), snaps()), { signal: off.signal });

  controls.addEventListener("change", draw);
  controls.addEventListener("mouseDown", () => {
    pressed = true;
    snaps(); // the Snap switch may have been turned since the last key
    const mine = new AbortController(), cancel = () => stop(() => calls().back());
    held = { turn: stand.quaternion.clone(), off: mine };
    calls().start();
    window.addEventListener("keydown", (k) => {
      if (k.key !== "Escape") return;
      k.preventDefault();
      k.stopImmediatePropagation();
      cancel();
    }, { signal: mine.signal, capture: true });
    window.addEventListener("blur", cancel, { signal: mine.signal });
    canvas.addEventListener("lostpointercapture", () => up || cancel(), { signal: mine.signal });
  });
  controls.addEventListener("mouseUp", () => {
    const h = held;
    if (!h) return;
    held = null;
    h.off.abort();
    calls().done(turned(h), snapping());
  });

  return {
    controls,
    put: (at, who) => {
      if (held && who === owner && at) return; // the thing dragged is still there: the drag goes on
      if (held) stop((turn) => calls().lost(turn, "chosen")); // the thing chosen went or changed under the drag
      owner = who;
      if (!at) {
        place = null;
        controls.detach();
        return draw();
      }
      place = new THREE.Vector3(at[0], at[1], -at[2]);
      back();
      controls.attach(stand);
      draw();
    },
    dragging: () => held !== null,
    pressed: () => pressed,
    reset: back,
    dispose: () => {
      stop((turn) => calls().lost(turn, "read"));
      off.abort();
      controls.detach();
      controls.dispose();
      scene.remove(stand, helper);
      draw();
    },
  };
}

/** The shape chosen: its list and row, its place (the game's), an NPC's angle, whether it may move, its words. */
interface ServerPick { list: Kind; row: number; at: V3 | null; angle: number | null; free: boolean; name: string }
/** What a gesture asks of the page, read again at each use. */
export interface TurnerArgs {
  map: { floor: (x: number, z: number, below: number) => number | null } | null;
  server: ServerPick | null;
  setTurning: (turning: boolean) => void;
  /** A value typed on the panel is not saved yet; `refuse` says so (WAIT). */
  typing: () => boolean;
  refuse: () => void;
  say: (words: string) => void;
  /** Says why the chosen shape cannot be moved (useDrag's `locked`). */
  lockedServer: () => void;
  /** Writes a shape's change through the grid's row (`tableWrite`). */
  write: (change: Change) => Promise<boolean>;
  /** The ring back where it was put. */
  reset: () => void;
}
type KeyLike = { key: string; code: string; ctrlKey: boolean; altKey: boolean; metaKey: boolean; preventDefault: () => void };

/** The page's gestures, out of React so that they can be run as they are. */
export class Turner implements GizmoCalls {
  /** The name of what is being dragged. */
  private held: string | null = null;
  private readonly get: () => TurnerArgs;
  constructor(get: () => TurnerArgs) {
    this.get = get;
  }

  /** Where the ring stands: the NPC chosen. */
  aim(): { at: V3; who: string } | null {
    const { map, server } = this.get();
    return map && server?.at && server.list === "npcs" ? { at: server.at, who: `${server.list}:${server.row}` } : null;
  }

  start() {
    this.held = this.get().server?.name ?? null;
  }

  done(turn: number, snap: boolean) {
    this.held = null;
    const a = this.get(), s = a.server;
    if (!s || !turn) return a.reset();
    if (!s.free) return (a.lockedServer(), a.reset());
    if (a.typing()) return (a.refuse(), a.reset());
    if (s.angle === null || !Number.isFinite(s.angle)) return (a.say(`${s.name} cannot be turned: its angle is not a number the studio can read.`), a.reset());
    void a.write({ row: ["npcs", s.row], edits: [{ path: ["points", 0, "angle"], text: String(Math.fround(npcTurned(s.angle, turn, snap))) }] }).then((ok) => ok || a.reset());
  }

  back() {
    this.held = null;
    this.get().reset();
  }

  lost(turn: number, why: Lost) {
    const name = this.held;
    this.back();
    if (!name || !turn) return;
    const reason = why === "read" ? "the map was read again during the drag" : "the thing chosen changed during the drag";
    this.get().say(`${name} was not turned: ${reason}, so nothing was written. Do it again.`);
  }

  /** KeyE and KeyW show and hide the ring: the tool row's message (MapPage's `ring`), whatever the tools' keys are; the
   *  keyboard's keys go to `ground`. */
  key(x: KeyLike): boolean {
    if ((x.code !== "KeyW" && x.code !== "KeyE") || x.ctrlKey || x.altKey || x.metaKey) return this.ground(x);
    x.preventDefault();
    this.get().setTurning(x.code === "KeyE");
    return true;
  }

  /** The key that puts the thing chosen on the ground (lib/keyBindings.ts; End unless the user changed it). A key it
   *  takes is not the page's: true. */
  ground(x: KeyLike): boolean {
    const a = this.get();
    if (!matches(x, "ground") || !a.server?.at) return false;
    x.preventDefault();
    this.toGround(a.server);
    return true;
  }

  /** Its height put on the floor under it, through its grid row. */
  private toGround(s: ServerPick) {
    const a = this.get();
    if (!s.free) return a.lockedServer();
    if (a.typing()) return a.refuse();
    const floor = a.map && floorAt(s.at!, a.map.floor);
    if (floor === null || !Number.isFinite(floor)) return a.say(`${s.name} cannot be put on the ground: there is no ground under it to put it on.`);
    if (Math.fround(floor) === Math.fround(s.at![1])) return;
    void a.write({ row: [s.list, s.row], edits: [{ path: [...(s.list === "npcs" ? ["points", 0] : []), "y"], text: String(Math.fround(floor)) }] });
  }
}

/** The page's side: what the ring needs of the stage and its map, and the page's words. */
interface GizmoArgs extends Omit<TurnerArgs, "setTurning" | "reset"> {
  handle: RefObject<StageHandle | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  /** The Snap switch: a turn is whole steps, as with Ctrl held. */
  snap?: boolean;
}

export function useGizmo(a: GizmoArgs) {
  const [turning, setTurning] = useState(false);
  const gizmo = useRef<Gizmo | null>(null), latest = useRef<TurnerArgs | null>(null);
  latest.current = { ...a, setTurning, reset: () => gizmo.current?.reset() };
  const snap = useRef(false);
  snap.current = !!a.snap;
  const turner = useRef<Turner | null>(null);
  turner.current ??= new Turner(() => latest.current!);
  const { map, handle, canvas } = a;
  useEffect(() => {
    const stage = handle.current, on = canvas();
    if (!stage || !on || !map) return;
    const g = gizmoOn(stage.scene, stage.eye, on, () => stage.draw(), () => turner.current!, () => snap.current);
    g.controls.viewport = stage.mainView; // the ring's pointer is measured in the edited view (splitViews.ts)
    gizmo.current = g;
    // The ring is sized and dragged with the camera of the picture. three turns it by the drag over the camera's
    // distance (TransformControls.js `ROTATION_SPEED`), and an orthographic camera stands far behind what it shows: the
    // ring gets one of the same picture that stands as far from the ring as a perspective camera would.
    const flat = new THREE.OrthographicCamera(), way = new THREE.Vector3();
    const follow = stage.watch(() => {
      const eye = stage.eye, at = g.controls.object?.position;
      if (eye instanceof THREE.PerspectiveCamera || !at) return void (g.controls.camera = eye);
      flat.copy(eye);
      const depth = eye.getWorldDirection(way).dot(at) - way.dot(eye.position);
      flat.position.addScaledVector(way, depth - awayAt(stage.lens.half, stage.camera.fov));
      // Seen along its axis three turns the ring by the angle the pointer goes round it, and takes "along" as exactly
      // so: a quarter turn's cosine is 6e-17 in floats, which the camera's own matrix is cleared of here.
      flat.matrixAutoUpdate = false;
      flat.updateMatrix();
      flat.matrix.fromArray(flat.matrix.elements.map((n) => (Math.abs(n) < EXACT ? 0 : n)));
      flat.updateMatrixWorld(true);
      g.controls.camera = flat;
    });
    return () => ((gizmo.current = null), follow(), g.dispose());
  }, [map, handle, canvas]);
  const aim = turning ? turner.current.aim() : null, where = aim && `${aim.who} ${aim.at.join()}`;
  useEffect(() => {
    gizmo.current?.put(aim?.at ?? null, aim?.who);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [where, map]);
  const t = turner.current;
  return {
    onKey: (x: KeyLike) => t.key(x),
    onGround: (x: KeyLike) => t.ground(x),
    dragging: () => gizmo.current?.dragging() ?? false,
    pressed: () => gizmo.current?.pressed() ?? false,
    /** The pointer is on the ring: a press there turns, with Alt too (it is not the camera's). */
    hot: () => !!gizmo.current?.controls.axis,
  };
}
