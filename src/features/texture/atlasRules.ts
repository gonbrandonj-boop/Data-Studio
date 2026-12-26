// The cells of an icon sheet on the texture page (v31 TEX-007). The count across is the client's own rule for the
// sheet, told by the engine (`atlasColumns`, texture_part.rs); a cell is as high as it is wide (Rect::icon,
// region.rs), so the rows follow from the sheet's size. Pure, so Node tests it.
import { samePlace, type Sized } from "./baseRules.ts";

/** A sheet's cells: how many across and down, and a cell's side in pixels of the base level. */
export interface Grid { columns: number; rows: number; edge: number }

/** One cell, counted from zero: `index` runs along the rows, as the client counts an icon. */
export interface Cell { index: number; column: number; row: number }

/** A rectangle in pixels: x, y, width, height. */
export type Part = [number, number, number, number];

/** The sheet's cells, or null for a texture that is no icon sheet or whose size is not whole square icons. */
export function gridOf(columns: number | null | undefined, base: Sized): Grid | null {
  if (!columns || columns < 2) return null;
  const edge = base.width / columns;
  const rows = base.height / edge;
  return Number.isInteger(edge) && edge >= 1 && Number.isInteger(rows) && rows >= 1 ? { columns, rows, edge } : null;
}

/** The cell that holds the pixel (x, y) of a level: the pixel's own place in the base decides. */
export function cellAt(grid: Grid, base: Sized, level: Sized, x: number, y: number): Cell | null {
  const at = samePlace(level, x, y, base);
  const column = Math.floor(at.x / grid.edge), row = Math.floor(at.y / grid.edge);
  if (column < 0 || row < 0 || column >= grid.columns || row >= grid.rows) return null;
  return { index: row * grid.columns + column, column, row };
}

/** The cell's exact rectangle of the base level: its margins are part of it. */
export const baseRect = (grid: Grid, cell: Cell): Part => [cell.column * grid.edge, cell.row * grid.edge, grid.edge, grid.edge];

/** The cell's rectangle in a level, or null when that level holds no whole cells: a cell is less than a pixel
 *  there, or the level is not the sheet halved a whole number of times (a level of a 132-pixel sheet is rounded
 *  down, and its "cells" would hold their neighbours' pixels). */
export function levelRect(grid: Grid, level: Sized, cell: Cell): Part | null {
  const edge = level.width / grid.columns;
  if (!Number.isInteger(edge) || edge < 1 || level.height !== edge * grid.rows) return null;
  if (!Number.isInteger(Math.log2(grid.edge / edge))) return null;
  return [cell.column * edge, cell.row * edge, edge, edge];
}

/** Where the cell stands, counted from one as a person counts rows and columns. */
export const cellPlace = (cell: Cell): string => `Row ${cell.row + 1} · Column ${cell.column + 1}`;

/** The cell as a share of the picture (0 to 1 on each axis), to outline it at any zoom. */
export const cellShare = (grid: Grid, cell: Cell): { x: number; y: number; w: number; h: number } => ({
  x: cell.column / grid.columns,
  y: cell.row / grid.rows,
  w: 1 / grid.columns,
  h: 1 / grid.rows,
});

/** The file name a saved cell is offered: the sheet's name, the cell's index and the level when it is not the base. */
export function cellFile(title: string, cell: Cell, level: number): string {
  const sheet = (title.split(/[\\/]/).pop() ?? "sheet").replace(/\.[^.]+$/, "").replace(/[^\w.-]+/g, "_");
  return `${sheet}-cell${cell.index}${level > 0 ? `-mip${level}` : ""}.png`;
}

/** Why a cell cannot be saved from a level, or null when it can. */
export const noCellWhy = (grid: Grid, level: Sized): string | null =>
  levelRect(grid, level, { index: 0, column: 0, row: 0 }) ? null : `A level of ${level.width} × ${level.height} holds no whole cells of this sheet: choose a larger level.`;
