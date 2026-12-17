// The list of problems under the grid: Validate, its renewal after every change, and a click on a problem. A problem names
// its row by number, so a click counts only while the list is about the table as it is now.
import { useEffect, useRef, useState } from "react";
import { api, errorMessage, type Issue, type Step, type TableInfo, type TableState } from "../../lib/api";
import { isServerMap } from "../../lib/tableNames";
import { useApp, type TableFocus } from "../../stores/app";
import { listOf } from "./common";
import { issueRenewal } from "./issueList";
import { runningChange } from "./pending";

export function useIssues(a: {
  info: TableInfo;
  /** A value is being edited. */
  typing: boolean;
  navigate: (path: Step[]) => void;
  setFocus: (f: TableFocus) => void;
  toast: (tone: "ok" | "error", text: string) => void;
}) {
  const { tableId, state } = a.info;
  const map = isServerMap(a.info.schemaId);
  const [list, setList] = useState<{ issues: Issue[]; of: TableState | undefined } | null>(null);
  const latest = useRef(a);
  latest.current = a;
  const stateNow = () => useApp.getState().tables[tableId]?.state;
  const [renewal] = useState(() =>
    issueRenewal({
      state: stateNow,
      changing: () => runningChange(tableId) !== null,
      typing: () => latest.current.typing || document.querySelector('[role="dialog"]') !== null,
      check: () => api.tableValidate(tableId),
      show: (issues, of, byHand) => {
        setList({ issues, of });
        if (byHand && issues.length === 0) latest.current.toast("ok", map ? "No problems found" : "No problems found: the client would accept this table");
      },
      failed: (e) => {
        setList(null);
        latest.current.toast("error", errorMessage(e));
      },
    }),
  );
  useEffect(() => renewal.close, [renewal]);
  const stale = list !== null && list.of !== state;
  useEffect(() => {
    if (stale) renewal.later();
  }, [stale, state, renewal]);

  return {
    check: renewal.now,
    panel: list && {
      issues: list.issues,
      map,
      stale,
      onClose: () => (renewal.close(), setList(null)),
      /** To what a problem is about: its list, and in a server map, data file or monster file the row too. */
      onGo: (at: Step[]) => {
        const valid = () => list.of === stateNow() && runningChange(tableId) === null;
        if (!valid() || (map && at.length === 0)) return;
        const path = listOf(at), row = at[path.length];
        if (map && typeof row === "number") a.setFocus({ path, key: row, row, valid });
        if (a.info.schemaId === "MONX" && typeof row === "number") return void import("../../lib/legacy/monsterExApi").then((m) => m.goToMonster(tableId, row, valid)).catch((e: unknown) => a.toast("error", errorMessage(e)));
        a.navigate(path);
      },
    },
  };
}
