// The distances of a path of points on a map, in the game's steps (x east, y up, z north), and the words they are said
// with. Pure: nothing here knows the map, and nothing is written anywhere.

export interface Point { x: number; y: number; z: number }
/** `straight`: through the air. `flat`: over the map, x and z only. `rise`: how much higher the far end is; lower is
 *  negative. */
export interface Span { straight: number; flat: number; rise: number }

/** A hundredth of a step: finer than a click on the ground is. */
const DECIMALS = 2;

/** Whether it is a place at all: no NaN, nothing infinite. */
export const isPlace = (p: Point): boolean => Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z);

/** The path with `p` at its end. Refused, so the path as it was and the same list: a point that is no place, and one
 *  where the last point is already (the second click of a double click), which would measure nothing. */
export function added(path: readonly Point[], p: Point): readonly Point[] {
  const last = path[path.length - 1];
  if (!isPlace(p) || (last && last.x === p.x && last.y === p.y && last.z === p.z)) return path;
  return [...path, { x: p.x, y: p.y, z: p.z }];
}

/** From one point to another; null when either is no place, or they are too far apart to count. */
export function spanOf(from: Point, to: Point): Span | null {
  if (!isPlace(from) || !isPlace(to)) return null;
  const flat = Math.hypot(to.x - from.x, to.z - from.z), rise = to.y - from.y, straight = Math.hypot(flat, rise);
  return Number.isFinite(straight) ? { straight, flat, rise } : null;
}

/** Each piece of the path, and the whole: its lengths summed, and the last point's height over the first's. No point
 *  or one has no pieces and a whole of nothing. null when a point is no place. */
export function measured(path: readonly Point[]): { spans: Span[]; total: Span } | null {
  if (!path.every(isPlace)) return null;
  const spans: Span[] = [];
  for (let i = 1; i < path.length; i++) {
    const span = spanOf(path[i - 1]!, path[i]!);
    if (!span) return null;
    spans.push(span);
  }
  const sum = (of: (s: Span) => number) => spans.reduce((n, s) => n + of(s), 0);
  const total = { straight: sum((s) => s.straight), flat: sum((s) => s.flat), rise: path.length > 1 ? path[path.length - 1]!.y - path[0]!.y : 0 };
  return Number.isFinite(total.straight) ? { spans, total } : null;
}

/** A length or a coordinate in steps: "12.50". What is no number: "?". */
export function stepsWords(n: number): string {
  if (!Number.isFinite(n)) return "?";
  const words = n.toFixed(DECIMALS);
  return Number(words) === 0 ? (0).toFixed(DECIMALS) : words; // never "-0.00"
}

/** A height difference with its sign: "+3.20", "-1.05", "0.00". */
export const riseWords = (n: number): string => (Number(stepsWords(n)) > 0 ? `+${stepsWords(n)}` : stepsWords(n));

/** A place: "x 12.50, y 3.00, z 880.25". */
export const placeWords = (p: Point): string => `x ${stepsWords(p.x)}, y ${stepsWords(p.y)}, z ${stepsWords(p.z)}`;

/** What Copy puts on the clipboard: the whole path's distances and its two ends. null: fewer than two points, or a
 *  point that is no place, so there is nothing to say. */
export function copyWords(path: readonly Point[]): string | null {
  const whole = path.length > 1 ? measured(path) : null;
  if (!whole) return null;
  const pieces = whole.spans.length;
  return [
    `Measured path: ${path.length} points, ${pieces} segment${pieces === 1 ? "" : "s"}, in the game's steps`,
    `Straight: ${stepsWords(whole.total.straight)}`,
    `Over the map: ${stepsWords(whole.total.flat)}`,
    `Height difference: ${riseWords(whole.total.rise)}`,
    `From: ${placeWords(path[0]!)}`,
    `To: ${placeWords(path[path.length - 1]!)}`,
  ].join("\n");
}
