// Flying through a map: the right button looks around, the fly keys (W A S D and Q E, unless the user changed them:
// lib/keyBindings.ts) fly while it is held, and the wheel sets the speed; without it the wheel goes forward. The middle
// button slides. Every step grows with the height over the floor. Where the page gives a `lens`: Alt and the left button
// turn the camera about a point (`orbit`), an orthographic picture is slid and made larger where a perspective one is
// flown, and walking keeps the camera on its feet.

import * as THREE from "three";
import { matches, type CommandId } from "../../lib/keyBindings.ts";
import { orbited, speedWithin } from "../servermap/cameraViews.ts";

const KEYS: [CommandId, right: number, up: number, forward: number][] = [
  ["flyForward", 0, 0, 1], ["flyBack", 0, 0, -1], ["flyLeft", -1, 0, 0], ["flyRight", 1, 0, 0], ["flyUp", 0, 1, 0], ["flyDown", 0, -1, 0],
];
/** Turned for each pixel the mouse moves. */
const TURN = 0.003;
/** Heights flown in a second, and gone forward by a notch of the wheel. */
const FLY = 0.9, NOTCH = 0.15;
/** The least height that a step counts with: close to the floor, flying stays a walk. */
const LOWEST = 8;
const STEEPEST = Math.PI / 2;
/** Steps walked in a second at the first speed. No evidence of the game's own pace was looked for: a ruling. */
const WALK = 8;
const UP = new THREE.Vector3(0, 1, 0);
/** The `buttons` bit of each button that moves the camera: left (an orbit), middle, right. */
const HELD: Record<number, number> = { 0: 1, 1: 4, 2: 2 };

/** How the page's view is seen (servermap/MapStage.tsx); a camera without one is a perspective one that flies. */
export interface FlyLens {
  /** Half the height of an orthographic picture, in steps; null for a perspective one. */
  half: () => number | null;
  /** Makes the orthographic picture show `by` times as much. */
  zoom: (by: number) => void;
  /** Walking: the height to stand at over a place, null where there is no floor. null: flying. */
  feet: () => ((at: THREE.Vector3) => number | null) | null;
}

interface FlyCamera {
  /** Flies on by a moment. false: no key is held. */
  step: (seconds: number) => boolean;
  /** Turns the camera about `pivot` while the left button of `down` stays held. */
  orbit: (down: PointerEvent, pivot: THREE.Vector3) => void;
  speed: () => number;
  setSpeed: (to: number) => void;
  dispose: () => void;
}

/** `height`: the camera's, over the floor. `moved`: called after every change, and when a key goes down. `high`: how high
 *  the camera's picture is in CSS pixels, where it is not the whole canvas (servermap/splitViews.ts). */
