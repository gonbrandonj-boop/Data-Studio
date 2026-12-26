// Items beside each other (CompareItems.tsx): one row a field of their forms, one cell an item. The form changes with the
// kind of item: a field only one kind has is a row of its own, empty for the others. Nothing is called better or worse:
// a number shows how far it is from the first item's. Pure: no React.

import type { Step } from "../../lib/api";
import { checkField, nameShown, otherCopy, placesOf, readField, storedField, writeField, type Field, type Get, type Group, type Write } from "./form.ts";
import { COLORS } from "./goods.ts";
import { typeWords } from "./item.ts";
import type { OwnNames } from "../table/ownShown.ts";

/** An item: its form (`rowGroups`), its values, and the name of what a value points at. */
export interface Compared {
  groups: Group[];
  get: Get;
  nameOf: (path: Step[]) => string | undefined;
  /** For taking a value into this item (`takeValue`): the type of the value at a path, and whether the table lets no one
   *  change it (a part of the row's identity, a column that is read only). */
  typeOf?: (path: Step[]) => string | undefined;
  fixed?: (path: Step[]) => boolean;
  /** It holds only some of the values (the database's row): one it lacks is no difference. */
  partial?: boolean;
}
/** `raw`: the value as it is stored; `name`: what the number means; `also`: another number the item's other copy of the
 *  field holds; `delta`: how far from the first item's. */
export interface CompareCell { raw: string; name?: string; also?: string; delta?: string }
export interface CompareRow {
  id: string;
  group: string;
  label: string;
  unit?: string;
  hint?: string;
  control?: Field["control"];
  /** One an item; null: the item has no such field. */
  cells: (CompareCell | null)[];
  differs: boolean;
  /** Only where a source is `partial`: the cells that are empty because their source keeps no such value. */
  lacks?: boolean[];
}

/** Numbers that name something: how far apart two of them are says nothing. */
export const NAMES_A_THING = [
  "Model", "Icon", "Item set", "Drop group", "Skill it casts", "Model number", "Glow effect", "Rider bone", "Passenger bone", "Type byte", "Id byte",
  "Monster group", "Box contents", "Resurrection kind", "Cape cloth", "Seat row",
];
/** The same of a monster (clientCopies.ts `MONSTER_COPIES`). */
export const MONSTER_NAMES_A_THING = ["Skill of attack 1", "Skill of attack 2", "Skill of attack 3", "Quest item"];
export const FORM_ENDS = ["Other values", "Values"]; // columns no form names: what their numbers mean is not known

const WHOLE = /^-?\d+$/;
const delta = (first: string, here: string): string | undefined => {
  if (!WHOLE.test(first) || !WHOLE.test(here) || first === here) return undefined;
  const by = Number(here) - Number(first);
  return `${by > 0 ? "+" : "−"}${Math.abs(by).toLocaleString("en-US")}`;
};

type Draft = Omit<CompareRow, "cells" | "differs"> & { of: (Field[] | null)[]; counts: boolean };

/** The fields of every item, each once, in the order of the forms: one only a later item has goes after the one before it
 *  there. Flags of one set (the classes) are one row. Each as the row stores it (`storedField`: an item's attack and
 *  its spread, not its highest attack), so a value given to the first row writes its own places and no other value's:
 *  any of them can be ticked without the rest, and what is given is what the other row holds. */
function drafts(items: Compared[]): Draft[] {
  const rows: Draft[] = [];
  items.forEach((item, i) => {
    let last = -1;
    for (const g of item.groups) {
      let inGroup = false;
      for (const shown of g.fields) {
        const f = storedField(shown);
        const set = f.control === "flag" ? f.set : undefined;
        const id = set ? `set:${set}` : JSON.stringify([f.label, f.at[0]]);
        let at = rows.findIndex((r) => r.id === id);
        if (at < 0) {
          at = last + 1;
          // The first of a group goes after the whole group before it.
          if (!inGroup) while (last >= 0 && rows[at]?.group === rows[last]!.group) at++;
          rows.splice(at, 0, {
            id, group: inGroup ? rows[last]!.group : g.name, label: set ?? f.label, unit: f.unit, hint: set ? undefined : f.hint, control: f.control, of: items.map(() => null),
            counts: !f.options && !f.control && f.zero === undefined && !NAMES_A_THING.includes(f.label) && !MONSTER_NAMES_A_THING.includes(f.label) && !FORM_ENDS.includes(g.name),
          });
        }
        (rows[at]!.of[i] ??= []).push(f);
        last = at;
        inGroup = true;
      }
    }
  });
  return rows;
}

