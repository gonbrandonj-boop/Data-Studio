// Where the pointer's ray meets the ground of the client's map. Pure.

import type { Aimed } from "../useDrag";

/** Looked no further along a ray than this, in steps. */
const FAR = 12_000;

/** Where a ray meets the ground: a field's, or a dungeon's floor under where it points. */
export function groundUnder({ ray }: Aimed, map: { floor: (x: number, z: number, below: number) => number | null }): { x: number; y: number; z: number } | null {
  const { from, way } = ray;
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
