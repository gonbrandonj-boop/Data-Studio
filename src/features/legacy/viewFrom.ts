// A camera's screen and the pointer's ray, in client space: what every pick, handle and drag of the 3D view is worked
// out from (useMove3D.ts `viewOf` gives the stage's camera and the edited view's box). Pure, so the view's own checks
// (selftest/viewChecks.ts) run on the same arithmetic as the page.

import * as THREE from "three";
import type { V3 } from "../world/mapModel.ts";
import type { Ray, Screen } from "./move3d.ts";

/** The handles' size, as a part of their distance from the camera: at the game's 60 degrees an arrow is about an
 *  eighth of the view's height. */
const SIZE = 0.18;

/** The size of the handles that stand at `at` (the scene's own place: three.js's, z negated) for a camera at `camera`
 *  (the game's), so that they stay as large on the screen. `far`: the distance to count them at instead of the
 *  camera's own, for an orthographic picture, where things are as large at every distance. */
export const handleSize = (camera: V3, at: V3, far?: number | null): number => SIZE * (far ?? Math.hypot(camera.x - at.x, camera.y - at.y, camera.z + at.z));

/** A view's box on the page, in pixels. */
export interface ViewBox { left: number; top: number; width: number; height: number }

/** The screen and the pointer's ray of `cam` drawing into `r`, in client space (the scene's client group is scaled
 *  1, 1, -1), and the way the camera looks. The camera's world matrix is brought up to date first. */
export function viewFrom(cam: THREE.Camera, r: ViewBox) {
  cam.updateMatrixWorld();
  const screen: Screen = (p) => {
    const v = new THREE.Vector3(p.x, p.y, -p.z).applyMatrix4(cam.matrixWorldInverse);
    if (v.z >= 0) return null;
    v.applyMatrix4(cam.projectionMatrix);
    return { x: r.left + ((v.x + 1) / 2) * r.width, y: r.top + ((1 - v.y) / 2) * r.height };
  };
  const ray = (x: number, y: number): Ray => {
    const c = new THREE.Raycaster();
    c.setFromCamera(new THREE.Vector2(((x - r.left) / r.width) * 2 - 1, -((y - r.top) / r.height) * 2 + 1), cam);
    const { origin: o, direction: d } = c.ray;
    return { from: { x: o.x, y: o.y, z: -o.z }, way: { x: d.x, y: d.y, z: -d.z } };
  };
  const way = cam.getWorldDirection(new THREE.Vector3());
  return { screen, ray, view: { x: way.x, y: way.y, z: -way.z } };
}
