// From a table's rows to the window on their references: what uses a row, and the question before a row's record is
// taken away. Reads only; the edit itself is the table's own (table/useTableActions.ts, table/useCellEdit.ts), and the
// backend makes it only with the answer (src-tauri checks/guard.rs).
import { errorMessage, isCommandError, type Step } from "../../lib/api";
import { ensureIndexed, graphApi, type Asked, type ChangeAsked } from "../../lib/legacy/graph";
import { useApp } from "../../stores/app";
import { askUses, type UsesMode } from "./ask";
import { changeSaid } from "./removal";
import { seenName } from "./rules";

const NO_NUMBER = "No number elsewhere names the rows of this list, so nothing refers to them by number";

/** Opens the window on the record that the row at the stored place `row` of the list `list` is. */
export async function usesOfRow(tableId: number, list: Step, row: number, mode: UsesMode = "uses"): Promise<void> {
  const { toast } = useApp.getState();
  try {
    const found = typeof list === "string" ? await graphApi.rowsRecords(tableId, list, [row]) : null;
    const first = found?.records[0];
    if (!found || !first) return void toast("info", NO_NUMBER);
    askUses({ archiveId: found.archiveId, target: first[0], key: first[1], name: seenName({ target: first[0], key: first[1], name: null, there: true }), mode });
  } catch (e) {
    toast("error", errorMessage(e));
  }
}

/** An edit refused until what it takes away was asked about (src-tauri checks/guard.rs). */
export const isImpact = (e: unknown): boolean => isCommandError(e) && e.code === "impact";

/** What there is to ask before `change`. A client whose tables were not read as they are now is read first (a job
 *  in Jobs); when that cannot be done, the question says that nothing is known. Null: nothing to ask. */
async function whatIsAsked(tableId: number, change: ChangeAsked): Promise<Asked | null> {
  const first = await graphApi.changeImpact(tableId, change);
  if (!first || first.known) return first;
  try {
    await ensureIndexed([first.archiveId]);
  } catch {
    return first; // not read: asked as not known
  }
  return graphApi.changeImpact(tableId, change);
}

/** For an edit that was refused until its question is answered (`isImpact`): puts the question, with Cancel, a look
 *  at what names the record, and the yes. Resolves with the answer's token on a yes; null on anything else, with
 *  nothing changed; undefined when there is nothing to ask any more, and the edit is made again as it was.
 *  `rows`: how many rows the edit is of. */
export async function impactAnswer(tableId: number, change: ChangeAsked, rows: number): Promise<string | null | undefined> {
  const asked = await whatIsAsked(tableId, change);
  if (!asked) return undefined;
  const { askConfirm, archives } = useApp.getState();
  const said = changeSaid(asked, archives[asked.archiveId]?.client?.name ?? "", rows);
  const first = asked.gone[0];
  const also = first && asked.known ? { label: asked.goneCount === 1 ? "Show what names it" : "Show what names the first", onClick: () => askUses({ archiveId: asked.archiveId, target: first.target, key: first.key, name: seenName(first), mode: "impact" as const }) } : undefined;
  return new Promise((answer) => askConfirm({ title: said.title, text: said.text, yes: said.yes, onYes: () => answer(asked.token), onNo: () => answer(null), also }));
}

/** A removal of rows that was refused until its question is answered: asks, and on a yes calls `again` with the
 *  answer. Whatever goes wrong on the way is said: the rows stay. */
export function askBeforeRemoving(tableId: number, path: Step[], rows: number[], again: (impact?: string) => void): void {
  impactAnswer(tableId, { op: "remove", list: path, rows }, rows.length).then(
    (answer) => answer !== null && again(answer),
    (e: unknown) => useApp.getState().toast("error", `What names ${rows.length === 1 ? "this row" : "these rows"} could not be read: ${errorMessage(e)} Nothing was removed.`),
  );
}
