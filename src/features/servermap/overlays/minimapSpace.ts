// The small map in a corner of the 3D picture, what can be said of it without a picture: where a point of the map is
// in it and back, what an arrow key steps to, and the wedge that says which way the camera looks. North (the game's
// +z) is up and east (+x) right, as in the editor's From above view and the older page's 2D map.

/** Its side on the screen, in CSS pixels. */
export const MINIMAP_SIZE = 180;
/** What an arrow key moves the camera by: this share of the map's side. */
export const KEY_STEP = 1 / 20;

/** A pixel of a picture, from its top left. */
export type Pixel = [number, number];
/** The map's square, `side` steps wide, in a picture: `scale` pixels a step, its top left at (`left`, `top`). */
export interface Fit { side: number; scale: number; left: number; top: number }

/** The map's square as large as it goes in a picture this wide and high, in its middle. null with no map to speak of
 *  (no side, or one that is no number) or no picture: nothing is mapped then. */
export function fitOf(side: number, width: number, height: number): Fit | null {
  if (!(side > 0 && width > 0 && height > 0) || ![side, width, height].every(Number.isFinite)) return null;
  const scale = Math.min(width, height) / side;
  return { side, scale, left: (width - side * scale) / 2, top: (height - side * scale) / 2 };
}

/** Where the game's (`x`, `z`) is in the picture. Not clamped: the camera may stand beside the map. */
export const toPixel = (f: Fit, x: number, z: number): Pixel => [f.left + x * f.scale, f.top + (f.side - z) * f.scale];

const within = (n: number, side: number) => Math.min(side, Math.max(0, n));
/** The game's x and z under a pixel of the picture; beside the map's square, the nearest point of its edge. */
export const toWorld = (f: Fit, px: number, py: number): [number, number] => [within((px - f.left) / f.scale, f.side), within(f.side - (py - f.top) / f.scale, f.side)];

/** Each arrow key's way on the map: east and north count up. */
const WAYS: Record<string, readonly [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
/** Where the camera looks after `key`, from looking at `at`: a step that way, kept on the map. null for any other key,
 *  or with no map. */
export function stepped(side: number, at: { x: number; z: number }, key: string): [number, number] | null {
  const way = Object.hasOwn(WAYS, key) ? WAYS[key] : undefined;
  if (!way || !(side > 0) || !Number.isFinite(side)) return null;
  return [within(at.x + way[0] * side * KEY_STEP, side), within(at.z + way[1] * side * KEY_STEP, side)];
}

/** The wedge of what the camera sees: its point where the camera stands (`from`), its far side through what it looks
 *  at (`to`), half as wide there as `spread` (the tangent of half the view's angle) times its length. A camera looking
 *  straight down stands over what it looks at: the wedge is that one point then. */
export function wedgeOf(from: Pixel, to: Pixel, spread: number): [Pixel, Pixel, Pixel] {
  const ax = -(to[1] - from[1]) * spread, ay = (to[0] - from[0]) * spread;
  return [from, [to[0] + ax, to[1] + ay], [to[0] - ax, to[1] - ay]];
}