export function flyCamera(canvas: HTMLCanvasElement, camera: THREE.PerspectiveCamera, height: () => number, moved: () => void, high: () => number = () => canvas.clientHeight, lens?: FlyLens): FlyCamera {
  /** The ways of the fly keys held, by the key's place. */
  const held = new Map<string, (typeof KEYS)[number]>(), off = new AbortController();
  let button: number | null = null, speed = 1, x = 0, y = 0, pivot: THREE.Vector3 | null = null;
  const half = () => lens?.half() ?? null;
  /** What a step is counted with: the height over the floor, or the size of an orthographic picture. */
  const reach = () => half() ?? Math.max(LOWEST, height());
  const go = (right: number, up: number, forward: number) => {
    const flat = half(), feet = lens?.feet() ?? null;
    // An orthographic picture has no nearer: forward shows less of the map, back more.
    if (flat !== null && forward) lens!.zoom(Math.exp(-forward / flat));
    const way = new THREE.Vector3(right, 0, flat === null ? -forward : 0);
    if (!feet) return void (camera.position.add(way.applyQuaternion(camera.quaternion)).y += up);
    // On foot: over the ground whichever way the camera looks, and never off it.
    camera.position.add(way.applyAxisAngle(UP, camera.rotation.y));
    camera.position.y = feet(camera.position) ?? camera.position.y;
  };
  const letGo = () => {
    button = null;
    held.clear();
  };
  const listen = <K extends keyof HTMLElementEventMap>(type: K, run: (e: HTMLElementEventMap[K]) => void) => canvas.addEventListener(type, run, { signal: off.signal, passive: false });

  listen("contextmenu", (e) => e.preventDefault());
  // After a look that ends beside the canvas, the menu event goes to what lies there. The menu key's has no right button.
  let looked = false;
  const first = { capture: true, signal: off.signal };
  window.addEventListener("pointerdown", (e) => void (looked = e.button === 2 && e.target === canvas), first);
  window.addEventListener("contextmenu", (e) => {
    if (!looked || e.button !== 2) return;
    e.preventDefault();
    e.stopPropagation();
  }, first);
  listen("mousedown", (e) => e.button === 1 && e.preventDefault()); // Windows would scroll
  listen("pointerdown", (e) => {
    if (button !== null || (e.button !== 2 && e.button !== 1)) return;
    button = e.button;
    [x, y] = [e.clientX, e.clientY];
    canvas.setPointerCapture(e.pointerId);
    canvas.focus({ preventScroll: true }); // the keys are the canvas's own, so typing in a field never flies
  });
  // A second button that goes up comes as a move; the capture ends with the last one.
  listen("pointermove", (e) => {
    if (button === null) return;
    if (!(e.buttons & HELD[button]!)) return letGo();
    const across = e.clientX - x, down = e.clientY - y;
    [x, y] = [e.clientX, e.clientY];
    if (button === 1) {
      const flat = half(), pixel = (flat !== null ? 2 * flat : 2 * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2)) * reach()) / high();
      camera.position.add(new THREE.Vector3(-across * pixel, down * pixel, 0).applyQuaternion(camera.quaternion));
      const feet = lens?.feet();
      if (feet) camera.position.y = feet(camera.position) ?? camera.position.y;
    } else {
      const was = camera.quaternion.clone();
      camera.rotation.y -= across * TURN;
      camera.rotation.x = THREE.MathUtils.clamp(camera.rotation.x - down * TURN, -STEEPEST, STEEPEST);
      // The right button looks around from where the camera is; an orbit goes round its point.
      if (button === 0 && pivot) camera.position.copy(orbited(camera.position, pivot, was, camera.quaternion));
    }
    moved();
  });
  listen("lostpointercapture", letGo);
  listen("blur", letGo); // also when the window loses the focus: no keyup comes then
  listen("keydown", (e) => {
    if (button === null) return;
    // While a button is held no key is the page's: an arrow would move what is selected, Ctrl+Z take an edit back.
    e.preventDefault();
    e.stopPropagation();
    const way = KEYS.find(([id]) => matches(e, id));
    if (button !== 2 || !way || e.ctrlKey || e.altKey || e.metaKey) return;
    held.set(e.code, way);
    moved();
  });
  listen("keyup", (e) => void held.delete(e.code));
  listen("wheel", (e) => {
    e.preventDefault();
    const notches = THREE.MathUtils.clamp(-e.deltaY / (e.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? 100 : 3), -3, 3);
    if (button === 2) speed = speedWithin(speed * 1.25 ** notches);
    else go(0, 0, notches * NOTCH * reach());
    moved(); // a new speed too: the page shows it
  });

  return {
    step: (seconds) => {
      const step = seconds * speed * (lens?.feet() ? WALK : FLY * reach());
      for (const [, right, up, forward] of held.values()) go(right * step, up * step, forward * step);
      return held.size > 0;
    },
    orbit: (down, about) => {
      if (button !== null || down.button !== 0) return;
      button = 0;
      pivot = about.clone();
      [x, y] = [down.clientX, down.clientY];
      canvas.setPointerCapture(down.pointerId);
      canvas.focus({ preventScroll: true });
    },
    speed: () => speed,
    setSpeed: (to) => {
      speed = speedWithin(to);
      moved();
    },
    dispose: () => off.abort(),
  };
}
