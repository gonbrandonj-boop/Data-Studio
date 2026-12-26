import type { ColumnView } from "../../lib/api";

export type Density = "compact" | "comfortable" | "spacious";
/** Row heights in px. */
// A table is read by the screenful (docs/REDESIGN.md, B4). The middle step and the tight one are Direction D v31's
// grid rows as measured, 33 and 25; every view kept at "comfortable" moves with them. The design's roomy grid is 33
// as well, which would make that step do nothing here, so 40 stays as "spacious" (a ruling, docs/REDESIGN.md §0).
export const DENSITY: Record<Density, number> = { compact: 25, comfortable: 33, spacious: 40 };

/** Rows a PageUp/PageDown moves: a screen less one row, at least one. */
export const pageRows = (clientHeight: number, rowHeight: number): number => Math.max(1, Math.floor(clientHeight / rowHeight) - 1);

// ---- Column layout. Keys are schema column names; a layout lists only what differs from the schema's order. ----
export type ColumnLayout = { order: string[]; hidden: string[]; widths: Record<string, number>; pinned: string[] };
export const EMPTY_COLUMNS: ColumnLayout = { order: [], hidden: [], widths: {}, pinned: [] };
/** The row header's (number, and name where rows have one) width in `widths`: no column of a table is named so. */
export const ROW_HEAD = "#";
const MIN_WIDTH = 48,
  MAX_WIDTH = 800;

/** The layout's known keys once, then the keys it does not list, in schema order. */
export function fullOrder(keys: string[], layout: ColumnLayout): string[] {
  const known = new Set(keys);
  const out = [...new Set(layout.order)].filter((k) => known.has(k));
  const seen = new Set(out);
  return out.concat(keys.filter((k) => !seen.has(k)));
}

/** Schema indexes of the shown columns: pinned ones first, hidden ones dropped. */
export function displayOrder(keys: string[], layout: ColumnLayout): number[] {
  const at = new Map(keys.map((k, i) => [k, i]));
  const shown = fullOrder(keys, layout).filter((k) => !layout.hidden.includes(k));
  const pin = (k: string) => layout.pinned.includes(k);
  return [...shown.filter(pin), ...shown.filter((k) => !pin(k))].map((k) => at.get(k) as number);
}

export function moveColumn(layout: ColumnLayout, keys: string[], key: string, to: number): ColumnLayout {
  const rest = fullOrder(keys, layout).filter((k) => k !== key);
  if (rest.length === keys.length) return layout; // not a column
  rest.splice(Math.max(0, Math.min(to, rest.length)), 0, key);
  return { ...layout, order: rest };
}

/** `key`'s header dropped on `over`'s: it takes that place. Pinned columns stay with pinned ones, the others with the others. */
export const dropColumn = (layout: ColumnLayout, keys: string[], key: string, over: string): ColumnLayout =>
  key === over || !keys.includes(over) || layout.pinned.includes(key) !== layout.pinned.includes(over) ? layout : moveColumn(layout, keys, key, fullOrder(keys, layout).indexOf(over));
/** Whether a pressed header has moved far enough across to be dragged; less is a click, which sorts. */
export const isDrag = (dx: number): boolean => Math.abs(dx) >= 5;
const EDGE = 40;
/** How far a table whose columns scroll between `left` and `right` goes at each tick while a header is held at `x`: from
 *  [`EDGE`] px inside an edge, and faster the nearer to it. */
export const edgeScroll = (x: number, left: number, right: number): number => {
  const speed = (into: number) => Math.ceil(Math.max(0, Math.min(into, EDGE)) / 3);
  return speed(x - right + EDGE) - speed(left + EDGE - x);
};

const withHidden = (layout: ColumnLayout, keys: string[], group: string[], hide: boolean): ColumnLayout => {
  const hidden = hide ? [...new Set([...layout.hidden, ...group])] : layout.hidden.filter((k) => !group.includes(k));
  return keys.some((k) => !hidden.includes(k)) ? { ...layout, hidden } : layout; // the last visible column stays
};
export const setHidden = (layout: ColumnLayout, keys: string[], key: string, hidden: boolean) => withHidden(layout, keys, [key], hidden);
export const setGroupVisible = (layout: ColumnLayout, keys: string[], group: string[], visible: boolean) => withHidden(layout, keys, group, !visible);
export const groupVisible = (layout: ColumnLayout, group: string[]): boolean => group.every((k) => !layout.hidden.includes(k));

export const setWidth = (layout: ColumnLayout, key: string, px: number): ColumnLayout => ({
  ...layout,
  widths: { ...layout.widths, [key]: Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.round(px))) },
});
export const setPinned = (layout: ColumnLayout, key: string, pinned: boolean): ColumnLayout => ({
  ...layout,
  pinned: pinned ? [...new Set([...layout.pinned, key])] : layout.pinned.filter((k) => k !== key),
});

