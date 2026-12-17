// What a step of an action over several tables or files changed besides the table it was taken in.
import { api, errorMessage, type TableState, type UndoGroup } from "../../lib/api";
import { useApp, written } from "../../stores/app";
import { size, stepped } from "./undoGroup";

/** Undo or Redo of a step in table `own` that is a part of an action. What the backend asks (another
 *  table of it closed since) is asked; undefined: the user said no, and nothing changed. */
export async function stepGroup(verb: "Undo" | "Redo", own: number): Promise<TableState | undefined> {
  const state = await written((over) => (verb === "Undo" ? api.tableUndo : api.tableRedo)(own, over));
  const group = state && stepped(verb, state);
  if (group) void showGroup(group, verb, own);
  return state ?? undefined;
}

/** Shows the other tables and the change lists of a group that was stepped in `own`, and says what went together. */
async function showGroup(group: UndoGroup, verb: "Undo" | "Redo", own: number): Promise<void> {
  const { archives, setTableInfo, toast } = useApp.getState();
  toast("info", `“${group.name}” ${verb === "Undo" ? "undone" : "redone"} ${size(group)}.`);
  const tables = [own, ...group.tables.map((t) => t.id).filter((id) => id !== own)];
  const lists = group.archives.filter((id) => archives[id]).map(async (id) => {
    const { editApi, keepChanges } = await import("../../lib/legacy/editApi");
    keepChanges(await editApi.changes(id));
  });
  const done = await Promise.allSettled([...tables.map(async (id) => setTableInfo(await api.tableInfo(id))), ...lists]);
  for (const d of done) if (d.status === "rejected") toast("error", errorMessage(d.reason));
  // The other tabs' rows are read again.
  useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));
}
