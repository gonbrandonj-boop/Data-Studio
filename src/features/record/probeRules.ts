// The rules of the stage's three inspection tools (Direction D v31: the ruler, the surface probe, the detail lens):
// what is measured and where its number stands, which side a readout docks to, how its leader runs, when the lens
// steps aside. Nothing here touches the page: StageProbe.tsx draws with them.

type V3 = [number, number, number];
type XY = { x: number; y: number };

/** How far two points of the model are apart, in the model's own units, as the ruler says it. */
export const distanceOf = (a: V3, b: V3): number => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
export const measured = (a: V3, b: V3): string => `${distanceOf(a, b).toFixed(3)} u`;

/** What the ruler asks for with so many points picked; a press beside the model says so. */
export const rulerSays = (points: number, missed: boolean): string =>
  points >= 2 ? "Measured" : missed ? "Choose a point on the model" : points === 1 ? "Pick second point" : "Pick first point";

/** Where the ruler's number stands on a stage `w` by `h`: over the middle of the two points, 17 above it, and never
 *  nearer than 39 to a side or 17 to the top or bottom. */
export function labelAt(a: XY, b: XY, w: number, h: number): XY {
  const within = (v: number, least: number, most: number) => Math.min(Math.max(v, least), Math.max(least, most));
  return { x: within((a.x + b.x) / 2, 39, w - 39), y: within((a.y + b.y) / 2 - 17, 17, h - 17) };
}

/** The probe's readout stands at the side the picked point is not on. Where it stands already (`now`) it stays
 *  until the point is well past the middle: a point that a motion carries to and fro there moves no buttons from
 *  under the pointer. */
export const dockOf = (x: number, w: number, now?: "left" | "right"): "left" | "right" => (x > w * (now === "left" ? 0.43 : now === "right" ? 0.53 : 0.48) ? "left" : "right");

/** What the probe says while it waits: after a press beside the model, that a point of the model is wanted. */
export const probeWaits = (missed: boolean): string => (missed ? "Choose a point on the model" : "Pick a surface");

/** How wide the readout is on a stage `w` wide, and how far its outer edge is from the stage's: at the right it
 *  stands clear of the tool column. */
export const READOUT = { wide: 184, left: 12, right: 56, top: 52 } as const;
export const readoutWide = (w: number): number => Math.max(0, Math.min(READOUT.wide, w - 66));

/** The leader from a picked point to the readout: up or down to the readout's height half way across, then level
 *  to just inside the readout's edge. Null on a stage too narrow for one (the readout says it all). */
export function leaderOf(point: XY, w: number, h: number, dock: "left" | "right"): [XY, XY, XY] | null {
  if (!(w > 450)) return null;
  const y = h < 385 ? 112 : 138;
  const x = dock === "left" ? READOUT.left + readoutWide(w) - 4 : w - READOUT.right - readoutWide(w) + 4;
  return [point, { x: (point.x + x) / 2, y }, { x, y }];
}

/** How much larger the lens shows the picture, and what it opens with. */
export const LENS_FACTORS = [2, 4, 8] as const;
export type LensFactor = (typeof LENS_FACTORS)[number];
export const LENS_FIRST: LensFactor = 4;

/** The lens stands at the stage's upper left; with the point it looks at under it, it steps to the right. */
export const lensFlips = (point: XY, opticWide: number, opticHigh: number): boolean => point.x < opticWide + 28 && point.y < opticHigh + 126;

/** How high the lens's picture is on a stage `w` by `h`: 30 % of the width, from 100 to 285, and never more than the
 *  stage has under the lens's top (54) and its two bars (62), down to 47. */
export const opticHigh = (w: number, h: number): number => Math.round(Math.max(47, Math.min(Math.max(100, Math.min(0.3 * w, 285)), h - 54 - 62 - 8)));

/** Where the lens's pin is drawn for a point at `at`: never nearer than 8 to the stage's edge (the pin is 31 wide). */
export function pinAt(at: XY, w: number, h: number): XY {
  const edge = 8 + 15.5;
  const within = (v: number, most: number) => Math.min(Math.max(v, edge), Math.max(edge, most - edge));
  return { x: within(at.x, w), y: within(at.y, h) };
}

/** How far an arrow key moves a mark on the stage, in pixels right and down: one, or ten with Shift. Null: not an
 *  arrow. */
export function arrowStep(key: string, shift: boolean): [number, number] | null {
  const by = shift ? 10 : 1;
  return key === "ArrowLeft" ? [-by, 0] : key === "ArrowRight" ? [by, 0] : key === "ArrowUp" ? [0, -by] : key === "ArrowDown" ? [0, by] : null;
}

/** The keyboard's aim mark, moved `step` from `from` (pixels from the stage's middle): never nearer than 8 to the
 *  edge of a stage `w` by `h`. */
export function aimMoved(from: readonly [number, number], step: readonly [number, number], w: number, h: number): [number, number] {
  const within = (v: number, side: number) => { const most = Math.max(0, side / 2 - 8); return Math.min(most, Math.max(-most, v)); };
  return [within(from[0] + step[0], w), within(from[1] + step[1], h)];
}

/** What a reading of the probe says to a screen reader. */
export const probeSays = (part: string, colour: string | null, triangle: number): string => `${part}: ${colour ? `texture colour ${colour}` : "no texture colour here"}, triangle ${triangle + 1}`;

/** The zoom a "frame this detail" brings the camera to: the zoom now times the lens's factor, up to the stage's nearest. */
export const framedZoom = (now: number, factor: number, nearest: number): number => Math.min(nearest, Math.max(1, now) * factor);