export type Offsets = { left: number[]; pinnedWidth: number; total: number };
/** x of each display column after the row-number column. */
export function columnOffsets(widths: number[], pinnedCount: number): Offsets {
  const left: number[] = [];
  let x = 0;
  for (const w of widths) {
    left.push(x);
    x += w;
  }
  return { left, pinnedWidth: widths.slice(0, pinnedCount).reduce((a, b) => a + b, 0), total: x };
}

/** The scroll that brings display column `c` into view beside the sticky columns; null when pinned or already in view. */
export function scrollLeftFor(c: number, o: Offsets, pinnedCount: number, scrollLeft: number, viewport: number, numberCol: number): number | null {
  if (c < pinnedCount || c >= o.left.length) return null;
  const start = numberCol + (o.left[c] as number);
  const end = o.left[c + 1] !== undefined ? numberCol + (o.left[c + 1] as number) : numberCol + o.total;
  const sticky = numberCol + o.pinnedWidth;
  if (start < scrollLeft + sticky) return start - sticky;
  if (end > scrollLeft + viewport) return end - viewport;
  return null;
}

/** The grid's `onwheel`: a plain wheel over its column titles (row 1) or its bottom scroll bar moves it across, as over a
 *  scroll bar in Windows' own lists, where WebView2 would move the rows. Elsewhere, and with Shift or a tilt wheel, the
 *  browser keeps the wheel; so does Ctrl or Alt (zoom), and at either end, where the rows move. */
export function wheelAcross(e: WheelEvent): void {
  const el = e.currentTarget as HTMLElement;
  if (e.shiftKey || e.ctrlKey || e.altKey || e.metaKey || e.deltaX || el.scrollWidth <= el.clientWidth) return;
  if (!(e.target as Element).closest('[aria-rowindex="1"]') && e.clientY < el.getBoundingClientRect().bottom - el.offsetHeight + el.clientHeight) return;
  const d = e.deltaMode ? e.deltaY * (e.deltaMode === 1 ? 40 : el.clientWidth) : e.deltaY;
  if (d < 0 ? el.scrollLeft <= 0 : el.scrollLeft + el.clientWidth >= el.scrollWidth - 1) return;
  e.preventDefault();
  el.scrollLeft += d;
}

/** What a header draws beside its title, past fitWidth's padding: the sort arrow and its number, always, and the note icon. */
export const headerRoom = (note: string): number => 19 + (note ? 13 : 0);

/** The widest text plus padding (and the room a label needs), rounded up and clamped. */
export const fitWidth = (textWidths: number[], extra: number): number =>
  Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.ceil(Math.max(0, ...textWidths) + 24 + extra)));

export type ColumnGroup = { id: string; name: string; keys: string[] };
const GROUPS: [string, string, (c: ColumnView) => boolean][] = [
  ["text", "Text", (c) => c.kind === "utf8" || c.kind === "codePage"],
  ["numbers", "Numbers", (c) => c.kind === "integer" || c.kind === "float"],
  ["flags", "Flags", (c) => c.kind === "bool"],
  ["numberLists", "Number lists", (c) => c.kind === "numbers"],
  ["nested", "Lists and records", (c) => c.kind === "list" || c.kind === "record" || c.kind === "struct"],
  ["unnamed", "Unnamed record values", (c) => !c.title && /^(record|word)_?[0-9a-f]{2}$/.test(c.key)],
];
/** An item's columns by what they are about; a column in none of them is under "Other". */
const ITEM_GROUPS: [string, string, string][] = [
  ["names", "Names and look", "type type_id item_id key name name_text description icon model stroke record18"],
  ["required", "Requirements", "required_level family jobs mode record16"],
  ["attack", "Combat", "attack attack_spread record2a attack_range defense resistance absorption element move_speed weapon_effect"],
  ["bonuses", "Stat bonuses", "restore str dex rec int wis luc set_id"],
  ["trade", "Price and trade", "record4c record50 stack_maximum record26 record5c record69"],
];
export function columnGroups(columns: ColumnView[]): ColumnGroup[] {
  const keys = columns.map((c) => c.key);
  // Item lists only: other lists have values inside a row (session/inside.rs), part of their own list.
  const item = columns.some((c) => c.partOf === "key" || c.partOf === "fixed_record") ? ITEM_GROUPS.map(([id, name, of]) => ({ id, name, keys: keys.filter((k) => of.split(" ").includes(k)) })) : null;
  const groups = item
    ? [...item, { id: "other", name: "Other", keys: keys.filter((k) => !item.some((g) => g.keys.includes(k))) }]
    : GROUPS.map(([id, name, test]) => ({ id, name, keys: columns.filter(test).map((c) => c.key) }));
  return groups.filter((g) => g.keys.length > 0);
}

/** A display change clears the selection only between two real column sets of the same view: the first `head` of a view
 *  (key null before it) must not wipe a selection the find-by-name focus has just made. */
export const shouldClearOnDisplay = (prev: { key: string | null; path: string }, next: { key: string | null; path: string }): boolean =>
  prev.key !== null && next.key !== null && prev.path === next.path && prev.key !== next.key;
