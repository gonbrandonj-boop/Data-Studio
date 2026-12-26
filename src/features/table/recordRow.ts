// What a row says of itself in the record view's list and over its stage (Direction D v31's item document: "1001 ·
// Sword" under the name, "Lv 70" at the right): its own number, its kind in words, its level. Each is read from the
// list's own columns by their names; a list without such a column says nothing in that place. Pure.

import type { ColumnView, RowView } from "../../lib/api";

/** Where a list keeps a row's own number, its kind and its level: column places, or -1. */
export interface FactColumns { id: number; kind: number; level: number }
export interface RowFacts { id: string | null; kind: string | null; level: string | null }

const titleOf = (c: ColumnView) => c.title ?? c.key;

/** The column a row's own number stands in: "Item ID", "Mob ID", "NPC ID", else the first "… ID" that is not a
 *  kind's ("Type ID" is a part of an item's key, not the item's number). */
function idColumn(columns: ColumnView[]): number {
  const own = columns.findIndex((c) => /^(item|mob|monster|npc|quest|skill|product|set) id$/i.test(titleOf(c)));
  if (own >= 0) return own;
  return columns.findIndex((c) => /(^|[ _])id$/i.test(titleOf(c)) && !/^type[ _]id$/i.test(titleOf(c)));
}

export function factColumns(columns: ColumnView[]): FactColumns {
  return {
    id: idColumn(columns),
    // The kind is the list's first column when its numbers carry names (an item's Type).
    kind: columns.findIndex((c) => /^(type|kind|category)$/i.test(titleOf(c))),
    level: columns.findIndex((c) => /^(level|required level)$/i.test(titleOf(c))),
  };
}

export function rowFacts(r: RowView, at: FactColumns): RowFacts {
  const text = (i: number) => (i >= 0 && r.cells[i] && !r.cells[i]!.absent && r.cells[i]!.text !== "" ? r.cells[i]!.text : null);
  const kind = at.kind >= 0 ? r.cells[at.kind] : undefined;
  return { id: text(at.id), kind: kind?.label && kind.labelState !== "unresolved" && kind.labelState !== "sentinel" ? kind.label : null, level: text(at.level) };
}

/** The second line under a row's name: its number and its kind; the row's label where the list has neither. */
export function secondLine(r: RowView, f: RowFacts): string {
  const parts = [f.id, f.kind].filter((x): x is string => x !== null);
  return parts.length ? parts.join(" · ") : r.label;
}
