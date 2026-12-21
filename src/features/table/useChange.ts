// The one-change-at-a-time guard and `run`, which every edit goes through.
import { useCallback, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import { errorMessage, type TableState } from "../../lib/api";
import { useApp } from "../../stores/app";
import { askInstead, askWhatFollows } from "./npcAsk";
import { namesChanged } from "./ownNames";
import { track } from "./pending";
import type { Selection } from "./selection";
import type { useRowIdentity } from "./useRowIdentity";

export { runningChange } from "./pending";

export const WAIT = "Wait for the last change to finish";

/** `queue`: a cell commit, which carries typed text, waits for a running save or change instead of being refused. */
export type Run = (fn: () => Promise<TableState | void>, ok?: string, follow?: boolean | (() => boolean), queue?: boolean) => Promise<boolean>;

export function useChange(a: {
  tableId: number;
  setRevision: Dispatch<SetStateAction<number>>;
  selRef: RefObject<Selection | null>;
  setSel: (s: Selection | null) => void;
  rowIdentity: ReturnType<typeof useRowIdentity>;
  /** `sticky`: the toast carries typed text (a rows-moved refusal): it stays until dismissed. */
  toast: (tone: "ok" | "info" | "warn" | "error", text: string, sticky?: boolean) => void;
}) {
  const { tableId, setRevision, selRef, setSel, rowIdentity, toast } = a;
  const setTableState = useApp((s) => s.setTableState);
  const [busy, setBusyState] = useState(false);
  const inFlight = useRef(false); // one change at a time: `busy` re-renders too late to stop a double-click or key repeat
  const setBusy = useCallback((b: boolean) => ((inFlight.current = b), setBusyState(b)), []);

  /** The state this editor's own last edit applied (embedded: already reloaded). */
  const ownState = useRef<TableState | null>(null);
  const applyState = useCallback(
    (state: TableState) => {
      ownState.current = state;
      setTableState(tableId, state);
      setRevision((r) => r + 1);
      void askWhatFollows(tableId, state).catch((e: unknown) => toast("error", errorMessage(e)));
    },
    [toast, setTableState, tableId, setRevision],
  );

  const run: Run = useCallback(
    (fn, ok, follow = true, queue = false) => {
      const wait = () => (toast("warn", WAIT), false);
      // Tracked from the start, so a leave or close save also waits for a commit that is still waiting its turn.
      return track(
        tableId,
        // A cell commit during a save or a change waits for it, then runs, in order; any other action
        // started meanwhile (a key repeat, a second click) gets WAIT.
        useApp.getState().runAfterSave(tableId, async () => {
          if (inFlight.current) return wait();
          setBusy(true);
          try {
            const followed = follow === false ? null : await rowIdentity.before(selRef.current);
            const state = await fn();
            if (state) {
              applyState(state);
              // The selection follows its rows to their new positions, unless the user selected elsewhere meanwhile.
              // Structural edits (remove, or an undo that changes the row count) shift document indexes: drop it instead.
              if (follow === false || (typeof follow === "function" && !follow())) setSel(null);
              else if (followed && selRef.current === followed.sel) {
                const next = await rowIdentity.after(followed);
                if (selRef.current === followed.sel) setSel(next);
              }
            }
            if (ok) toast("ok", ok);
            return true;
          } catch (e) {
            namesChanged(e);
            // `saidByCaller`: the writer says it itself, with what it does next (useCellEdit's `valueAgain`).
            const told = e as { sticky?: boolean; saidByCaller?: boolean } | null;
            if (!told?.saidByCaller && !askInstead(e, tableId)) toast("error", errorMessage(e), !!told?.sticky);
            return false;
          } finally {
            setBusy(false);
          }
        }, queue, wait),
      );
    },
    [applyState, toast, setSel, rowIdentity, setBusy, selRef, tableId],
  );

  return { busy, setBusy, inFlight, run, ownState };
}
