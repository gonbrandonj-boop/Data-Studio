// Where a press holds the selected shape of the 2D map (WorldMap2D `onMove`): a box, polygon or ring only by its edge,
// its corners or a small handle at its middle, so that a large selected zone or named box does not stand in the way: a
// press inside it elsewhere pans the view or selects what is under it. Pure, in screen pixels.

/** How near an edge, a corner or the middle handle a press has to be, in pixels. */
export const GRAB = 8;

type Pt = readonly [number, number];

const toSegment = (x: number, y: number, a: Pt, b: Pt): number => {
  const dx = b[0] - a[0], dy = b[1] - a[1], t = Math.max(0, Math.min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(x - a[0] - t * dx, y - a[1] - t * dy);
};

/** The middle handle of an outline: the mean of its corners. */
export function middleOf(pts: readonly Pt[]): [number, number] {
  const n = pts.length || 1;
  return [pts.reduce((s, p) => s + p[0], 0) / n, pts.reduce((s, p) => s + p[1], 0) / n];
}

/** Whether a press at (x, y) holds the closed outline `pts`: near its middle handle, or an edge (its corners with it). */
export function grabsOutline(pts: readonly Pt[], x: number, y: number, near = GRAB): boolean {
  if (!pts.length) return false;
  const [mx, my] = middleOf(pts);
  return Math.hypot(mx - x, my - y) <= near || pts.some((a, i) => toSegment(x, y, a, pts[(i + 1) % pts.length]!) <= near);
}

/** Whether a press at (x, y) holds a ring of radius `r` about (cx, cy): its middle or its line. */
export function grabsRing(cx: number, cy: number, r: number, x: number, y: number, near = GRAB): boolean {
  const d = Math.hypot(cx - x, cy - y);
  return d <= near || Math.abs(d - r) <= near;
}
