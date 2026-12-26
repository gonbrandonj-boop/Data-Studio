// What a 3D view does when the graphics card takes its drawing away (a driver restart, too many views at once):
// it is made anew at once, unless that keeps happening, when it says so and waits to be asked.

export interface Remakes {
  /** How often the view was made anew since `since`. */
  count: number;
  /** When it last lost its drawing, in milliseconds. */
  since: number;
}

/** A view that lost its drawing is made anew at once this many times in a row. */
export const MOST_REMAKES = 3;
/** A view that kept its drawing for this long has its count forgotten. */
export const REMAKES_FORGOTTEN_MS = 10_000;

export const NO_REMAKES: Remakes = { count: 0, since: 0 };

/** The drawing was lost at `now`: the count from here on, and whether the view is made anew at once. */
export function afterLoss(was: Remakes, now: number): { next: Remakes; anew: boolean } {
  const count = (now - was.since > REMAKES_FORGOTTEN_MS ? 0 : was.count) + 1;
  return { next: { count, since: now }, anew: count <= MOST_REMAKES };
}
