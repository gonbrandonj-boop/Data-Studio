// What is selected, drawn in gold over the map: a ring at each place, moved by the step of a gesture while it runs; the
// box being drawn for a new area; the corners a box is resized by. In the scene's space (the game's x, y, -z).

import * as THREE from "three";
import type { Spot } from "./picked.ts";

const GOLD = 0xd8b45a;
/** A ring's radius and how high its line stands, in steps. */
const RING = 1.2, STAND = 3;

/** Rings at `spots` moved by (dx, dz); a box from `a` to `b` at height `y`; dots at `corners`. */
export function drawPicks(spots: readonly Spot[], by: { x: number; z: number }, box: { x0: number; z0: number; x1: number; z1: number; y: number } | null, corners: readonly Spot[]) {
  const group = new THREE.Group(), material = new THREE.LineBasicMaterial({ color: GOLD, depthTest: false, transparent: true });
  const points: number[] = [];
  for (const s of spots) {
    const x = s.x + by.x, y = s.y, z = -(s.z + by.z);
    for (let k = 0; k < 24; k++) {
      const a = (k / 24) * 2 * Math.PI, b = ((k + 1) / 24) * 2 * Math.PI;
      points.push(x + Math.sin(a) * RING, y + 0.1, z + Math.cos(a) * RING, x + Math.sin(b) * RING, y + 0.1, z + Math.cos(b) * RING);
    }
    points.push(x, y, z, x, y + STAND, z);
  }
  if (box) {
    const { x0, z0, x1, z1, y } = box, c = [[x0, z0], [x1, z0], [x1, z1], [x0, z1]] as const;
    c.forEach(([ax, az], i) => {
      const [bx, bz] = c[(i + 1) % 4]!;
      points.push(ax, y + 0.2, -az, bx, y + 0.2, -bz);
    });
  }
  const lines = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(points, 3)), material);
  lines.renderOrder = 14;
  group.add(lines);
  const dots = new THREE.Points(
    new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(corners.flatMap((s) => [s.x, s.y + 0.2, -s.z]), 3)),
    new THREE.PointsMaterial({ color: GOLD, size: 11, sizeAttenuation: false, depthTest: false, transparent: true }),
  );
  dots.renderOrder = 15;
  group.add(dots);
  const dispose = () => {
    lines.geometry.dispose();
    material.dispose();
    dots.geometry.dispose();
    (dots.material as THREE.Material).dispose();
  };
  return { group, dispose };
}