function cellOf(item: Compared, fields: Field[]): CompareCell | null {
  const f = fields[0]!;
  const raw = readField(f, item.get);
  if (raw === undefined) return null;
  if (f.control === "flag") {
    const on = (x: Field) => (readField(x, item.get) ?? "0") !== "0";
    if (!f.set) return { raw: on(f) ? "Yes" : "No" };
    const names = fields.filter(on).map((x) => x.label);
    return { raw: names.length === fields.length ? "All" : names.join(", ") || "None" };
  }
  const place = placesOf(f, item.get)[0]!;
  const name = f.control === "color" ? COLORS[Number(raw)] : (f.options?.find(([n]) => String(n) === raw)?.[1] ?? nameShown(f, raw, Array.isArray(place) ? item.nameOf(place) : undefined));
  const also = otherCopy(f, item.get);
  return { raw, ...(name && { name }), ...(also !== null && { also }) };
}

/** Whether two cells say the same. `named`: both sources name what a number means, so the names count too; the
 *  database's row names nothing. */
const sameCell = (a: CompareCell | null, b: CompareCell | null, named: boolean): boolean => a?.raw === b?.raw && a?.also === b?.also && (!named || a?.name === b?.name);

/** Whether cell `i` of a row that differs says another thing than the first: what the window marks. One its source
 *  keeps no value for is never marked. `partial`: the sources that hold only some of the values. */
export const differsFromFirst = (r: CompareRow, i: number, partial: readonly boolean[] = []): boolean =>
  r.differs && i > 0 && !r.lacks?.[i] && !r.lacks?.[0] && !sameCell(r.cells[i]!, r.cells[0]!, !partial[i] && !partial[0]);

export function compareRows(items: Compared[]): CompareRow[] {
  return drafts(items).flatMap(({ of, counts, ...row }): CompareRow[] => {
    const cells = of.map((fields, i) => fields && cellOf(items[i]!, fields));
    if (cells.every((c) => c === null)) return []; // an old episode's items keep no such value
    const first = cells[0];
    const lacks = cells.map((c, i) => c === null && !!items[i]!.partial);
    // What the others are held against: the first that could hold the value.
    const at = lacks.indexOf(false);
    const same = (c: CompareCell | null, i: number) => lacks[i] || at < 0 || sameCell(c, cells[at]!, !items[i]!.partial && !items[at]!.partial);
    return [{
      ...row,
      cells: cells.map((c, i) => {
        const by = counts && i > 0 && c && first ? delta(first.raw, c.raw) : undefined;
        return c && by ? { ...c, delta: by } : c;
      }),
      differs: !cells.every(same),
      ...(lacks.some(Boolean) && { lacks }),
    }];
  });
}

/** The form's fields that say which item a row is: never taken from another item. */
const IDENTITY = ["Type byte", "Id byte"];

/** What giving the first item the value item `from` shows in the row `id` writes: every place of the field, as the form
 *  writes it. Else why nothing is taken: the row is one only one of them has, it says which item it is, the table does
 *  not let it be changed, the first item's own type cannot hold the number, or it holds that value already. One flag of
 *  a set the other item lacks stays as it is. */
