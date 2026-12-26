// "Put a template here…": the words and rules of the dialog (PutTemplate.tsx). Pure: types only.
import type { ClonePreview } from "../../lib/api.ts";

/** How long after the last change of the form the row is read as the template would make it. */
export const LOOK_AFTER_MS = 250;

/** The values listed before and after; more are counted. */
export const MOST_SHOWN = 60;

/** Why the template cannot be written yet, or null: the form's one line under the name. */
export function putWhy(chosen: boolean, name: string, templates: number): string | null {
  if (templates === 0) return "No template fits this row: a template is of one table and one item type. Keep a row of this type as a template first (row menu, Keep as a template…)";
  if (!chosen) return "Choose a template";
  if (!name.trim()) return "Give the item a name";
  return null;
}

/** What the write comes to, in one line. */
export function putLine(p: Pick<ClonePreview, "changes" | "copied">, what: string): string {
  const n = p.changes.length;
  if (n === 0) return `${what} has every value of the template already: nothing would change`;
  return `${n} ${n === 1 ? "value" : "values"} of ${what} would be replaced; ${p.copied} stay as they are. Its type and id stay its own. One Undo takes it back`;
}

/** A row that has a name which does not look unused: said before it is written over. */
export const usedWarning = (what: string, unused: boolean): string | null =>
  unused ? null : `${what} has a name, so it may be an item the game uses: writing a template over it replaces that item`;
