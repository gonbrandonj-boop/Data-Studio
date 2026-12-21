// Whether a find reply still belongs to what the user sees: same table, path, filter, sort and selection object.
interface FindRequest {
  tableId: number;
  path: unknown[];
  filter: string;
  sort: unknown[];
  sel: unknown;
}

export function findStillValid(req: FindRequest, now: FindRequest): boolean {
  return (
    req.tableId === now.tableId &&
    req.filter === now.filter &&
    req.sel === now.sel &&
    JSON.stringify(req.path) === JSON.stringify(now.path) &&
    JSON.stringify(req.sort) === JSON.stringify(now.sort)
  );
}

/** What a row's position counts in. `text`: the filter box, also before it is applied; `count`: the list's rows, unfiltered. */
export interface PositionView {
  path: unknown[];
  text: string;
  filter: string;
  sort: unknown[];
  revision: number;
  count: number;
}

/** Where row `index` of the list stands in a view of `total` rows, of which `at` gives those read: null while none is,
 *  -1 when it is not among them. */
export function placeIn(at: (position: number) => { index: number } | undefined, index: number, total: number): number | null {
  if (!at(0)) return null;
  for (let i = 0; i < total; i++) {
    const r = at(i);
    if (!r) break;
    if (r.index === index) return i;
  }
  return -1;
}

/** A row to be selected by its position `row` in `of`: `total` rows are there now. In any other view it is another row. */
export function waitingRow(w: { row: number; of: PositionView }, now: PositionView, total: number): "show" | "wait" | "drop" {
  if (JSON.stringify(w.of) !== JSON.stringify(now)) return "drop";
  return w.row < total ? "show" : "wait";
}

/** The place among the columns shown (`display`: places in `columns`) of the field a row was asked for by; the first
 *  column when none was named or the grid does not show it. Names are compared in any case, as the identity field's. */
export function fieldColumn(columns: readonly { key: string }[], display: readonly number[], field: string | undefined): number {
  if (!field) return 0;
  const at = display.findIndex((c) => columns[c]?.key.toLowerCase() === field.toLowerCase());
  return Math.max(at, 0);
}