export function takeValue(items: Compared[], id: string, from: number, noun = "item"): { writes: Write[]; label: string } | { why: string } {
  const row = drafts(items).find((r) => r.id === id);
  const first = items[0], other = items[from];
  if (!row || !first || !other || from < 1) return { why: "there is no such value here" };
  const mine = row.of[0], theirs = row.of[from];
  if (!mine) return { why: `the first ${noun} has no ${row.label}` };
  if (!theirs) return { why: `that ${noun} has no ${row.label}` };
  const writes: Write[] = [];
  for (const f of mine) {
    const places = placesOf(f, first.get);
    if (IDENTITY.includes(f.label) || places.some((p) => Array.isArray(p) && p.length === 1 && p[0] === "key")) return { why: `${row.label} says which ${noun} it is` };
    if (places.some((p) => Array.isArray(p) && first.fixed?.(p))) return { why: `${row.label} cannot be changed in this table` };
    const same = mine.length === 1 ? theirs[0] : theirs.find((x) => x.label === f.label);
    const text = same && readField(same, other.get);
    if (text === undefined) {
      if (mine.length === 1) return { why: `that ${noun} has no ${row.label}` };
      continue;
    }
    if (text === readField(f, first.get) && otherCopy(f, first.get) === null) continue;
    const bad = checkField(f, first.get, text, first.typeOf ?? (() => undefined));
    if (bad) return { why: `${f.label}: ${text} ${bad}` };
    writes.push(...writeField(f, first.get, text));
  }
  return writes.length ? { writes, label: row.label } : { why: `the first ${noun} already holds that ${row.label}` };
}

/** A value of a row that `takeMany` can give the first row: what it holds now, what it would hold, and what is written. */
export interface Given { id: string; group: string; label: string; now: string; then: string; writes: Write[] }
/** What giving the first row every value that row `from` holds another one of would do: each value that can be given
 *  (`takeValue`), in the order of the form, and each that cannot with why. A value the first row holds already, or one
 *  the other has none of, is in neither. Nothing is written here: the window shows it to be ticked first. */
export function takeMany(items: Compared[], from: number, noun = "item"): { can: Given[]; cannot: { label: string; why: string }[] } {
  const partial = items.map((c) => !!c.partial);
  const can: Given[] = [], cannot: { label: string; why: string }[] = [];
  for (const r of compareRows(items)) {
    if (!differsFromFirst(r, from, partial) || !r.cells[0] || !r.cells[from]) continue;
    const got = takeValue(items, r.id, from, noun);
    if ("why" in got) cannot.push({ label: r.label, why: got.why });
    else can.push({ id: r.id, group: r.group, label: r.label, now: cellWords(r.cells[0]), then: cellWords(r.cells[from]), writes: got.writes });
  }
  return { can, cannot };
}

/** The rows a copy to the other faction's item leaves as they are: who may use it. */
export const FACTION_ROWS = ["Faction"];

/** An item by its type and id: "Sword, type 93, ID 7". */
export function itemNumber(key: number, own?: OwnNames): string {
  const kind = typeWords(key >> 8, own);
  return `${kind === "Item" ? "" : `${kind}, `}type ${key >> 8}, ID ${key & 255}`;
}

export const NOTHING = "–";
/** A cell as one text: "Elf (1)", "120". */
export const cellWords = (c: CompareCell | null): string =>
  !c ? NOTHING : `${c.name ? `${c.name} (${c.raw})` : c.raw}${c.also === undefined ? "" : `, and ${c.also} in its other copy`}`;

/** A spreadsheet's way to keep a tab, a line break or a quote inside one cell. Text it would run as a formula gets a "'". */
const forSheet = (said: string): string => {
  const text = /^[=+\-@]/.test(said) && !/^-?\d+(\.\d+)?$/.test(said) ? `'${said}` : said;
  return /[\t\r\n]|^"/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
};
/** The rows for a spreadsheet, tab separated: numbers alone, so they can be counted with. */
export const asText = (heads: { name: string; number: string }[], rows: CompareRow[], numbers = "Type and ID"): string =>
  [
    ["Group", "Field", ...heads.map((h) => h.name)],
    ["", numbers, ...heads.map((h) => h.number)],
    ...rows.map((r) => [r.group, r.unit ? `${r.label} (${r.unit})` : r.label, ...r.cells.map((c) => (c && !c.name && c.also === undefined ? c.raw : c ? cellWords(c) : ""))]),
  ].map((line) => line.map(forSheet).join("\t")).join("\r\n");
