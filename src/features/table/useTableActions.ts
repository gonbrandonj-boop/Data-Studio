import { useCallback, useRef, type Dispatch, type SetStateAction } from "react";
import { api, errorMessage, type Identity, type NewRowForm, type Step, type TableChange, type TableInfo, type TableState } from "../../lib/api";
import { useApp } from "../../stores/app";
import { useAnnounce } from "./Announcer";
import { afterStep, identityText, listsAbove } from "./common";
import { takeLine } from "./compared";
import { growReason, removeReason } from "./menu";
import { askAboutGap } from "./npcAsk";
import { nextGroup } from "./undoGroup";
import { stepLinks } from "./stepLinks";
import { leftLists } from "./useCellEdit";
import { forgetCells, lastPath } from "./usePlace";
import { mustSee, type Seen } from "./seen";

/** The editor's commands (undo, row and TSV operations); state stays in the editor, passed in. Saving: useSave. */
export function useTableActions(a: {
  info: TableInfo;
  path: Step[];
  navigate: (path: Step[]) => void;
  /** The selected rows as the document's row indexes (loads pages as needed). */
  rowIndexes: (by?: string, at?: Seen) => Promise<number[]>;
  /** The read of the table the rows shown are of (`useGrid`). */
  seen: () => Seen | undefined;
  /** Selects and scrolls to a row by document index (false when the view does not show it); `open`: also opens its editor. */
  selectRow: (index: number, open?: boolean) => Promise<boolean>;
  /** What a new row needs to know: the list's rules, its row count and the active row's document index. */
  grow: () => { canGrow: boolean; identity: Identity | null; canRemove: boolean; count: number; active: number | null };
  setRevision: Dispatch<SetStateAction<number>>;
  run: (fn: () => Promise<TableState | void>, ok?: string, follow?: boolean | (() => boolean)) => Promise<boolean>;
}) {
  const { info, path, navigate, rowIndexes, selectRow, grow, setRevision, run } = a;
  const tableId = info.tableId;
  const appToast = useApp((s) => s.toast);
  const announce = useAnnounce();
  const toast = useCallback(
    (tone: Parameters<typeof appToast>[0], text: string) => {
      announce(text);
      return appToast(tone, text);
    },
    [announce, appToast],
  );

  const shown = useRef(path);
  shown.current = path;
  // The selection follows the rows only when the row count did not change (a changed count shifts document indexes). Rows
  // moved in a list above the one shown: its path names another row now, so the editor leaves it (afterStep).
  /** Answered once the step is done and shown, or refused: a walk through the steps (History) waits for it. */
  const stepHistory = (op: typeof api.tableUndo, done: string, said?: string): Promise<unknown> => {
    let same = true, told = true;
    return run(
      async () => {
        // Never throws: once the step has happened, its state must be applied.
        const counts = () => Promise.all([...listsAbove(path), path].map((list) => api.tableView(tableId, list, 0, 1, "", []).then((v) => v.count, () => null)));
        const before = await counts();
        // A Redo can take a change of format again: auto-save waits for Save anyway again.
        if (op === api.tableRedo && useApp.getState().tables[tableId]?.formats) await import("./formatApi").then((m) => m.forget(tableId), () => undefined);
        const verb = op === api.tableUndo ? "Undo" : op === api.tableRedo ? "Redo" : null;
        const grouped = verb && nextGroup(verb, useApp.getState().tables[tableId]?.state);
        const state = await (grouped ? import("./showGroup").then((m) => m.stepGroup(verb, tableId)) : op(tableId));
        if (!state) return void (told = false);
        // A step can change the table's format, which the header shows.
        if (useApp.getState().tables[tableId]?.formats) void api.tableInfo(tableId).then(useApp.getState().setTableInfo, () => undefined);
        const after = await counts();
        const moved = afterStep(path, before, after);
        if (moved) leftLists.add(path);
        const now = shown.current; // another list when the user went on while the step ran: no count of it is known
        const to = now === path ? moved : afterStep(now, [], []);
        same = !to && after.at(-1) != null && after.at(-1) === before.at(-1);
        if (to) {
          leftLists.add(now);
          forgetCells(tableId);
          if (lastPath.get(tableId) === now) lastPath.set(tableId, to); // the tab may be hidden by now: it opens there
          navigate(to);
        }
        return state;
      },
      said,
      () => same,
    ).then((ok) => ok && told && announce(done));
  };
  /** A step another half takes with the table's (stepLinks.ts), taken whole; null when the next step is the table's own. */
  const linked = (verb: "Undo" | "Redo"): Promise<unknown> | null => stepLinks.get(tableId)?.(verb)?.() ?? null;
  const undo = (): Promise<unknown> => linked("Undo") ?? stepHistory(api.tableUndo, "Undone");
  const redo = (): Promise<unknown> => linked("Redo") ?? stepHistory(api.tableRedo, "Redone");
  /** Takes back one change of the list of unsaved changes read at `seen`, or all of them: a new undo step, which can add or
   *  remove rows above the list shown as Undo can. */
  const revert = (seen: number, change: TableChange | null) =>
    stepHistory((id) => api.tableRevert(id, seen, change), "Reverted", change ? undefined : "All changes are taken back. Undo brings them back");

  /** Makes one line of the comparison read at `seen` as it is in the other file (compared.ts): as `revert`, one undo step. */
  const take = (seen: number, change: TableChange | null) => void (change && stepHistory((id) => takeLine(id, seen, change), "Taken from the other file"));

  /** `at`: the document index to insert at (default: the end). `like`: the new row's kind (create.ts `kindKey`), whose
   *  place the backend chooses; `open`: its editor opens; `key`: the number chosen for it. */
  const insertRow = (duplicate: boolean, at: number | null = null, like?: number, open = false, key?: string) => {
    let added: number | null = null, note: string | undefined;
    const read = a.seen(); // the rows `at` and the copied row were chosen on
    void run(async () => {
      const seen = mustSee(read);
      const source = duplicate ? (await rowIndexes(undefined, seen))[0] : undefined;
      const r = await api.tableInsertRow(tableId, path, at, source ?? null, undefined, like, key, seen);
      added = r.value;
      note = r.note;
      return r.state;
    }, undefined, false).then(async (ok) => {
      if (!ok || added === null) return;
      const shown = await selectRow(added, open);
      toast(note ? "warn" : "info", `${duplicate ? "Duplicated as" : "Added"} row ${added}${shown ? "" : ": the filter hides it"}${note ? `. ${note}` : ""}`);
    });
  };

  /** "Create new Item / Skill / Monster" (NewThing.tsx): the row the form asks for, then its editor. */
  /** `read`: the read of the table as the form opened, which the row it copies is a row of. */
  const createRow = (form: NewRowForm, read = a.seen()) => {
    let added: number | null = null;
    void run(async () => {
      const r = await api.tableCreateRow(tableId, path, form, mustSee(read));
      added = r.value;
      return r.state;
    }, undefined, false).then(async (ok) => {
      if (!ok || added === null) return;
      const shown = await selectRow(added, true);
      toast("info", `Created row ${added}${shown ? "" : ": the filter hides it"}`);
    });
  };

  /** Why rows cannot be added or removed here (the menu's reasons), or null. */
  const refusal = (g: ReturnType<typeof grow>) =>
    growReason({ editable: info.editable, readOnlyReason: info.readOnlyReason ?? "This file is read-only", identity: g.identity?.by ?? null, identityReason: identityText(g.identity), growable: g.canGrow });
  const refuse = (why: string | null) => (why === null ? false : (toast("warn", why), true));

  /**
   * Ins (and paste as new rows): the document index a new row goes at, or null when refused (toasted with the
   * menu's reasons). Position-numbered lists: the end; others: after the active row, the end with none.
   */
  const insertAt = async (): Promise<number | null> => {
    const g = grow();
    if (refuse(refusal(g))) return null;
    return g.identity?.by === "position" || g.identity?.by === "idIsPosition" || g.active === null ? g.count : g.active + 1;
  };
  /** Ins, and the add button (`open`: then its editor; `like`: its kind). */
  const insertKey = async (like?: number, open = false) => {
    const at = await insertAt();
    if (at !== null) insertRow(false, like === undefined ? at : null, like, open); // a kind: the backend places it in its group
  };

  /** Del on whole rows: removes them, or says why not (run refuses a repeat while a change runs). */
  const deleteKey = () => {
    const g = grow();
    if (!refuse(refusal(g) ?? (g.canRemove ? null : removeReason(g.canGrow, g.identity?.by ?? null, identityText(g.identity))))) removeRows();
  };

  const removeRows = () => {
    const read = a.seen(); // the rows selected are rows of this read
    void run(async () => {
      const seen = mustSee(read);
      const rows = await rowIndexes(undefined, seen);
      const r = await api.tableRemoveRows(tableId, path, rows, seen).catch((e: unknown) => askAboutGap(e, tableId, rows));
      if (!r) return; // asked
      toast("ok", `Removed ${rows.length} row${rows.length === 1 ? "" : "s"}`);
      return r.state;
    }, undefined, false);
  };

  const setCodePage = async (label: string) => {
    try {
      const { codePage, changed, kept } = await api.tableSetCodePage(label);
      useApp.getState().setCodePageAll(codePage, changed);
      if (kept) toast("warn", kept);
      setRevision((r) => r + 1);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  return { undo, redo, revert, take, insertRow, insertAt, insertKey, createRow, deleteKey, removeRows, setCodePage };
}
