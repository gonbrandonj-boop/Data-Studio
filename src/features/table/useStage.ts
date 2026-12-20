// A page shown instead of the grid (a server map in 3D). It selects one row by its number in the file, so no filter or sort
// of the hidden grid can point it at another one, and everything it changes goes through the editor's own queue.

import { useCallback, useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { api, type RowView, type SortKey, type Step, type TableInfo } from "../../lib/api";
import type { TableFocus } from "../../stores/app";
import type { Selection } from "./selection";
import type { Run } from "./useChange";

export interface Stage {
  on: boolean;
  /** In the toolbar while the grid is shown; the page places them itself. */
  tools: ReactNode;
  body: (e: StageProps) => ReactNode;
}
export interface StageProps {
  /** The selected row's list, one of the file's own. */
  path: Step[];
  /** The selected row's number in that list, whatever the grid's filter or sort. */
  row: number | null;
  /** Goes up when the row was selected from elsewhere (the grid, a problem), so the page is to look at it. */
  asked: number;
  /** Goes up with every change of the table. */
  revision: number;
  busy: boolean;
  run: Run;
  show: (list: string, row: number | null) => void;
  /** Tells the editor that a value is being typed, as a cell's editor does: checks, and closing the window, wait for it. */
  typing: (on: boolean) => void;
  /** Saves the file, as Ctrl+S does. */
  save: () => void;
  /** One step of the table back and again, as Ctrl+Z and Ctrl+Y: with the other half of a gesture of both. Answered
   *  once the step is done and shown, or refused. */
  undo: () => Promise<unknown>;
  redo: () => Promise<unknown>;
  /** Shows the list of keys. */
  shortcuts: () => void;
}

export function useStage(a: {
  stage: Stage | undefined;
  info: TableInfo;
  path: Step[];
  navigate: (path: Step[]) => void;
  filter: string;
  sort: SortKey[];
  revision: number;
  sel: Selection | null;
  selRef: RefObject<Selection | null>;
  setSel: (s: Selection | null) => void;
  row: (i: number) => RowView | undefined;
  change: { run: Run; busy: boolean };
  showRow: (position: number) => void;
  setFocus: (f: TableFocus) => void;
}) {
  const { stage, path, navigate, change } = a, on = stage?.on ?? false;
  const [spot, setSpot] = useState<{ list: string; row: number } | null>(null);
  const [asked, setAsked] = useState(0);
  const [typing, setTyping] = useState(false);
  const latest = useRef(a);
  latest.current = a;

  // Rows added or removed, also by an undo: the number may be another row's now, so nothing stays selected.
  const runNow = change.run;
  const run: Run = useCallback(
    (fn, ok, follow = true, queue) =>
      runNow(async () => {
        const state = await fn();
        if (follow === false || (follow !== true && !follow())) setSpot(null);
        return state;
      }, ok, follow, queue),
    [runNow],
  );

  const rowOf = (of: Step[]) => (on && spot && of.length === 1 && of[0] === spot.list ? spot.row : null);
  const show = (list: string, row: number | null) => {
    if (path.length !== 1 || path[0] !== list) navigate([list]); // undo watches the rows of the list that is shown
    setSpot(row === null ? null : { list, row });
  };
  const goTo = (list: string, row: number | null) => {
    show(list, row);
    setAsked((n) => n + 1);
  };

  // The selected row goes over when the page or the grid takes the other's place.
  useEffect(() => {
    if (on) {
      const list = String(path[0] ?? a.info.mainPath[0]), row = typeof path[1] === "number" ? path[1] : a.sel ? (a.row(a.sel.active.row)?.index ?? null) : null;
      a.setSel(null);
      return goTo(list, row);
    }
    if (!spot) return;
    setSpot(null);
    const { filter, sort, revision, info } = a, { list, row } = spot;
    const same = () => latest.current.revision === revision && !latest.current.stage?.on;
    api.tablePositions(info.tableId, [list], filter, sort, [row]).then(
      ([position]) => {
        const now = latest.current;
        if (!same() || now.filter !== filter || now.sort !== sort || now.selRef.current) return; // the user went on
        if (position == null) now.setFocus({ path: [list], key: row, row, valid: same }); // the filter hides it: shown without one
        else now.showRow(position);
      },
      () => undefined, // the grid itself reports a table that cannot be read
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [on]);

  return {
    on, typing: on && typing, run, rowOf,
    /** Selects the row the list had when its tab was left, unless one is selected already. */
    restore: (list: string, row: number) => setSpot((s) => s ?? { list, row }),
    /** Where a click on a problem goes. */
    goTo: on ? (f: TableFocus) => goTo(String(f.path[0]), typeof f.path[1] === "number" ? f.path[1] : f.row) : a.setFocus,
    body: (does: Pick<StageProps, "save" | "undo" | "redo" | "shortcuts">) => (on && stage ? stage.body({ path, row: rowOf(path), asked, revision: a.revision, busy: change.busy, run, show, typing: setTyping, ...does }) : null),
  };
}
