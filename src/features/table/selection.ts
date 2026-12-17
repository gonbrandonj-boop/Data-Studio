// Grid selection model. Pure: no imports, no React.

export type Cell = { row: number; col: number };
export type Range = { top: number; left: number; rows: number; cols: number };
export type Bounds = { rows: number; cols: number };
export type Selection = { anchor: Cell; active: Cell; extra: Range[]; mode: "cells" | "rows" | "cols" | "all" };

// Ranges from rows/cols/all selections have rows or cols = Infinity (full extent); blockOf clamps them.
function raw(sel: Selection): Range {
  const lo = (a: number, b: number) => Math.min(a, b);
  const n = (a: number, b: number) => Math.abs(a - b) + 1;
  const { anchor: a, active: c } = sel;
  if (sel.mode === "rows") return { top: lo(a.row, c.row), left: 0, rows: n(a.row, c.row), cols: Infinity };
  if (sel.mode === "cols") return { top: 0, left: lo(a.col, c.col), rows: Infinity, cols: n(a.col, c.col) };
  if (sel.mode === "all") return { top: 0, left: 0, rows: Infinity, cols: Infinity };
  return { top: lo(a.row, c.row), left: lo(a.col, c.col), rows: n(a.row, c.row), cols: n(a.col, c.col) };
}

function clampTo(r: Range, bounds: Bounds): Range {
  return {
    top: r.top,
    left: r.left,
    rows: Math.max(0, Math.min(r.rows, bounds.rows - r.top)),
    cols: Math.max(0, Math.min(r.cols, bounds.cols - r.left)),
  };
}

export function select(cell: Cell): Selection {
  return { anchor: cell, active: cell, extra: [], mode: "cells" };
}

export function extend(sel: Selection, cell: Cell): Selection {
  const mode = sel.mode === "rows" || sel.mode === "cols" ? sel.mode : "cells";
  return { ...sel, active: cell, mode };
}

export function move(sel: Selection, dRow: number, dCol: number, bounds: Bounds, grow: boolean): Selection {
  const next: Cell = {
    row: Math.max(0, Math.min(bounds.rows - 1, sel.active.row + dRow)),
    col: Math.max(0, Math.min(bounds.cols - 1, sel.active.col + dCol)),
  };
  return grow ? { ...sel, active: next } : select(next);
}

export function selectRows(from: number, to: number): Selection {
  return { anchor: { row: from, col: 0 }, active: { row: to, col: 0 }, extra: [], mode: "rows" };
}

export function selectCols(from: number, to: number): Selection {
  return { anchor: { row: 0, col: from }, active: { row: 0, col: to }, extra: [], mode: "cols" };
}

export function selectAll(): Selection {
  return { anchor: { row: 0, col: 0 }, active: { row: 0, col: 0 }, extra: [], mode: "all" };
}

/** Ctrl+click: keeps the current block and starts a new single-cell block at `cell`. */
export function addRange(sel: Selection, cell: Cell): Selection {
  return { ...select(cell), extra: [...sel.extra, raw(sel)] };
}

export function blockOf(sel: Selection, bounds: Bounds): Range {
  return clampTo(raw(sel), bounds);
}

export function contains(sel: Selection, cell: Cell, bounds: Bounds): boolean {
  return [blockOf(sel, bounds), ...sel.extra.map((r) => clampTo(r, bounds))].some(
    (r) => cell.row >= r.top && cell.row < r.top + r.rows && cell.col >= r.left && cell.col < r.left + r.cols,
  );
}

/** True when the selection is one block (a lone cell, a dragged block, whole rows or columns), no Ctrl+click extras. */
export function isSingle(sel: Selection): boolean {
  return sel.extra.length === 0;
}

/** Why copy/paste/clear cannot act on `sel`, or null when it is one block. */
export function oneBlockProblem(sel: Selection | null, what: "copy" | "clear"): string | null {
  if (!sel) return "Select a block first";
  if (isSingle(sel)) return null;
  return what === "copy" ? "Copy and paste need one block" : "Clearing needs one block";
}

/** True when `row` is in any selected block. No allocation: the per-row highlight check for huge selections. */
export function hasRow(sel: Selection, row: number, bounds: Bounds): boolean {
  return [blockOf(sel, bounds), ...sel.extra.map((r) => clampTo(r, bounds))].some((r) => row >= r.top && row < r.top + r.rows);
}

