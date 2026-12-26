// A row of the record view's list dragged with the pointer (Direction D v31, `main.jsx:135`, `studio10.jsx:37-44`,
// `studio12.jsx:21-25`): let go over the model it opens the two rows' models beside each other, over the band at the
// model's foot the Lineup, over Properties the two rows' values beside each other. This file is its rules. Pure: no
// React, no store, no calls.

/** How far the pointer moves from the press, in pixels, before the press is a drag or a selection by dragging. */
export const DECIDE = 6;
/** The band at the foot of the model's area that takes a row for the Lineup, in pixels (`studio10.jsx:40`). */
export const BAND = 85;

/** Where a dragged row can be let go. */
export type Zone = "compare" | "lineup" | "values";

/** What a move from the press is: null while it is still a press; "select" straight up or down the list, where a
 *  drag selects a run of rows as it always did; "drag" any other way, which is the way to the model and Properties. */
export function moveKind(dx: number, dy: number): "select" | "drag" | null {
  if (Math.hypot(dx, dy) < DECIDE) return null;
  return Math.abs(dy) > Math.abs(dx) * 1.5 ? "select" : "drag";
}

/** Which place the pointer is over. `target`: what the element under it is marked as (`data-row-drop`), `y` the
 *  pointer's height and `bottom` the lower edge of the model's area. The split is by height alone, as the
 *  reference's. Anywhere else a row dropped does nothing. */
export function zoneOf(target: string | undefined, y: number, bottom: number): Zone | null {
  if (target === "values") return "values";
  if (target !== "stage") return null;
  return y > bottom - BAND ? "lineup" : "compare";
}

/** Whether a press on the row at `position` may become a drag. The open row is never dragged (`draggable` is false
 *  for it in the reference): a drag from it selects. A press with Shift or Ctrl is a selection, a touch scrolls, and
 *  only the record view's list (`column`) has a model and Properties beside it to drop on. `loaded`: both rows are
 *  read, so both have a name to show. */
export function mayDrag(a: { column: boolean; button: number; modified: boolean; touch: boolean; position: number; open: number | undefined; loaded: boolean }): boolean {
  return a.column && a.button === 0 && !a.modified && !a.touch && a.open !== undefined && a.position !== a.open && a.loaded;
}

/** The words of the three places. */
export const compareSays = (open: string, row: string): string => `Compare ${open} with ${row}`;
export const LINEUP_SAYS = "Add both to Lineup";
export const VALUES_TITLE = "Compare values";
export const VALUES_NOTE = "Review before editing";
/** In place of the note, over a table that cannot be changed. */
export const VALUES_READ_ONLY = "This table is read only";

/** What letting go will do, said to a screen reader and under the pointer. */
export function dropSays(zone: Zone | null, open: string, row: string): string {
  if (zone === "compare") return `${compareSays(open, row)}: their models side by side`;
  if (zone === "lineup") return `${LINEUP_SAYS}: ${open} and ${row} with the rows next to them`;
  if (zone === "values") return `${VALUES_TITLE}: use values of ${row} in ${open}`;
  return `Drop ${row} on the model or on Properties`;
}
