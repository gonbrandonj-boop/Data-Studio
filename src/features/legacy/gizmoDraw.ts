// The handles of gizmo3d.ts drawn in a three.js scene: red, green and blue for x, y and z (arrows, the planes' squares
// by the axis they stand across, rings), gold for the middle. One long in client space at the place; the view sets the
// group's size so that they stay as large on the screen.

import * as THREE from "three";
import type { V3 } from "../world/mapModel.ts";
import { ARROW, AXES, PLANES, ringPoints, squareCorners, type AxisName, type Shown } from "./gizmo3d.ts";
import type { Axes } from "./turn3d.ts";

export const GOLD = 0xd8b45a;
const COLOURS: Record<AxisName, number> = { x: 0xe5534b, y: 0x57ab5a, z: 0x539bf5 };
/** The axis a plane's square stands across: its colour. */
const ACROSS: Record<string, AxisName> = { xy: "z", xz: "y", yz: "x" };
const ORIGIN: V3 = { x: 0, y: 0, z: 0 };

/** `root` holds client space (z negated in the scene); `at` stands at the place and is sized by the view. */
export function drawHandles(place: V3, axes: Axes, shown: Shown) {
  const root = new THREE.Group(), at = new THREE.Group(), made: { geometry: THREE.BufferGeometry; material: THREE.Material }[] = [];
  root.scale.set(1, 1, -1);
  at.position.set(place.x, place.y, place.z);
  root.add(at);
  const flat = (pts: readonly V3[]) => new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts.flatMap((p) => [p.x, p.y, p.z]), 3));
  const put = <T extends THREE.Object3D & { geometry: THREE.BufferGeometry; material: THREE.Material }>(o: T, order: number) => {
    o.renderOrder = order;
    made.push(o);
    at.add(o);
  };
  const line = (pts: readonly V3[], color: number, loop = false) => {
    const m = new THREE.LineBasicMaterial({ color, depthTest: false, transparent: true });
    put(loop ? new THREE.LineLoop(flat(pts), m) : new THREE.LineSegments(flat(pts), m), 12);
  };
  const dots = (pts: readonly V3[], color: number, size: number) =>
    put(new THREE.Points(flat(pts), new THREE.PointsMaterial({ color, size, sizeAttenuation: false, depthTest: false, transparent: true })), 13);
  const along = (k: AxisName, by: number): V3 => ({ x: axes[k].x * by, y: axes[k].y * by, z: axes[k].z * by });
  if (shown.move) {
    for (const k of AXES) {
      line([along(k, ARROW.from), along(k, ARROW.to)], COLOURS[k]);
      dots([along(k, ARROW.to)], COLOURS[k], 11);
    }
    for (const g of PLANES) {
      const q = squareCorners(ORIGIN, 1, axes, g), color = COLOURS[ACROSS[g]!];
      line(q, color, true);
      const fill = flat(q);
      fill.setIndex([0, 1, 2, 0, 2, 3]);
      put(new THREE.Mesh(fill, new THREE.MeshBasicMaterial({ color, opacity: 0.25, transparent: true, depthTest: false, side: THREE.DoubleSide })), 11);
    }
    dots([ORIGIN], GOLD, 16);
  }
  if (shown.turn) for (const k of AXES) line(ringPoints(ORIGIN, 1, axes, `r${k}`), COLOURS[k], true);
  const dispose = () => made.forEach((o) => (o.geometry.dispose(), o.material.dispose()));
  return { root, at, dispose };
}