/** How many distinct rows are selected, and the first and last, from the block extents (no per-row work). */
export function rowSpan(sel: Selection, bounds: Bounds): { count: number; min: number; max: number } {
  const blocks = [blockOf(sel, bounds), ...sel.extra.map((r) => clampTo(r, bounds))]
    .filter((r) => r.rows > 0)
    .map((r) => [r.top, r.top + r.rows] as const)
    .sort((a, b) => a[0] - b[0]);
  let count = 0;
  let end = -1;
  for (const [from, to] of blocks) {
    count += to - Math.max(from, end);
    end = Math.max(end, to);
  }
  return blocks.length ? { count, min: (blocks[0] as readonly [number, number])[0], max: end - 1 } : { count: 0, min: 0, max: -1 };
}

/** Every selected row once, as ascending, merged, non-empty runs (an `api.Span[]`). */
export function spansOf(sel: Selection, bounds: Bounds): { top: number; rows: number }[] {
  const runs = [blockOf(sel, bounds), ...sel.extra.map((r) => clampTo(r, bounds))]
    .filter((r) => r.rows > 0)
    .map((r) => ({ top: r.top, rows: r.rows }))
    .sort((a, b) => a.top - b.top);
  const out: { top: number; rows: number }[] = [];
  for (const r of runs) {
    const last = out[out.length - 1];
    if (last && r.top <= last.top + last.rows) last.rows = Math.max(last.rows, r.top + r.rows - last.top);
    else out.push(r);
  }
  return out;
}

export const MAX_RUNS = 500;

/** The position's index in the concatenated spans, -1 when outside. */
export function rankOf(spans: { top: number; rows: number }[], position: number): number {
  let before = 0;
  for (const s of spans) {
    if (position >= s.top && position < s.top + s.rows) return before + position - s.top;
    before += s.rows;
  }
  return -1;
}

/**
 * Follows the selected rows through an edit. `spans` = spansOf(sel, bounds) before it; `positions[k]` = the new
 * position of the row at rank k (null: it left the view). Cell and row selections only; "all" and "cols" are kept by the caller.
 */
export function remap(
  sel: Selection,
  bounds: Bounds,
  spans: { top: number; rows: number }[],
  positions: (number | null)[],
): Selection | null {
  const at = (row: number) => {
    const k = rankOf(spans, row);
    return k < 0 ? null : (positions[k] ?? null);
  };
  const blocks = [blockOf(sel, bounds), ...sel.extra.map((x) => clampTo(x, bounds))].map((r) => ({ r, left: r.left, cols: r.cols }));
  let items: { top: number; rows: number; left: number; cols: number }[] = [];
  for (const { r, left, cols } of blocks) {
    const moved = new Set<number>();
    for (let i = r.top; i < r.top + r.rows; i++) {
      const p = at(i);
      if (p !== null) moved.add(p);
    }
    let last: { top: number; rows: number; left: number; cols: number } | null = null;
    for (const p of [...moved].sort((x, y) => x - y)) {
      if (last && p === last.top + last.rows) last.rows++;
      else items.push((last = { top: p, rows: 1, left, cols }));
    }
  }
  if (items.length === 0) return null;
  const active = at(sel.active.row);
  const main = items.find((m) => active !== null && active >= m.top && active < m.top + m.rows) ?? (items[0] as (typeof items)[0]);
  const colIn = (c: number) => Math.max(main.left, Math.min(c, main.left + main.cols - 1));
  if (items.length > MAX_RUNS) items = [main];
  // Anchor and active take main's edges in their old direction: their own rows may now sit inside it (rows that
  // reorder among themselves), and the block between them must still cover all of it.
  const down = sel.anchor.row <= sel.active.row;
  const top = main.top, bottom = main.top + main.rows - 1;
  return {
    anchor: { row: down ? top : bottom, col: colIn(sel.anchor.col) },
    active: { row: down ? bottom : top, col: colIn(sel.active.col) },
    extra: items.filter((m) => m !== main).map((m) => ({ top: m.top, left: m.left, rows: m.rows, cols: m.cols })),
    mode: sel.mode,
  };
}

/** "" when the row has no selected cell and is not the active row; otherwise a signature of its highlighted columns and
 *  active cell, equal exactly when the row looks the same (memoised rows compare it instead of the selection). */
export function rowSelection(sel: Selection | null, row: number, bounds: Bounds): string {
  if (!sel) return "";
  const runs = [blockOf(sel, bounds), ...sel.extra.map((r) => clampTo(r, bounds))]
    .filter((r) => row >= r.top && row < r.top + r.rows && r.cols > 0)
    .map((r) => `${r.left}:${r.cols}`);
  const active = sel.active.row === row ? `a${sel.active.col}` : "";
  return runs.length || active ? `${runs.join(",")}${active}` : "";
}
