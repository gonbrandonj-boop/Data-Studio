// "Clone" in Quick edit: what a copy of the record shown would be, from the table's own plan for a new row
// (session/create.rs). Pure.
import type { ClonePreview, FieldEdit, NewRowPlan, NewRowSample, ValueChange } from "../lib/api";
import { idText, type Thing } from "../features/table/newRowWords.ts";

/** A row that looks unused: not named, or named with question marks and digits only. The official clients fill every
 *  item type with 255 rows and name the unused ones "???007". It is a look, not a proof: the user chooses the row. */
export const looksUnused = (name: string | null): boolean => /^(\?+\d*)?$/.test((name ?? "").trim());

/** How a copy can be made. `new`: as a new row with the number `id`; `over`: the list has no number left for it, and
 *  these rows of its type look unused; `none`: not at all, and why. */
export type CloneWay = { way: "new"; id: string } | { way: "over"; rows: NewRowSample[] } | { way: "none"; why: string };

/** `like`: the key of the item shown (its type is the copy's). */
export function cloneOf(thing: Thing, plan: NewRowPlan, row: number, like?: number): CloneWay {
  if (!plan.samples.some((s) => s.row === row)) return { way: "none", why: "This row cannot be copied into a new one." };
  if (plan.free > 0) return { way: "new", id: idText(thing, plan.id) };
  if (thing !== "item" || like === undefined) return { way: "none", why: `This list is full: no ${thing} can be added.` };
  const rows = plan.samples.filter((s) => s.row !== row && s.key >> 8 === like >> 8 && looksUnused(s.name));
  if (rows.length) return { way: "over", rows };
  return { way: "none", why: "Every id of this item type (1 to 255) has a row, and none of them looks unused. In the table, Copy records and Paste records put this item over a row you choose." };
}

/** A row to write over, as the game numbers it and as it is named now. */
export const overWords = (s: NewRowSample): string => `${s.key >> 8}:${s.key & 255} · ${(s.name ?? "").trim() || "(no name)"}`;

/** Where the copy goes, in words: an item stands in key order, a skill or monster is the last. */
export const cloneWhere = (thing: Thing): string =>
  thing === "item" ? "It takes the next free id of the same type, so no other item's number moves." : `A ${thing}'s number is its place in the list, so the copy is the last one and no other number moves.`;

/** What is said of a copy written over a row. */
export const OVER_WORDS = "Every id of this item type has a row already. A copy can be written over a row that looks unused (no name, or named ???): that row keeps its number, and its other values are replaced.";

/** What the server knows of the copy. */
export const SERVER_WORDS = "The copy is in the client's table only. Review changes can add its row to the server's database.";

/** The name a copy starts with. */
export const cloneName = (name: string): string => name.trim();

/** A value typed for the copy: the field's key (quickFields.ts; "" while none is chosen) and its text. */
export interface Extra { key: string; text: string }
/** The most values typed for a copy in its form: more are changed on the copy itself. */
export const MOST_EXTRAS = 12;

/** The typed values as the copy takes them, or why not: a field given twice. A line with no field chosen is left out.
 *  `fields`: what Quick edit can change of the row (their key, step and title). */
export function extraEdits(extras: Extra[], fields: { key: string; step: string | number; title: string }[]): { edits: FieldEdit[] } | { why: string } {
  const chosen = extras.filter((e) => e.key);
  const twice = chosen.find((e, i) => chosen.findIndex((o) => o.key === e.key) !== i);
  if (twice) return { why: `${fields.find((f) => f.key === twice.key)?.title ?? twice.key} is given twice.` };
  return { edits: chosen.flatMap((e) => fields.filter((f) => f.key === e.key).map((f) => ({ path: [f.step], text: e.text }))) };
}

/** The fields a value can be typed for: all Quick edit changes but the name, which the form asks for itself. */
export const extraFields = <F extends { key: string }>(fields: F[]): F[] => fields.filter((f) => !["name", "name_text", "display_name", "mobname"].includes(f.key));

/** A changed value's column in words: its title in the table, and the row inside the row it is in (a skill's level,
 *  which the table labels by its place from 0). */
export function columnWords(columns: { key: string; title?: string }[], c: Pick<ValueChange, "column" | "inside">, thing?: Thing): string {
  const title = columns.find((x) => x.key === c.column)?.title ?? c.column.replaceAll("_", " ");
  if (c.inside === null || c.inside === "") return title;
  // A byte of an item's record that no column holds (Rust `clone_preview.rs` `held`): the record editor names it.
  if (c.column === "fixed_record" && c.inside.startsWith("byte ")) return `Record ${c.inside}, in no column`;
  const place = /^\d+$/.test(c.inside) ? Number(c.inside) + 1 : null;
  return `${place === null ? c.inside : `${thing === "skill" ? "Level" : "Row"} ${place}`} · ${title}`;
}

/** The changes shown first: more are counted. A skill tells one name a level. */
export const MOST_CHANGES = 40;

/** What stays as it is, in a line. */
export const copiedLine = (p: Pick<ClonePreview, "copied">): string =>
  `${p.copied.toLocaleString("en-US")} other ${p.copied === 1 ? "value is" : "values are"} the original's, copied as ${p.copied === 1 ? "it is" : "they are"}.`;

/** The rows named as the copy is, in a line; null: none. A name is not what the game finds a row by, so it is told, not refused. */
export function sameNameLine(thing: Thing, p: Pick<ClonePreview, "sameName" | "namedSo">): string | null {
  if (!p.namedSo) return null;
  const first = p.sameName.map((s) => idText(thing, s.key)).join(", ");
  const more = p.namedSo > p.sameName.length ? ` and ${p.namedSo - p.sameName.length} more` : "";
  return `${p.namedSo === 1 ? `Another ${thing} has` : `${p.namedSo} other ${thing}s have`} this name already (${first}${more}). The game tells them apart by number, so the copy can be made; a name of its own is easier to find.`;
}

/** What the row a copy is written over loses, in a line; null: the copy is a new row. */
export function replacedLine(p: Pick<ClonePreview, "replaced">, over: string): string | null {
  if (p.replaced === null) return null;
  return `${over} is written over: ${p.replaced === 0 ? "none of its values differ" : `${p.replaced.toLocaleString("en-US")} of its own values ${p.replaced === 1 ? "goes" : "go"}`}. It keeps its number, so nothing that names that number changes.`;
}

/** What is said of how the copy looks: its icon and model are values of the row, so the copy has the original's. */
export function looksWords(thing: Thing): string {
  const what = thing === "item" ? "Its icon and its model are values" : thing === "skill" ? "Its icon is a value" : "Its model is a value";
  return `${what} of the row, so the copy has the original's: give it ${thing === "item" ? "others" : "another"} under “Also change in the copy”, or on the copy afterwards.`;
}
