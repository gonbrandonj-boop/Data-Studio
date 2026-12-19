// Items beside each other (CompareItems.tsx): one row a field of their forms, one cell an item. The form changes with the
// kind of item: a field only one kind has is a row of its own, empty for the others. Nothing is called better or worse:
// a number shows how far it is from the first item's. Pure: no React.

import type { Step } from "../../lib/api";
import { nameShown, otherCopy, placesOf, readField, type Field, type Get, type Group } from "./form.ts";
import { COLORS } from "./goods.ts";
import { typeWords } from "./item.ts";
import type { OwnNames } from "../table/ownShown.ts";

/** An item: its form (`rowGroups`), its values, and the name of what a value points at. */
export interface Compared {
  groups: Group[];
  get: Get;
  nameOf: (path: Step[]) => string | undefined;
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
}

/** Numbers that name something: how far apart two of them are says nothing. */
export const NAMES_A_THING = [
  "Model", "Icon", "Item set", "Drop group", "Skill it casts", "Model number", "Glow effect", "Rider bone", "Passenger bone", "Type byte", "Id byte",
  "Monster group", "Box contents", "Resurrection kind", "Cape cloth", "Seat row",
];
const FORM_ENDS = ["Other values", "Values"]; // columns no form names: what their numbers mean is not known

const WHOLE = /^-?\d+$/;
const delta = (first: string, here: string): string | undefined => {
  if (!WHOLE.test(first) || !WHOLE.test(here) || first === here) return undefined;
  const by = Number(here) - Number(first);
  return `${by > 0 ? "+" : "−"}${Math.abs(by).toLocaleString("en-US")}`;
};

type Draft = Omit<CompareRow, "cells" | "differs"> & { of: (Field[] | null)[]; counts: boolean };

/** The fields of every item, each once, in the order of the forms: one only a later item has goes after the one before it
 *  there. Flags of one set (the classes) are one row. */
function drafts(items: Compared[]): Draft[] {
  const rows: Draft[] = [];
  items.forEach((item, i) => {
    let last = -1;
    for (const g of item.groups) {
      let inGroup = false;
      for (const f of g.fields) {
        const set = f.control === "flag" ? f.set : undefined;
        const id = set ? `set:${set}` : JSON.stringify([f.label, f.at[0]]);
        let at = rows.findIndex((r) => r.id === id);
        if (at < 0) {
          at = last + 1;
          // The first of a group goes after the whole group before it.
          if (!inGroup) while (last >= 0 && rows[at]?.group === rows[last]!.group) at++;
          rows.splice(at, 0, {
            id, group: inGroup ? rows[last]!.group : g.name, label: set ?? f.label, unit: f.unit, hint: set ? undefined : f.hint, control: f.control, of: items.map(() => null),
            counts: !f.options && !f.control && f.zero === undefined && !NAMES_A_THING.includes(f.label) && !FORM_ENDS.includes(g.name),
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

export function compareRows(items: Compared[]): CompareRow[] {
  return drafts(items).flatMap(({ of, counts, ...row }): CompareRow[] => {
    const cells = of.map((fields, i) => fields && cellOf(items[i]!, fields));
    if (cells.every((c) => c === null)) return []; // an old episode's items keep no such value
    const first = cells[0];
    const same = (c: CompareCell | null) => c?.raw === first?.raw && c?.also === first?.also && c?.name === first?.name;
    return [{
      ...row,
      cells: cells.map((c, i) => {
        const by = counts && i > 0 && c && first ? delta(first.raw, c.raw) : undefined;
        return c && by ? { ...c, delta: by } : c;
      }),
      differs: !cells.every(same),
    }];
  });
}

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
export const asText = (heads: { name: string; number: string }[], rows: CompareRow[]): string =>
  [
    ["Group", "Field", ...heads.map((h) => h.name)],
    ["", "Type and ID", ...heads.map((h) => h.number)],
    ...rows.map((r) => [r.group, r.unit ? `${r.label} (${r.unit})` : r.label, ...r.cells.map((c) => (c && !c.name && c.also === undefined ? c.raw : c ? cellWords(c) : ""))]),
  ].map((line) => line.map(forSheet).join("\t")).join("\r\n");
