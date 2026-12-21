import type { IconCell } from "../../lib/api";

/** How many icons a sheet of `sheet` pixels holds down, `columns` across: an icon is as high as it is wide. The rows
 *  the client names (16) are so for the sheets 512 pixels high; Episode 4's are 128x256 with 8 rows of whole icons, and
 *  a sixteenth of one is half an icon (Rect::icon, region.rs). With no sheet read, or one that is not whole icons: the
 *  rows named. */
export function sheetRows(c: Pick<IconCell, "columns" | "rows">, sheet?: [number, number]): number {
  if (!sheet || c.columns <= 0) return c.rows;
  const [width, height] = sheet;
  const edge = width / c.columns;
  return Number.isInteger(edge) && edge > 0 && Number.isInteger(height / edge) ? height / edge : c.rows;
}

/** Whether the sheet holds the cell: a row may name an icon past its sheet's last one, which the sheet has no picture
 *  for. With no sheet read yet: taken to be held. */
export const inSheet = (c: IconCell, sheet?: [number, number]): boolean => c.column < c.columns && (!sheet || c.row < sheetRows(c, sheet));

/** The atlas scaled to `columns × size` by its rows `× size`, shifted so the cell fills a `size` box. `sheet`: the
 *  atlas's own width and height, which its rows are counted from. */
export function iconStyle(c: IconCell, size: number, sheet?: [number, number]): { backgroundSize: string; backgroundPosition: string } {
  return { backgroundSize: `${c.columns * size}px ${sheetRows(c, sheet) * size}px`, backgroundPosition: `${-c.column * size}px ${-c.row * size}px` };
}

/** The sprite edge for a row height (4 px above and below). */
export const iconSize = (rowHeight: number): number => Math.min(32, rowHeight - 8);

/** Who else shows an icon, in words: its picture is theirs too. */
export function usersOf(c: { users: string[]; moreUsers: number }): string {
  if (c.users.length === 0) return "No other row shows it.";
  const more = c.moreUsers > 0 ? ` and ${c.moreUsers} more` : "";
  return `Also shown by ${c.users.join(", ")}${more}: a new picture is theirs too.`;
}

/** The file name an icon saved as a PNG is offered: its sheet's name without the ending, and its value. */
export const exportName = (sheet: string, value: number): string => `icon-${sheet.replace(/\.[^.\\/]*$/, "").replace(/[^\w.-]+/g, "_")}-${value}.png`;
