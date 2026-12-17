// Where things stand on a client map: the ground's height and its normals. Pure.

/** The float a JSON value holds: a number, or "f32 " and its bits; anything else is NaN. */
export function f32(v: unknown): number {
  if (typeof v === "number") return v;
  const bits = typeof v === "string" && /^f32 [0-9a-f]{8}$/.test(v) ? parseInt(v.slice(4), 16) : null;
  if (bits === null) return NaN;
  const view = new DataView(new ArrayBuffer(4));
  view.setUint32(0, bits);
  return view.getFloat32(0);
}

/** Steps between two samples of the ground. */
export const CELL = 2;
/** Cells along a patch of ground. */
export const PATCH = 512;

/** The normals of patch (`patchX`, `patchZ`), laid out as ground.ts `patchGeometry`'s positions, from the
 *  whole field (central differences, clamped at its edge): two patches light the edge they share alike, no seam. */
export function fieldNormals(ground: { side: number; heights: Float32Array }, patchX: number, patchZ: number): Float32Array {
  const { side, heights } = ground, last = side - 1, row = PATCH + 1, out = new Float32Array(row * row * 3);
  const h = (x: number, z: number) => heights[Math.min(Math.max(z, 0), last) * side + Math.min(Math.max(x, 0), last)]!;
  for (let r = 0, k = 0; r < row; r++)
    for (let c = 0; c < row; c++) {
      const x = patchX * PATCH + c, z = patchZ * PATCH + r;
      // Positions are (x * CELL, h, -z * CELL): the cross of the two slopes, over 2 * CELL.
      const nx = h(x - 1, z) - h(x + 1, z), ny = 2 * CELL, nz = h(x, z + 1) - h(x, z - 1), length = Math.hypot(nx, ny, nz);
      out[k++] = nx / length;
      out[k++] = ny / length;
      out[k++] = nz / length;
    }
  return out;
}

/** The ground's height at the game's x and z, on the triangles that are drawn; null outside the map. */
export function heightAt(ground: { side: number; heights: Float32Array }, x: number, z: number): number | null {
  const { side, heights } = ground, last = side - 1, across = x / CELL, along = z / CELL;
  if (!(across >= 0 && along >= 0 && across <= last && along <= last)) return null;
  const c = Math.min(Math.floor(across), last - 1), r = Math.min(Math.floor(along), last - 1), u = across - c, v = along - r, at = r * side + c;
  const a = heights[at]!, b = heights[at + 1]!, d = heights[at + side]!, e = heights[at + side + 1]!;
  return u + v <= 1 ? a + u * (b - a) + v * (d - a) : e + (1 - u) * (d - e) + (1 - v) * (b - e);
}
