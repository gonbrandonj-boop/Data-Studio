// Rows kept as named templates for "Create new Item / Skill / Monster" (session/template.rs): values without a key or id.
// Kept in this app's own storage, as the recent rows are (lib/recent.ts), for every project: with a version, and no
// more of them, no longer a name and no larger a row than the limits below.
import type { RowTemplate } from "../../lib/api";

export interface NamedTemplate { name: string; row: RowTemplate }

export const STORED = "row-templates";
const VERSION = 1;
/** So many are kept; one more is refused, so none is dropped unseen. */
export const MOST_TEMPLATES = 200;
export const MOST_NAME = 80;
/** A row's bytes as kept (base64): the largest record of a table is a few hundred bytes. */
export const MOST_BYTES = 64 * 1024;

const isTemplate = (t: unknown): t is NamedTemplate => {
  if (typeof t !== "object" || t === null) return false;
  const { name, row } = t as Partial<NamedTemplate>;
  return typeof name === "string" && typeof row === "object" && row !== null && typeof row.of === "string" && Number.isSafeInteger(row.kind) && typeof row.bytes === "string";
};

/** The templates of a stored text: this version's, or the plain list earlier versions kept, of any length. Throws on
 *  anything else, a later version's among it, so that a later save does not write over it. */
export function readTemplates(text: string | null): NamedTemplate[] {
  if (text === null) return [];
  const kept: unknown = JSON.parse(text);
  let all: unknown = kept;
  if (!Array.isArray(kept)) {
    if (typeof kept !== "object" || kept === null) throw new Error("the kept templates cannot be read");
    const { version, templates } = kept as { version?: unknown; templates?: unknown };
    if (version !== VERSION) throw new Error(`the kept templates are of version ${String(version)}, which this studio does not read: they are left as they are`);
    all = templates;
  }
  if (!Array.isArray(all) || !all.every(isTemplate)) throw new Error("the kept templates cannot be read");
  return all;
}

export const writeTemplates = (all: NamedTemplate[]): string => JSON.stringify({ version: VERSION, templates: all });

/** The templates for a new row of the table `of`, and of the item types `kinds` (0 for others). */
export const templatesFor = (all: NamedTemplate[], of: string, kinds: number[]): NamedTemplate[] =>
  all.filter((t) => t.row.of === of && kinds.includes(t.row.kind));

const same = (a: NamedTemplate, b: NamedTemplate) => a.name === b.name && a.row.of === b.row.of && a.row.kind === b.row.kind;

/** With `t` added, by name; a name this table's type has already is refused, so none is lost, and so is one more
 *  than are kept, a name too long and a row too large. `back`: one just deleted is given back (Undo), which no limit
 *  refuses: an earlier version may have kept it past them. */
export function withTemplate(all: NamedTemplate[], t: NamedTemplate, back = false): NamedTemplate[] {
  if (!isTemplate(t)) throw new Error("this row cannot be kept as a template");
  if (!back) {
    if (!t.name.trim()) throw new Error("give the template a name");
    if (t.name.length > MOST_NAME) throw new Error(`a template's name is at most ${MOST_NAME} letters`);
    if (t.row.bytes.length > MOST_BYTES) throw new Error("this row is too large to keep as a template");
  }
  if (all.some((x) => same(x, t))) throw new Error(`there is a template "${t.name}" already: choose another name`);
  if (!back && all.length >= MOST_TEMPLATES) throw new Error(`${MOST_TEMPLATES} templates are kept already: delete one first`);
  return [...all, t].sort((a, b) => a.name.localeCompare(b.name));
}

export const withoutTemplate = (all: NamedTemplate[], t: NamedTemplate) => all.filter((x) => !same(x, t));

/** With the template `t` called `name` from now on: the row it holds is the same. Refused, with every template as
 *  it was, when `t` is not among them (deleted meanwhile), the name is empty or too long, or its table's type has
 *  that name already. The same name again changes nothing. */
export function renamedTemplate(all: NamedTemplate[], t: NamedTemplate, name: string): NamedTemplate[] {
  const to = name.trim();
  if (!all.some((x) => same(x, t))) throw new Error(`the template "${t.name}" is no longer kept`);
  if (!to) throw new Error("give the template a name");
  if (to.length > MOST_NAME) throw new Error(`a template's name is at most ${MOST_NAME} letters`);
  if (to === t.name) return all;
  const next = { ...t, name: to };
  if (all.some((x) => same(x, next))) throw new Error(`there is a template "${to}" already: choose another name`);
  return all.map((x) => (same(x, t) ? { ...x, name: to } : x)).sort((a, b) => a.name.localeCompare(b.name));
}

/** The place in `shown` of the template chosen: the one of the name picked, when it holds the chosen row; else the
 *  first that holds it (a row chosen elsewhere has no name). Two templates may hold the same row under two names, and
 *  Rename and Delete act on the one picked, never on its twin. -1: none. */
export function chosenAt(shown: readonly NamedTemplate[], chosen: RowTemplate | null, picked: string | null): number {
  if (chosen === null) return -1;
  const holds = (t: NamedTemplate) => t.row.of === chosen.of && t.row.kind === chosen.kind && t.row.bytes === chosen.bytes;
  const named = shown.findIndex((t) => t.name === picked && holds(t));
  return named >= 0 ? named : shown.findIndex(holds);
}

/** Reads the kept templates, changes them and keeps the result; throws when it cannot (a full or blocked store). */
export function changeTemplates(change: (all: NamedTemplate[]) => NamedTemplate[]): NamedTemplate[] {
  const all = change(readTemplates(localStorage.getItem(STORED)));
  localStorage.setItem(STORED, writeTemplates(all));
  return all;
}
