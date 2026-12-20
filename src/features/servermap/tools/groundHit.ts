// Where the pointer's ray meets the ground of the client's map. Pure.

import type { Aimed } from "../useDrag";

/** Looked no further along a ray than this, in steps. */
const FAR = 12_000;

/** The ground a ray is followed to: a field's height under a place, or a dungeon's floors, which the ray is tried
 *  against themselves (`rayFloor`: the first floor it meets from above, of those shown). */
export interface Ground {
  floor: (x: number, z: number, below: number) => number | null;
  rayFloor?: ((from: readonly [number, number, number], way: readonly [number, number, number]) => { x: number; y: number; z: number } | null) | null;
}

/** Where a ray meets the ground: a field's, or the floor of a dungeon it points at. */
export function groundUnder({ ray }: Aimed, map: Ground): { x: number; y: number; z: number } | null {
  const { from, way } = ray;
  if (map.rayFloor) {
    const on = map.rayFloor(from, way);
    return on && { x: on.x, y: on.y, z: on.z };
  }
  const over = (t: number) => {
    const x = from[0] + way[0] * t, z = from[2] + way[2] * t, floor = map.floor(x, z, from[1] + way[1] * t + 1);
    return floor === null ? null : from[1] + way[1] * t - floor;
  };
  let before = 0;
  // shortcut: steps of at least a step, so a floor thinner than that may be passed; fine on a field and most dungeons.
  for (let t = 0; t < FAR; ) {
    const high = over(t);
    if (high !== null && high <= 0) {
      for (let i = 0; i < 12; i++) {
        const half = (before + t) / 2, h = over(half);
        if (h !== null && h <= 0) t = half;
        else before = half;
      }
      return { x: from[0] + way[0] * t, y: from[1] + way[1] * t, z: from[2] + way[2] * t };
    }
    before = t;
    t += high === null ? 8 : Math.max(1, high * 0.4);
  }
  return null;
}
