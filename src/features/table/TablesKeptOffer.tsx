// On Home and on a client's page: the tables of the open clients that hold edits a stopped studio left, said before
// any of them is opened. Opening one is all this does: the table's own bar (StepsKept) brings the edits back or gives
// them up, against the table as it is then.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { clientName } from "../../components/frame/railGo";
import { KEPT_CHANGED, LEFT_TITLE, leftOf, leftWords, newestOnly, type TableLeft } from "./keptSteps";

const when = (ms: number) => (ms > 0 ? new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : null);

/** `archiveId`: only that client's tables, on its own page; without it, those of every open client. */
export function TablesKeptOffer({ archiveId }: { archiveId?: number }) {
  const [left, setLeft] = useState<TableLeft[]>([]);
  // Why the list could not be read. That is not "nothing was left": it is said, so that nobody takes it for that.
  const [unread, setUnread] = useState<string | null>(null);
  const tabs = useApp((s) => s.tabs.length);
  const front = useApp((s) => s.activeTab);
  // The clients as they are open now: one opened again after a save has its files numbered anew.
  const clients = useApp((s) => s.archives);
  const newest = useRef(newestOnly()).current;
  const look = useCallback(() => {
    const asked = newest.ask();
    void invoke<TableLeft[]>("table_journals_left").then(
      (l) => newest.take(asked) && (setLeft(l), setUnread(null)),
      (e) => newest.take(asked) && (setLeft([]), setUnread(errorMessage(e))),
    );
  }, [newest]);
  // Looked at when this is shown, when a client or a tab opens or closes, and when another tab comes to the front:
  // a table whose edits were brought back or given up meanwhile is no longer listed.
  useEffect(look, [look, tabs, front, clients]);
  // And when a table shown beside this list brought its edits back or gave them up.
  useEffect(() => {
    window.addEventListener(KEPT_CHANGED, look);
    return () => window.removeEventListener(KEPT_CHANGED, look);
  }, [look]);
  const rows = leftOf(left, archiveId);
  const box = archiveId === undefined ? undefined : "border-b border-line px-4 py-2";
  if (unread)
    return (
      <div aria-label="Unsaved table edits" data-tables-kept data-unread className={box}>
        <p role="alert" className="flex items-center gap-3 rounded-sm border border-line-strong bg-bg-1 px-3 py-2 text-xs text-warn">
          <span className="min-w-0 flex-1">Whether a table holds edits from a studio that stopped could not be read: {unread}</span>
          <Button type="button" tone="ghost" onClick={look}>Look again</Button>
        </p>
      </div>
    );
  if (!rows.length) return null;
  return (
    <div aria-label="Unsaved table edits" data-tables-kept className={box}>
      <h2 className="text-xs font-semibold text-text-0">Unsaved table edits</h2>
      <ul className="mt-1 flex flex-col gap-1.5">
        {rows.map((l) => (
          <li key={`${l.archiveId}:${l.entry}`} data-known={l.steps !== null} className="flex items-center gap-3 rounded-sm border border-line-strong bg-bg-1 px-3 py-2 text-xs">
            <span className="min-w-0 flex-1 text-text-1">{leftWords(l, archiveId === undefined ? clientName(useApp.getState(), l.archiveId) : null, when(l.at))}</span>
            <Button type="button" tone="primary" title={LEFT_TITLE} onClick={() => void useApp.getState().openTable(l.archiveId, l.entry)}>Open the table</Button>
          </li>
        ))}
      </ul>
    </div>
  );
}
