// Changes: every open document with unsaved work, as Save all lists them, and what changed in the table in front
// since its last save (session/changes.rs, the same list as the table's Changed). A click goes to the row.
import { useMemo } from "react";
import { api } from "../../lib/api";
import { Badge, Button, SectionLabel, cx } from "../../components/ui/primitives";
import { formatBytes, formatCount } from "../../lib/format";
import { useChanges } from "../../lib/legacy/changeLists";
import { useApp } from "../../stores/app";
import { goClientPage } from "../../components/frame/railGo";
import { unsavedTabs } from "../saveAll/documents";
import { waitingLists } from "../saveAll/waiting";
import { changeFocus, changeName, isCurrent } from "../table/changed";
import { RENEW_DELAY } from "../table/issueList";
import { runningChange } from "../table/pending";
import { askReview } from "../review/ask";
import { askReviewAll } from "../reviewAll/ask";
import { askHistory } from "../history/ask";
import { useRenewed } from "./useRenewed";

/** How many of a table's changes the drawer lists; the table's own Changed list pages through all of them. */
const SHOWN = 50;
const KIND = { cell: ["gold", "Changed"], added: ["ok", "Added"], removed: ["err", "Removed"] } as const;

function TableChangesList({ tableId }: { tableId: number }) {
  const state = useApp((s) => s.tables[tableId]?.state);
  const { value: list, stale, error } = useRenewed(tableId, state, RENEW_DELAY, () => api.tableChanges(tableId, 0, SHOWN));
  if (error) return <p className="text-xs text-err">{error}</p>;
  if (!list) return <p className="text-xs text-text-2">Reading the changes…</p>;
  const go = (change: (typeof list.changes)[number]) => {
    // Its row number is of the table as the list was read: once the table moved on, it may be another row's.
    const valid = () => isCurrent(list.revision, useApp.getState().tables[tableId]?.state) && runningChange(tableId) === null;
    const { focus } = changeFocus(change, valid);
    if (focus && valid()) useApp.getState().focusTable(tableId, focus);
  };
  return (
    <>
      {list.gone && <p className="mb-2 text-xs text-warn">The saved copy of this table is gone, so it counts as unsaved whatever is listed.</p>}
      {list.total === 0 ? (
        <p className="text-xs text-text-2">Nothing changed since the last save.</p>
      ) : (
        <ul className={cx("flex flex-col gap-1", stale && "opacity-60")} aria-busy={stale}>
          {list.changes.map((c, n) => {
            const [tone, word] = KIND[c.kind];
            const nowhere = c.kind === "removed" || c.row === null;
            return (
              <li key={n}>
                <button
                  type="button"
                  aria-disabled={stale || nowhere}
                  title={nowhere ? "A removed row has no place in the table to show" : stale ? "The table changed: reading again" : "Show this row in the table"}
                  className={cx("flex w-full flex-col gap-0.5 rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-left text-xs", !(stale || nowhere) && "hover:border-line-strong hover:bg-bg-2")}
                  onClick={() => go(c)}
                >
                  <span className="flex items-center gap-2">
                    <Badge tone={tone}>{word}</Badge>
                    <span className="min-w-0 flex-1 truncate text-text-0">{changeName(c)}</span>
                  </span>
                  {c.kind === "cell" && (
                    <span className="truncate font-mono text-2xs text-text-2">
                      {c.was || "empty"} <span aria-label="became">→</span> <span className="text-text-0">{c.now || "empty"}</span>
                    </span>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {list.total > list.changes.length && <p className="mt-2 text-2xs text-text-3">{formatCount(list.total - list.changes.length)} more. Changed in the table's toolbar lists them all, with Revert.</p>}
    </>
  );
}

export function ChangesPanel({ tableId }: { tableId: number | null }) {
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const pending = useApp((s) => s.pending);
  const activeTab = useApp((s) => s.activeTab);
  const unsaved = useMemo(() => unsavedTabs({ tabs, tables, pending }), [tabs, tables, pending]);
  const waiting = waitingLists({ tabs }, useChanges());
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <SectionLabel className="mb-2">Not saved yet</SectionLabel>
      {unsaved.length === 0 ? (
        <p className="text-xs text-text-2">{waiting.length ? "Every open document is saved. What is saved and not yet in a client is listed below." : "Every open document is saved."}</p>
      ) : (
        <ul className="flex flex-col gap-1">
          {unsaved.map((t) => {
            const count = t.tableId !== undefined ? tables[t.tableId]?.state.unsaved : undefined;
            return (
              <li key={t.key}>
                <button
                  type="button"
                  aria-current={t.key === activeTab ? "true" : undefined}
                  className="flex w-full items-center gap-2 rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-left text-xs hover:border-line-strong hover:bg-bg-2 aria-[current]:border-gold/50"
                  onClick={() => useApp.getState().activate(t.key)}
                >
                  <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-gold" />
                  <span className="min-w-0 flex-1 truncate font-mono text-text-0" title={t.file ?? t.title}>{t.title}</span>
                  <span className="shrink-0 text-2xs text-text-2">{count ? `${formatCount(count)} unsaved` : (pending[t.key] ?? "unsaved")}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {unsaved.length > 0 && <Button className="mt-3" onClick={askReviewAll} title="Every unsaved document of every open client in one window, each with a tick">Review all changes…</Button>}
      {waiting.length > 0 && (
        <>
          <SectionLabel className="mt-5 mb-2">Saved, not in the client yet</SectionLabel>
          <ul className="flex flex-col gap-1">
            {waiting.map((w) => (
              <li key={w.key}>
                <button
                  type="button"
                  title="This client's change list, on its Files page: Save there writes it into the client's own files, and asks first"
                  className="flex w-full items-center gap-2 rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-left text-xs hover:border-line-strong hover:bg-bg-2"
                  onClick={() => goClientPage(w.id, null)}
                >
                  <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-warn" />
                  <span className="min-w-0 flex-1 truncate font-mono text-text-0">{w.title}</span>
                  <span className="shrink-0 text-2xs text-text-2">{formatCount(w.rows)} waiting, {formatBytes(w.bytes)}</span>
                </button>
              </li>
            ))}
          </ul>
          <p className="mt-2 text-2xs text-text-2">A change list is written into its client only by Save on the client's Files page. Save all does not write it.</p>
        </>
      )}
      {tableId !== null && (
        <>
          <SectionLabel className="mt-5 mb-2">This table since its last save</SectionLabel>
          <TableChangesList key={tableId} tableId={tableId} />
          {tables[tableId] && <Button className="mt-3 mr-2" onClick={() => askHistory(tableId)} title="Named snapshots of this table, kept on this PC: there after a restart, put back as one change">History…</Button>}
          {tables[tableId] && !tables[tableId].file && tables[tableId].state.dirty && (
            <Button className="mt-3" onClick={() => askReview(tableId)}>Review changes…</Button>
          )}
        </>
      )}
    </div>
  );
}
