// The shape of a terrain brush: a circle, a square, a rectangle (longer one way, and turned) or a mask (a picture's
// brightness). How much of a dab reaches a point is the shape's own measure of how far out the point lies, softened
// over the brush's falloff, or the mask's value there. Pure.

/** A mask: `side` by `side` values from 0 to 1, row by row from the far left (-x, -z of the brush). */
export interface Mask { side: number; values: Float32Array }

export type ShapeKind = "circle" | "square" | "rect" | "mask";
/** `aspect`: a rectangle's length along its own z for a width of 1; `turn`: degrees it is turned about the middle. */
export interface Shape { kind: ShapeKind; aspect: number; turn: number; mask: Mask | null }

export const CIRCLE: Shape = { kind: "circle", aspect: 1, turn: 0, mask: null };
/** The longest and the shortest a rectangle is for its width. */
export const MOST_ASPECT = 8, LEAST_ASPECT = 1 / 8;
/** The side of the biggest mask kept (a picture is scaled down to it). */
export const MOST_MASK = 256;

const aspectOf = (s: Shape) => (s.kind === "rect" ? Math.min(MOST_ASPECT, Math.max(LEAST_ASPECT, s.aspect || 1)) : 1);

/** (dx, dz) in the brush's own directions: turned back by its turn. */
function own(dx: number, dz: number, s: Shape): [number, number] {
  if (s.kind === "circle" || !s.turn) return [dx, dz];
  const a = (s.turn * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
  return [dx * cos + dz * sin, dz * cos - dx * sin];
}

/** How far out of a brush of half-width `size` the point (dx, dz) from its middle lies: 0 in the middle, 1 on its
 *  edge, more outside. */
export function outOf(dx: number, dz: number, size: number, s: Shape): number {
  if (s.kind === "circle") return Math.hypot(dx, dz) / size;
  const [u, v] = own(dx, dz, s);
  return Math.max(Math.abs(u) / size, Math.abs(v) / (size * aspectOf(s)));
}

/** How much reaches a point `out` of the way to the edge: 1 up to where the falloff begins (`1 - falloff` of the way),
 *  0 at the edge, a cosine between. A falloff of 0 is a hard edge, 1 falls off from the middle. */
export function edge(out: number, falloff: number): number {
  if (out >= 1) return 0;
  const f = Math.min(1, Math.max(0, falloff)), flat = 1 - f;
  if (out <= flat) return 1;
  return 0.5 * (1 + Math.cos((Math.PI * (out - flat)) / f));
}

/** The mask's value at (u, v), each from -1 to 1 across it, between its four nearest values; 0 outside. */
export function maskAt(mask: Mask, u: number, v: number): number {
  if (Math.abs(u) > 1 || Math.abs(v) > 1 || mask.side < 1) return 0;
  const last = mask.side - 1, x = ((u + 1) / 2) * last, y = ((v + 1) / 2) * last;
  const x0 = Math.floor(x), y0 = Math.floor(y), x1 = Math.min(last, x0 + 1), y1 = Math.min(last, y0 + 1), fx = x - x0, fy = y - y0;
  const at = (c: number, r: number) => mask.values[r * mask.side + c] ?? 0;
  return (at(x0, y0) * (1 - fx) + at(x1, y0) * fx) * (1 - fy) + (at(x0, y1) * (1 - fx) + at(x1, y1) * fx) * fy;
}

/** How much of a dab of half-width `size` reaches (dx, dz) from its middle, 0 to 1. A mask is its own falloff. */
export function weightAt(dx: number, dz: number, size: number, falloff: number, s: Shape): number {
  if (s.kind === "mask") {
    if (!s.mask) return 0;
    const [u, v] = own(dx, dz, s);
    return maskAt(s.mask, u / size, v / size);
  }
  return edge(outOf(dx, dz, size, s), falloff);
}

/** How far from its middle a brush of half-width `size` can reach, whichever way it is turned. */
export function reachOf(size: number, s: Shape): number {
  if (s.kind === "circle") return size;
  return size * Math.hypot(1, aspectOf(s));
}

/** The brush's outline as offsets (dx, dz) from its middle, `scale` of the way out (1: its edge). */
export function outline(size: number, s: Shape, scale = 1): [number, number][] {
  if (s.kind === "circle") return Array.from({ length: 64 }, (_, k): [number, number] => [Math.sin((k / 64) * Math.PI * 2) * size * scale, Math.cos((k / 64) * Math.PI * 2) * size * scale]);
  const w = size * scale, l = size * aspectOf(s) * scale, a = (s.turn * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
  const corners: [number, number][] = [[-w, -l], [w, -l], [w, l], [-w, l]];
  // Eight points a side, so the line follows the ground under it.
  return corners.flatMap(([u, v], i) => {
    const [u2, v2] = corners[(i + 1) % 4]!;
    return Array.from({ length: 8 }, (_, k): [number, number] => {
      const pu = u + ((u2 - u) * k) / 8, pv = v + ((v2 - v) * k) / 8;
      return [pu * cos - pv * sin, pu * sin + pv * cos];
    });
  });
}

/** A mask from a picture's pixels (`rgba`, `width` by `height`): its brightness, scaled to a square of at most
 *  [`MOST_MASK`] a side, the picture's longer side filling it. Null when the picture has no pixel. */
export function maskOf(rgba: Uint8ClampedArray | Uint8Array, width: number, height: number): Mask | null {
  if (width < 1 || height < 1 || rgba.length < width * height * 4) return null;
  const side = Math.min(MOST_MASK, Math.max(width, height)), values = new Float32Array(side * side);
  for (let r = 0; r < side; r++)
    for (let c = 0; c < side; c++) {
      // The picture is centred in the square; outside it the mask is 0.
      const x = Math.floor(((c + 0.5) / side) * Math.max(width, height) - (Math.max(width, height) - width) / 2);
      const y = Math.floor(((r + 0.5) / side) * Math.max(width, height) - (Math.max(width, height) - height) / 2);
      if (x < 0 || y < 0 || x >= width || y >= height) continue;
      const k = (y * width + x) * 4;
      // Brightness as the eye weighs it, times the picture's own alpha.
      values[r * side + c] = ((0.299 * rgba[k]! + 0.587 * rgba[k + 1]! + 0.114 * rgba[k + 2]!) / 255) * (rgba[k + 3]! / 255);
    }
  return { side, values };
}
