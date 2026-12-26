// The Properties panel as the row's own form: the groups the record editor has for the row's type (record/forms.ts: an
// item's name and look, who can use it, attack and defense...), each field with what the row holds for it, and the
// columns no shown field is stored in. A field the row has no place for is not shown, and neither is a list inside the
// row: its column stays among the columns, where a press goes into it. Pure: no React.

import type { ColumnView, GridView, Step } from "../../lib/api";
import { checkField, fieldMatches, normal, placesOf, readField, writeField, type Field, type Get, type Group, type Write } from "../record/form.ts";
import { formOf } from "../record/forms.ts";

/** How a field is edited here. `color`: one of the ten colours of a name; `rgb`: a colour by its number or by eye;
 *  `grade`: a number, with the items that have it; `model`: the catalog's picker (FormModel.tsx); `elsewhere`: a picture,
 *  picked in the icon picker. */
export type Control = "flag" | "choice" | "long" | "text" | "color" | "rgb" | "grade" | "model" | "elsewhere";
export type Item = { kind: "field"; field: Field; control: Control } | { kind: "flags"; set: string; fields: Field[] };
export interface ShownGroup {
  name: string;
  note?: string;
  folded: boolean;
  items: Item[];
  /** How many fields: the flags of a set count each. */
  count: number;
}

/** A quest's form is the record editor's own (QuestForm.tsx): its row is shown by its columns here. */
const OWN_FORM = ["Quest"];
const OWN_PICKER = ["model", "color", "grade", "rgb"] as const;
const ownPicker = (c: string | undefined): c is (typeof OWN_PICKER)[number] => (OWN_PICKER as readonly string[]).includes(c ?? "");

export const controlOf = (f: Field): Control =>
  f.control === "flag" ? "flag" : f.control === "long" ? "long" : f.control === "icon" ? "elsewhere" : ownPicker(f.control) ? f.control : f.options ? "choice" : "text";

/** A colour number as a colour well takes it: its low three bytes, also of a negative number; text that is no number is black. */
export const hexOf = (text: string): string => `#${((((Math.trunc(Number(text)) || 0) % 0x1000000) + 0x1000000) % 0x1000000).toString(16).padStart(6, "0")}`;

/** Whether rows of this type have a form here. */
export const hasForm = (typeName: string): boolean => !OWN_FORM.includes(typeName) && formOf(typeName, () => undefined).length > 0;

/** The byte lists inside a row the type's form reads (an item's 134-byte record): read beside the row. */
export function byteLists(typeName: string): string[] {
  if (OWN_FORM.includes(typeName)) return [];
  const names = formOf(typeName, () => undefined).flatMap((g) => g.fields.flatMap((f) => f.at.flatMap((p) => (Array.isArray(p) ? [] : [p.list]))));
  return [...new Set(names)];
}

const itemsOf = (fields: Field[]): Item[] =>
  fields.reduce<Item[]>((items, f) => {
    const last = items.at(-1);
    if (f.control === "flag" && f.set !== undefined) {
      if (last?.kind === "flags" && last.set === f.set) last.fields.push(f);
      else items.push({ kind: "flags", set: f.set, fields: [f] });
    } else items.push({ kind: "field", field: f, control: controlOf(f) });
    return items;
  }, []);

const shownOf = (g: Group, fields: Field[]): ShownGroup => ({ name: g.name, ...(g.note && { note: g.note }), folded: !!g.folded, items: itemsOf(fields), count: fields.length });

/** The form's groups with the fields this row has a place for; empty for a type without a form. */
export function formGroups(typeName: string, get: Get): { groups: ShownGroup[]; fields: Field[] } {
  if (OWN_FORM.includes(typeName)) return { groups: [], fields: [] };
  const kept = formOf(typeName, get).map((g) => [g, g.fields.filter((f) => f.control !== "list" && readField(f, get) !== undefined)] as const).filter(([, fields]) => fields.length > 0);
  return { groups: kept.map(([g, fields]) => shownOf(g, fields)), fields: kept.flatMap(([, fields]) => fields) };
}

