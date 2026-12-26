// One undo over several tables and files: what a step that is a part of a larger action says, and what it shows
// anew (showGroup.ts, loaded then). The backend (undo_group.rs) steps every part or none.
import type { TableState, UndoGroup } from "../../lib/api.ts";

/** Where it was done. */
export const size = (g: UndoGroup) => [g.tables.length > 1 && `in ${g.tables.length} tables`, g.archives.length > 0 && "with its files"].filter(Boolean).join(" ");

/** The words of an Undo or Redo button. */
export const stepWords = (verb: "Undo" | "Redo", group: UndoGroup | null | undefined): string => {
  const keys = verb === "Undo" ? "Ctrl+Z" : "Ctrl+Y";
  return group ? `${verb} “${group.name}” ${size(group)} (${keys})` : `${verb} (${keys})`;
};

/** The action the next Undo or Redo of a table is a part of. */
export const nextGroup = (verb: "Undo" | "Redo", state?: TableState): UndoGroup | null => (verb === "Undo" ? state?.undoGroup : state?.redoGroup) ?? null;

/** What was stepped with the table: an undone step waits in Redo, a redone one in Undo. */
export const stepped = (verb: "Undo" | "Redo", state: TableState): UndoGroup | null => nextGroup(verb === "Undo" ? "Redo" : "Undo", state);

/** What is said once an action was stepped. `note`: what the backend says of files it left alone, in place of
 *  "with its files". */
export const steppedWords = (verb: "Undo" | "Redo", group: UndoGroup, note?: string): string => {
  const where = note ? size({ ...group, archives: [] }) : size(group);
  return `“${group.name}” ${verb === "Undo" ? "undone" : "redone"}${where ? ` ${where}` : ""}.${note ? ` ${note}` : ""}`;
};
