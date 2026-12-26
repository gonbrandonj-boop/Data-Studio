// One field of one row, written as the Properties form writes it (FormGroups.tsx) and as a value tried under an
// item's model is made an edit (record/TryEdit.tsx): one change of the table that Undo takes back, to every place the
// field is stored in (`table_set_fields`, as the record editor's Apply), through the editor's `run`, queued behind a
// running save or change. It is made from the row as the table holds it at that moment, never from what is drawn.

import { api, type Step } from "../../lib/api";
import { readField, type Field, type Get } from "../record/form.ts";
import { fieldEdits } from "./recordForm.ts";
import { typedSet } from "./useCellEdit";
import type { Run } from "./useChange";
import { readRowNow } from "./useRecordForm";

/** What became of a write: the value the field holds now; `lost`: why nothing was written (the text is the caller's
 *  to keep and to say); `refused`: the table refused it and `run` has said why; null: the field held it already. */
export type Written = { value: string } | { lost: string } | { refused: true } | null;

/**
 * Puts `text` in field `f` of row `r`. `rows`: the list and its row count when the row was read. `like`: whose names
 * and episode the row is read with. `base`: what the field held when the text was typed (null for a choice or a flag,
 * which is pressed and not typed): nothing is written when the field holds another value now, when another row stands
 * at the row's place, or when the rows' count moved. A read that fails rejects.
 */
export async function writeFieldNow(tableId: number, rows: { list: Step[]; count: number }, r: { index: number; step: Step }, like: Get, f: Field, base: string | null, text: string, said: string, run: Run): Promise<Written> {
  const now = await readRowNow(tableId, rows.list, r, like);
  if (!now || now.count !== rows.count) return { lost: "was not written: the rows moved" };
  if (base !== null && (readField(f, now.get) ?? "") !== base) return { lost: "changed while you typed" };
  const done = fieldEdits(f, now.get, text, now.typeOf);
  if ("why" in done) return { lost: done.why };
  if (done.edits.length === 0) return null;
  const at = { path: now.path, rows: { list: rows.list, count: now.count }, seen: now.seen };
  const set = typedSet(tableId, at, said, undefined, (seen) => api.tableSetFields(tableId, at.path, done.edits.map(({ path, text: t }) => ({ path, text: t })), seen));
  return (await run(set, undefined, undefined, true)) ? { value: done.value } : { refused: true };
}