/** A field among the others of its form: its set, its name and its first place. */
export const fieldId = (f: Field): string => `${f.set ?? ""}|${f.label}|${JSON.stringify(f.at[0])}`;

/** The fields whose value is not what the saved row holds, each with the saved value. A field one of the two rows has
 *  no place for is left out: there is nothing to set against it. */
export function savedDiffers(fields: readonly Field[], get: Get, saved: Get): Map<string, string> {
  const out = new Map<string, string>();
  for (const f of fields) {
    const now = readField(f, get), was = readField(f, saved);
    if (now !== undefined && was !== undefined && now !== was) out.set(fieldId(f), was);
  }
  return out;
}

/** The columns whose text is not the saved row's, by key, each with the saved text. `skip`: the columns a shown field
 *  is stored in (they are counted as fields). A column the saved row does not have is left out. */
export function savedColumns(columns: readonly Pick<ColumnView, "key" | "partOf">[], cells: readonly { text: string }[], savedColumns: readonly Pick<ColumnView, "key">[], saved: readonly { text: string }[], skip: (c: Pick<ColumnView, "key" | "partOf">) => boolean): Map<string, string> {
  const out = new Map<string, string>();
  columns.forEach((c, i) => {
    if (skip(c)) return;
    const j = savedColumns.findIndex((s) => s.key === c.key);
    const now = cells[i], was = saved[j];
    if (now && was && now.text !== was.text) out.set(c.key, was.text);
  });
  return out;
}

/** The groups with the named fields alone, each one to a line: what "Edits" leaves of the form. */
export function onlyFields(groups: ShownGroup[], ids: { has(id: string): boolean }): ShownGroup[] {
  return groups.flatMap((g) => {
    const fields = g.items.flatMap((i) => (i.kind === "flags" ? i.fields : [i.field])).filter((f) => ids.has(fieldId(f)));
    return fields.length ? [{ ...g, folded: false, items: itemsOf(fields), count: fields.length }] : [];
  });
}

/** A saved value in the words its field shows: a choice's name, Yes or No, else the text. */
export function savedWords(f: Field, control: Control | "flag", was: string): string {
  if (control === "flag") return was !== "0" ? "Yes" : "No";
  if (control === "choice") return choiceOptions(f, was).find(([n]) => String(n) === was)?.[1] ?? was;
  return was === "" ? "(empty)" : was;
}

/** The line under Properties while the row is not as its table was last saved (Direction D v31's record footer,
 *  studio15.jsx:45-53: where the change goes, and the step that takes it there). `count`: the row's fields that
 *  differ, or "new" for a row that has no saved values. `table`: the table's name; `file`: the file on the disk it is
 *  saved over, else null (it goes to its client's change list). `shown`: only the edited fields are shown now.
 *  Null while the row is as saved. The save is the table's own (FileHeader's): of every row, which `saveTitle` says. */
