// Rows kept as named templates for "Create new Item / Skill / Monster" (session/template.rs): values without a key or id.
// Kept in this app's own storage, as the recent rows are (lib/recent.ts), for every project.
import type { RowTemplate } from "../../lib/api";

export interface NamedTemplate { name: string; row: RowTemplate }

export const STORED = "row-templates";

const isTemplate = (t: unknown): t is NamedTemplate => {
  if (typeof t !== "object" || t === null) return false;
  const { name, row } = t as Partial<NamedTemplate>;
  return typeof name === "string" && typeof row === "object" && row !== null && typeof row.of === "string" && typeof row.kind === "number" && typeof row.bytes === "string";
};

/** The templates of a stored text. Throws when it is not a list, so that a later save does not write over it. */
export function readTemplates(text: string | null): NamedTemplate[] {
  const all: unknown = JSON.parse(text ?? "[]");
  if (!Array.isArray(all) || !all.every(isTemplate)) throw new Error("the kept templates cannot be read");
  return all;
}

/** The templates for a new row of the table `of`, and of the item types `kinds` (0 for others). */
export const templatesFor = (all: NamedTemplate[], of: string, kinds: number[]): NamedTemplate[] =>
  all.filter((t) => t.row.of === of && kinds.includes(t.row.kind));

const same = (a: NamedTemplate, b: NamedTemplate) => a.name === b.name && a.row.of === b.row.of && a.row.kind === b.row.kind;

/** With `t` added, by name; a name this table's type has already is refused, so none is lost. */
export function withTemplate(all: NamedTemplate[], t: NamedTemplate): NamedTemplate[] {
  if (!t.name) throw new Error("give the template a name");
  if (all.some((x) => same(x, t))) throw new Error(`there is a template "${t.name}" already: choose another name`);
  return [...all, t].sort((a, b) => a.name.localeCompare(b.name));
}

export const withoutTemplate = (all: NamedTemplate[], t: NamedTemplate) => all.filter((x) => !same(x, t));

/** Reads the kept templates, changes them and keeps the result; throws when it cannot (a full or blocked store). */
export function changeTemplates(change: (all: NamedTemplate[]) => NamedTemplate[]): NamedTemplate[] {
  const all = change(readTemplates(localStorage.getItem(STORED)));
  localStorage.setItem(STORED, JSON.stringify(all));
  return all;
}
