// One faction's kill status over the other (CopyFaction.tsx): what differs, as fields of this faction's record with
// the other's values. Pure: no React.

import type { CellView, GridView } from "../../lib/api";
import { plainField, readField, within, type Field, type Get } from "./form.ts";
import { formOf } from "./forms.ts";

/** Light's record is the first (country 0), Fury's the second. */
export const SIDES = ["Light", "Fury"];

/** They say where a level is, not what it gives (the game finds a level by its place). */
const PLACE = ["slot", "index"];

interface Difference {
  /** From 1. */
  level: number;
  field: Field;
  now: string;
  next: string;
}

/** The fields of a level, each number of a list one of its own. */
function fieldsOf(view: GridView, cells: CellView[]): Field[] {
  const named = formOf(view.typeName, () => undefined).flatMap((g) => g.fields);
  const of = (key: string, i?: number) => named.find((f) => JSON.stringify(f.at[0]) === JSON.stringify(i === undefined ? [key] : [key, i]));
  return view.columns.flatMap((c, at): Field[] => {
    if (PLACE.includes(c.key)) return [];
    if (c.kind !== "numbers") return [of(c.key) ?? plainField(c)];
    const count = cells[at]!.text.split(" ").filter(Boolean).length;
    return Array.from({ length: count }, (_, i) => of(c.key, i) ?? { label: `${plainField(c).label} ${i}`, at: [[c.key, i]] });
  });
}

/** Every value of this faction's `levels` (`get` reads its record, the draft in it) that the `other`'s has otherwise. */
export function differences(levels: GridView, other: GridView, get: Get): { changes: Difference[] } | { why: string } {
  if (levels.count !== other.count) return { why: `The factions have ${levels.count} and ${other.count} levels: make both as many first` };
  if (levels.rows.length < levels.count || other.rows.length < other.count) return { why: `Only the first ${levels.rows.length} of ${levels.count} levels are read here: too many to copy` };
  let short: number | null = null; // a level without one of the other's values
  const changes = levels.rows.flatMap((row, i): Difference[] => {
    const theirs = other.rows[i]!.cells;
    return fieldsOf(other, theirs).flatMap((f): Difference[] => {
      const field = within(["levels", row.step], f);
      const now = readField(field, get);
      const next = readField(f, ([key, n]) => {
        const text = theirs[other.columns.findIndex((c) => c.key === key)]?.text;
        return n === undefined ? text : text?.split(" ")[n as number];
      });
      if (now === undefined || next === undefined) return ((short ??= i + 1), []);
      return now === next ? [] : [{ level: i + 1, field, now, next }];
    });
  });
  return short === null ? { changes } : { why: `Row ${short} does not hold the same values in both factions: nothing can be copied` };
}