export interface RowFooterSaid { /** The left side's words; `lead` is their start, which a narrow panel shows alone. */ text: string; lead: string; title: string; /** A press on the left side does something (a row with no saved values has no fields to show alone). */ press: boolean; save: string; saveTitle: string; off: string | null }
/** The file of texts a table's format keeps beside it, which its save writes too (FileHeader's `also`). */
export const textsBeside = (format: string): string | null => /texts from (.+)$/.exec(format)?.[1] ?? null;
/** `also`: `textsBeside`; `half`: a server map's tab whose client half has edits, which the save keeps too (useSave `stage`). */
export function rowFooter(at: { count: number | "new"; table: string; file: string | null; shown: boolean; busy: boolean; also?: string | null; half?: boolean }): RowFooterSaid | null {
  if (at.count === 0 && !at.shown) return null;
  if (at.count === 0) return { text: "Properties", lead: "Properties", title: "Show every field again", press: true, save: at.file ? "Save file" : "Save to change list", saveTitle: "", off: "This row is as it was saved" }; // every field put back, the view still open
  const isNew = at.count === "new";
  const n = isNew ? 0 : (at.count as number);
  const these = n === 1 ? "this field" : `these ${n} fields`;
  // Everything the save writes is named, as the head's own hint names it.
  const goes = (at.file ? `over ${at.file}` : "in the client's change list") + (at.also ? ` and ${at.also}` : "");
  const lead = at.shown ? "Properties" : isNew ? "New row" : `${n} unsaved`;
  return {
    text: at.shown ? lead : `${lead} · ${at.table}`,
    lead,
    title: at.shown ? "Show every field again" : isNew ? `This row is not in ${at.table} as last saved: it was added or put back since` : `${n === 1 ? "1 field of this row is" : `${n} fields of this row are`} not in ${at.table} as last saved. Press to see only ${n === 1 ? "it" : "them"}, each with its saved value`,
    press: at.shown || !isNew,
    save: at.file ? "Save file" : "Save to change list",
    saveTitle: `Save the table ${goes}: ${isNew ? "this row" : these} and every other unsaved edit of ${at.table}${at.half ? ". The client's map edits of this tab are kept in the client's change list too" : ""} (Ctrl+S)`,
    off: at.busy ? "The table is busy: wait for it" : null,
  };
}

/** The groups a search leaves: a group whose name answers stays whole, another keeps the fields that answer. */
export function narrowed(groups: ShownGroup[], query: string): ShownGroup[] {
  const q = query.trim();
  if (!q) return groups;
  const fieldsOf = (g: ShownGroup) => g.items.flatMap((i) => (i.kind === "flags" ? i.fields : [i.field]));
  return groups.flatMap((g) => {
    if (g.name.toLowerCase().includes(q.toLowerCase())) return [{ ...g, folded: false }];
    const fields = fieldsOf(g).filter((f) => fieldMatches(f, q));
    return fields.length ? [{ ...g, folded: false, items: itemsOf(fields), count: fields.length }] : [];
  });
}

/** Whether a column is stored under a shown field: it is then not listed again among the columns. */
export function usedBy(fields: Field[], get: Get): (c: Pick<ColumnView, "key" | "partOf">) => boolean {
  const used = new Set(fields.flatMap((f) => placesOf(f, get).map((p) => String(Array.isArray(p) ? p[0] : p.list))));
  return (c) => used.has(c.key) || (!!c.partOf && used.has(c.partOf));
}

/** The columns left beside the form, by the panel's groups of columns: the row's identity stays a group of its own, the
 *  rest are one, named as the record editor names what its form leaves out. */
export function leftover(groups: { name: string; cols: number[] }[], columns: Pick<ColumnView, "key" | "partOf">[], used: (c: Pick<ColumnView, "key" | "partOf">) => boolean): { name: string; cols: number[] }[] {
  const free = groups.map((g) => ({ ...g, cols: g.cols.filter((i) => columns[i] !== undefined && !used(columns[i])) }));
  const rest = free.filter((g) => g.name !== "Identity").flatMap((g) => g.cols).sort((a, b) => a - b);
  return [...free.filter((g) => g.name === "Identity"), { name: "Other values", cols: rest }].filter((g) => g.cols.length > 0);
}

/** What a choice shows: the name of its number, or the number when the list has none for it. */
export const choiceOptions = (f: Field, value: string): (readonly [string, string])[] => {
  const all = (f.options ?? []).map(([n, name]) => [String(n), `${name}`] as const);
  return all.some(([n]) => n === value) ? all : [[value, value] as const, ...all];
};

/** How a group's fields stand in Properties (Direction D v31's paired numbers): one to a line, two short numbers
 *  beside each other, or up to three numbers under very short names ("STR", "DEX", "REC") on one line. */
export type Laid = { kind: "one"; at: number } | { kind: "pair"; at: [number, number] } | { kind: "three"; at: number[] };
/** The longest name a number has that stands beside another, and that three stand on a line under. */
export const PAIR_NAME = 12, THREE_NAME = 3;

/** The lines of a group. `short`: the item is a plain number that needs no line of its own (the caller knows its
 *  control and what is said under it). Only neighbours are put together, in their order: nothing moves. */
