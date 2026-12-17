// Flying through a map: the right button looks around, W A S D and Q E fly while it is held, and the wheel sets the speed;
// without it the wheel goes forward. The middle button slides. Every step grows with the height over the floor.

import * as THREE from "three";

const KEYS: Record<string, [right: number, up: number, forward: number]> = {
  KeyW: [0, 0, 1], KeyS: [0, 0, -1], KeyA: [-1, 0, 0], KeyD: [1, 0, 0], KeyE: [0, 1, 0], KeyQ: [0, -1, 0],
};
/** Turned for each pixel the mouse moves. */
const TURN = 0.003;
/** Heights flown in a second, and gone forward by a notch of the wheel. */
const FLY = 0.9, NOTCH = 0.15;
/** The least height that a step counts with: close to the floor, flying stays a walk. */
const LOWEST = 8;
const STEEPEST = Math.PI / 2;

interface FlyCamera {
  /** Flies on by a moment. false: no key is held. */
  step: (seconds: number) => boolean;
  dispose: () => void;
}

/** `height`: the camera's, over the floor. `moved`: called after every change, and when a key goes down. */
export function flyCamera(canvas: HTMLCanvasElement, camera: THREE.PerspectiveCamera, height: () => number, moved: () => void): FlyCamera {
  const held = new Set<string>(), off = new AbortController();
  let button: number | null = null, speed = 1, x = 0, y = 0;
  const reach = () => Math.max(LOWEST, height());
  const go = (right: number, up: number, forward: number) => {
    const way = new THREE.Vector3(right, 0, -forward).applyQuaternion(camera.quaternion);
    camera.position.add(way).y += up;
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
    if (!(e.buttons & (button === 2 ? 2 : 4))) return letGo();
    const across = e.clientX - x, down = e.clientY - y;
    [x, y] = [e.clientX, e.clientY];
    if (button === 2) {
      camera.rotation.y -= across * TURN;
      camera.rotation.x = THREE.MathUtils.clamp(camera.rotation.x - down * TURN, -STEEPEST, STEEPEST);
    } else {
      const pixel = (2 * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2)) * reach()) / canvas.clientHeight;
      camera.position.add(new THREE.Vector3(-across * pixel, down * pixel, 0).applyQuaternion(camera.quaternion));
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
    if (button !== 2 || !KEYS[e.code] || e.ctrlKey || e.altKey || e.metaKey) return;
    held.add(e.code);
    moved();
  });
  listen("keyup", (e) => void held.delete(e.code));
  listen("wheel", (e) => {
    e.preventDefault();
    const notches = THREE.MathUtils.clamp(-e.deltaY / (e.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? 100 : 3), -3, 3);
    if (button === 2) return void (speed = THREE.MathUtils.clamp(speed * 1.25 ** notches, 0.05, 20));
    go(0, 0, notches * NOTCH * reach());
    moved();
  });

  return {
    step: (seconds) => {
      const step = seconds * speed * FLY * reach();
      for (const key of held) {
        const [right, up, forward] = KEYS[key]!;
        go(right * step, up * step, forward * step);
      }
      return held.size > 0;
    },
    dispose: () => off.abort(),
  };
}
