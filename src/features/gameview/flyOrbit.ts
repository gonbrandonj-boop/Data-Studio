// The orbit of a view that also flies (flyCamera.ts): after each fly step its centre goes ahead of the camera, so the left
// drag turns about what is in the middle of the picture, and OrbitControls' next update leaves the camera where it flew.

import * as THREE from "three";
import type { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";

/** The nearest the centre comes. */
const NEAREST = 8;
/** Straight up and down, less a hair: there OrbitControls would lose which way the picture is turned. */
const STEEPEST = Math.PI / 2 - 1e-4;

/** Puts the camera at `at`, looking at `centre`. OrbitControls cannot drop a glide that still goes on: it ends it at once
 *  here, before that. */
export function place(controls: OrbitControls, at: THREE.Vector3, centre: THREE.Vector3) {
  controls.enableDamping = false;
  controls.update();
  controls.enableDamping = true;
  controls.object.position.copy(at);
  controls.target.copy(centre);
  controls.update();
}

/** `ground`: how far the ground is from a place along a way, null for none. Call the answer after each change of `camera`,
 *  whose rotation order is flyCamera's and whose up is y. */
export function flyOrbit(controls: OrbitControls, camera: THREE.PerspectiveCamera, ground: (from: THREE.Vector3, way: THREE.Vector3) => number | null): () => void {
  const before = camera.position.clone();
  const keep = () => void before.copy(camera.position);
  controls.addEventListener("change", keep);
  return () => {
    const at = camera.position.clone(), { x, y } = camera.rotation;
    const way = new THREE.Vector3(0, 0, -1).applyEuler(new THREE.Euler(THREE.MathUtils.clamp(x, -STEEPEST, STEEPEST), y, 0, "YXZ"));
    // Without ground the centre stays where it was, ahead, until the camera passes it.
    const left = before.distanceTo(controls.target) - at.clone().sub(before).dot(way);
    place(controls, at, at.clone().addScaledVector(way, Math.max(NEAREST, ground(at, way) ?? left)));
    keep();
  };
}
