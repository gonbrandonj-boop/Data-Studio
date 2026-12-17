import type { IconCell } from "../../lib/api";

/** The atlas scaled to `columns × size` by `rows × size`, shifted so the cell fills a `size` box. */
export function iconStyle(c: IconCell, size: number): { backgroundSize: string; backgroundPosition: string } {
  return { backgroundSize: `${c.columns * size}px ${c.rows * size}px`, backgroundPosition: `${-c.column * size}px ${-c.row * size}px` };
}

/** The sprite edge for a row height (4 px above and below). */
export const iconSize = (rowHeight: number): number => Math.min(32, rowHeight - 8);
