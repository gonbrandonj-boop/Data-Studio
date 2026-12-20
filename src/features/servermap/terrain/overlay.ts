// What the terrain tools draw over the map: the brush's ring on the ground, the roads and rivers as lines along it, the
// line being drawn, a rule's painted area and its places (gold made by the rule, white by hand). In the game's space;
// the group turns it into three.js's (z negated).

import * as THREE from "three";
import type { GroundSpot } from "../../../lib/legacy/groundApi";
import { CELL } from "../place";

const GOLD = 0xe2bf76, WHITE = 0xf4f1ea, BLUE = 0x7fb2d9;
/** The most dots a painted area is drawn with. */
const MOST_DOTS = 20000;
/** How far over the ground the marks are drawn. */
const ABOVE = 0.3;

export type Floor = (x: number, z: number) => number | null;

/** A group in the game's space with its marks, and what frees them. */
export function overlay() {
  const group = new THREE.Group();
  group.scale.set(1, 1, -1);
  group.renderOrder = 14;
  const clear = () => {
    group.traverse((o) => {
      if (o instanceof THREE.Line || o instanceof THREE.Points) (o.geometry.dispose(), (o.material as THREE.Material).dispose());
    });
    group.clear();
  };
  const line = (pts: number[], colour: number, loop = false) => {
    if (pts.length < 6) return;
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3));
    const m = new THREE.LineBasicMaterial({ color: colour, depthTest: false, transparent: true, opacity: 0.95 });
    const o = loop ? new THREE.LineLoop(g, m) : new THREE.Line(g, m);
    o.renderOrder = 14;
    group.add(o);
  };
  const dots = (pts: number[], colour: number, size: number) => {
    if (!pts.length) return;
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3));
    const o = new THREE.Points(g, new THREE.PointsMaterial({ color: colour, size, sizeAttenuation: false, depthTest: false, transparent: true, opacity: 0.85 }));
    o.renderOrder = 15;
    group.add(o);
  };
  return { group, clear, line, dots };
}

/** Points along the ground from `a` to `b`, one a cell. */
function along(floor: Floor, a: [number, number], b: [number, number]): number[] {
  const n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / CELL)), out: number[] = [];
  for (let i = 0; i <= n; i++) {
    const x = a[0] + ((b[0] - a[0]) * i) / n, z = a[1] + ((b[1] - a[1]) * i) / n;
    out.push(x, (floor(x, z) ?? 0) + ABOVE, z);
  }
  return out;
}

/** The brush's ring of radius `size` at (x, z), on the ground. */
export function ringPoints(floor: Floor, x: number, z: number, size: number): number[] {
  return Array.from({ length: 64 }, (_, k) => {
    const a = (k / 64) * Math.PI * 2, px = x + Math.sin(a) * size, pz = z + Math.cos(a) * size;
    return [px, (floor(px, pz) ?? floor(x, z) ?? 0) + ABOVE, pz];
  }).flat();
}

/** A brush's outline (offsets from its middle, shape.ts `outline`) at (x, z), on the ground. */
export function outlinePoints(floor: Floor, x: number, z: number, offsets: readonly [number, number][]): number[] {
  return offsets.flatMap(([dx, dz]) => [x + dx, (floor(x + dx, z + dz) ?? floor(x, z) ?? 0) + ABOVE, z + dz]);
}

/** A polyline on the ground, and a dot at each of its points. */
export function pathPoints(floor: Floor, points: readonly [number, number][]): { path: number[]; ends: number[] } {
  const path = points.slice(1).flatMap((p, i) => along(floor, points[i]!, p));
  const ends = points.flatMap(([x, z]) => [x, (floor(x, z) ?? 0) + ABOVE, z]);
  return { path: points.length === 1 ? ends : path, ends };
}

/** The painted area's samples as dots, thinned to at most [`MOST_DOTS`]. */
export function areaPoints(floor: Floor, area: Uint8Array, side: number): number[] {
  let n = 0;
  area.forEach((on) => (n += on));
  const every = Math.max(1, Math.ceil(Math.sqrt(n / MOST_DOTS))), out: number[] = [];
  for (let r = 0; r < side; r += every)
    for (let c = 0; c < side; c += every) if (area[r * side + c]) out.push(c * CELL, (floor(c * CELL, r * CELL) ?? 0) + ABOVE, r * CELL);
  return out;
}

/** A rule's places as dots on the ground: made by the rule, then by hand. */
export function spotPoints(floor: Floor, spots: readonly GroundSpot[]): [number[], number[]] {
  const rule: number[] = [], hand: number[] = [];
  for (const s of spots) (s.hand ? hand : rule).push(s.x, (floor(s.x, s.z) ?? 0) + s.lift + 1, s.z);
  return [rule, hand];
}

export const COLOURS = { brush: GOLD, line: BLUE, chosen: GOLD, rule: GOLD, hand: WHITE } as const;