export function laidOut(items: readonly Item[], short: (item: Extract<Item, { kind: "field" }>) => boolean): Laid[] {
  const out: Laid[] = [];
  const name = (i: number): number => { const it = items[i]!; return it.kind === "field" && short(it) && it.field.label.length <= PAIR_NAME ? it.field.label.length : Infinity; };
  for (let i = 0; i < items.length; ) {
    // Three or more very short names in a row: lines of three.
    let tiny = i;
    while (tiny < items.length && name(tiny) <= THREE_NAME) tiny++;
    if (tiny - i >= 3) {
      for (; i < tiny; i += 3) out.push({ kind: "three", at: Array.from({ length: Math.min(3, tiny - i) }, (_, k) => i + k) });
      i = tiny;
    } else if (name(i) <= PAIR_NAME && i + 1 < items.length && name(i + 1) <= PAIR_NAME) {
      out.push({ kind: "pair", at: [i, i + 1] });
      i += 2;
    } else {
      out.push({ kind: "one", at: i });
      i += 1;
    }
  }
  return out;
}

/** Ctrl+Shift+F, by the key's place too (a layout whose F is another letter): Properties' field search. */
export const isFindKey = (e: { key: string; code: string; altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean; isComposing: boolean; repeat: boolean }): boolean =>
  e.ctrlKey && e.shiftKey && !e.altKey && !e.metaKey && !e.isComposing && !e.repeat && (e.key.toLowerCase() === "f" || e.code === "KeyF");

/** How many characters a changed number and its saved one may have together to stand in one box (Direction D v31's
 *  "19 → 20"): a box on a line of its own, one of a pair, one of three. */
const OLD_ROOM = { one: 16, pair: 5, cell: 0 } as const;
/** The saved number shown before a changed one inside its box, or null: both whole numbers, and room for both. A
 *  number that does not fit is never cut (half a number reads as another one): its name's dot and tip say it. */
export const oldShown = (was: string | undefined, value: string, how: keyof typeof OLD_ROOM): string | null =>
  was !== undefined && /^-?\d+$/.test(was) && /^-?\d+$/.test(value) && was.length + value.length <= OLD_ROOM[how] ? was : null;

/** A number's name dragged sideways moves the number (Direction D v31): `slack` points before it starts, one for each
 *  `step` points after, `coarse` at a time with Shift. */
export const SCRUB = { slack: 4, step: 4, coarse: 10 } as const;
/** The number a drag of `dx` points leaves of `base`: never under 0. */
export const scrubbed = (base: number, dx: number, coarse: boolean): number => Math.max(0, base + Math.trunc(dx / SCRUB.step) * (coarse ? SCRUB.coarse : 1));

/** A flag pressed: off when it is on; on is 1. */
export const flipped = (text: string): string => (text !== "0" ? "0" : "1");

/** What typing `text` into a field writes: every place of the field that does not hold it yet, or why it cannot be written. */
export function fieldEdits(f: Field, get: Get, text: string, type: (path: Step[]) => string | undefined): { why: string } | { edits: Write[]; value: string } {
  const why = checkField(f, get, text, type);
  if (why !== null) return { why };
  const place = placesOf(f, get)[0];
  const value = !place || f.range ? text : Array.isArray(place) ? normal(type(place), text) : normal("uint", text);
  return { edits: writeField(f, get, value).filter((w) => w.text !== get(w.path)), value };
}

/** The key under which the lists read beside a row are that row's: the table, the list, the row and the table's revision. */
export const readKey = (tableId: number, list: Step[], row: { index: number; step: Step }, revision: number): string => JSON.stringify([tableId, list, row.index, row.step, revision]);
/** The same without the revision: lists read before a change are still that row's, to be drawn until they are read again. */
export const rowKeyOf = (tableId: number, list: Step[], row: { index: number; step: Step }): string => JSON.stringify([tableId, list, row.index, row.step]);

export type Views = ReadonlyMap<string, GridView>;
