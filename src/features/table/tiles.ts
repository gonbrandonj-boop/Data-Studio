// Tile view geometry and moves. Pure: no imports, no React.

export const TILE_WIDTH = 216, TILE_HEIGHT = 72, TILE_GAP = 8;
/** The record view's list (Direction D v31's item document): one column 275 wide, a row 58 high, no gap. */
export const COLUMN_WIDTH = 275, COLUMN_ROW = 58;

/** Whole tiles that fit `width`, at least one. */
export const perRowFor = (width: number, tile: number, gap: number): number => Math.max(1, Math.floor((width + gap) / (tile + gap)));

/** Across by `dCol` tiles and down or up by `dRow` rows of tiles; both clamp to the list, a row move past the first or last row stays. */
export function tileMove(index: number, dRow: number, dCol: number, perRow: number, count: number): number {
  const lastRow = Math.floor((count - 1) / perRow);
  const row = Math.floor(index / perRow);
  const to = Math.max(0, Math.min(lastRow, row + dRow));
  const down = to === row ? index : Math.min(index + (to - row) * perRow, count - 1);
  return Math.max(0, Math.min(count - 1, down + dCol));
}

/** The first or last tile of the row (`rowOnly`) or of the list. */
export function tileEdge(index: number, edge: "first" | "last", rowOnly: boolean, perRow: number, count: number): number {
  if (!rowOnly) return edge === "first" ? 0 : count - 1;
  const start = Math.floor(index / perRow) * perRow;
  return edge === "first" ? start : Math.min(start + perRow - 1, count - 1);
}
