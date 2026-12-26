// Problems: why the table in front cannot be changed, what it was opened with, what the client would refuse in it
// (the table's own Validate), what the checks of its whole client found (ClientProblems.tsx), what the same check
// found in each other open table, and the errors in Output. A click on a problem goes to its row, on its field; a
// click on another table brings it to the front.
import { CircleAlert, CircleCheck, Lock, Terminal, TriangleAlert } from "lucide-react";
import { api } from "../../lib/api";
import { Badge, Button, SectionLabel, cx } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { RENEW_DELAY } from "../table/issueList";
import { runningChange } from "../table/pending";
import { ClientProblems } from "./ClientProblems";
import { checkWords, goTo, otherTables } from "./rules";
import { useRenewed } from "./useRenewed";

function TableProblems({ tableId }: { tableId: number }) {
  const info = useApp((s) => s.tables[tableId]);
  const { value: issues, of, stale, error } = useRenewed(tableId, info?.state, RENEW_DELAY, () => api.tableValidate(tableId));
  if (!info) return null;
  const errors = issues?.filter((i) => i.severity === "error").length ?? 0;
  // A monster file's problems name their rows in another way (lib/legacy/monsterExApi): the table's own list goes there.
  const placed = info.schemaId !== "MONX";
  const go = (path: (typeof issues & object)[number]["path"]) => {
    const valid = () => useApp.getState().tables[tableId]?.state === of && runningChange(tableId) === null;
    const focus = goTo(path, valid);
    if (focus && valid()) useApp.getState().focusTable(tableId, focus);
  };
  return (
    <>
      {!info.editable && info.readOnlyReason && (
        <p className="mb-2 flex items-start gap-2 rounded-sm border border-warn/30 bg-warn/5 px-2.5 py-2 text-xs text-text-1">
          <Lock size={13} className="mt-px shrink-0 text-warn" />
          <span><span className="font-medium text-text-0">Read-only.</span> {info.readOnlyReason}</span>
        </p>
      )}
      {info.warning && (
        <p className="mb-2 flex items-start gap-2 rounded-sm border border-warn/30 bg-warn/5 px-2.5 py-2 text-xs text-text-1">
          <TriangleAlert size={13} className="mt-px shrink-0 text-warn" /> {info.warning}
        </p>
      )}
      {error ? (
        <p className="text-xs text-err">The table could not be checked: {error}</p>
      ) : !issues ? (
        <p className="text-xs text-text-2">Checking the table…</p>
      ) : (
        <>
          <p className="mb-2 flex items-center gap-2 text-xs text-text-0">
            {errors ? <CircleAlert size={13} className="text-err" /> : issues.length ? <TriangleAlert size={13} className="text-warn" /> : <CircleCheck size={13} className="text-ok" />}
            {issues.length === 0 ? "No problems: the client would accept this table." : `${errors} error${errors === 1 ? "" : "s"}, ${issues.length - errors} warning${issues.length - errors === 1 ? "" : "s"}`}
            {stale && <span className="text-text-3">Checking again…</span>}
          </p>
          {errors > 0 && <p className="mb-2 text-2xs text-text-2">Errors block saving: the client would reject the table.</p>}
          <ul className={cx("flex flex-col gap-1", stale && "opacity-60")} aria-busy={stale}>
            {issues.map((issue, n) => {
              const row = placed && goTo(issue.path, () => true) !== null;
              return (
                <li key={n}>
                  <button
                    type="button"
                    aria-disabled={stale || !row}
                    title={!row ? "This problem names no single row" : stale ? "The table changed: checking again" : "Show this row in the table, on its field"}
                    className={cx("flex w-full items-start gap-2 rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-left text-xs", !(stale || !row) && "hover:border-line-strong hover:bg-bg-2")}
                    onClick={() => row && go(issue.path)}
                  >
                    <Badge tone={issue.severity === "error" ? "err" : "warn"}>{issue.severity}</Badge>
                    <span className="min-w-0 flex-1">
                      <span className="block text-text-1">{issue.message}</span>
                      {issue.path.length > 0 && <span className="block truncate font-mono text-2xs text-text-3">{issue.path.join(" / ")}</span>}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </>
  );
}

/** One of the other open tables: what its own check found. A press brings it to the front, where its problems are
 *  listed one by one. Checked as the front table is: when the panel opens, and a moment after the table changed. */
function OtherTable({ tabKey, tableId, title }: { tabKey: string; tableId: number; title: string }) {
  const info = useApp((s) => s.tables[tableId]);
  const { value: issues, stale, error } = useRenewed(tableId, info?.state, RENEW_DELAY, () => api.tableValidate(tableId));
  if (!info) return null;
  const errors = issues?.filter((i) => i.severity === "error").length ?? 0;
  const warnings = (issues?.length ?? 0) - errors;
  return (
    <li>
      <button
        type="button"
        title={`Bring ${title} to the front: its problems are listed here then`}
        className="flex w-full items-center gap-2 rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-left text-xs hover:border-line-strong hover:bg-bg-2"
        onClick={() => useApp.getState().activate(tabKey)}
      >
        {error ? <CircleAlert size={13} className="shrink-0 text-err" /> : !issues ? <span className="w-[13px] shrink-0" /> : errors ? <CircleAlert size={13} className="shrink-0 text-err" /> : warnings ? <TriangleAlert size={13} className="shrink-0 text-warn" /> : <CircleCheck size={13} className="shrink-0 text-ok" />}
        <span className="min-w-0 flex-1 truncate text-text-0">{title}</span>
        <span className={cx("shrink-0 text-text-2", stale && "opacity-60")} aria-busy={stale}>
          {error ? "Could not be checked" : !issues ? "Checking…" : checkWords(errors, warnings)}
          {info.state.unsaved > 0 && <span className="text-gold"> · unsaved</span>}
        </span>
      </button>
      {error && <p className="mt-1 text-2xs text-err">{error}</p>}
    </li>
  );
}

/** The open tables that are not in front, each with what its check found (rules.ts `otherTables`). */
function OtherTables({ front, className }: { front: number | null; className?: string }) {
  // The tabs as they are; the list made of them is made here, not in the selector (a new list at every look would draw without end).
  const tabs = useApp((s) => s.tabs);
  const { tables, rest } = otherTables(tabs, front);
  if (tables.length === 0) return null;
  return (
    <section className={className} aria-label="Other open tables">
      <SectionLabel className="mb-2">Other open tables</SectionLabel>
      <ul className="flex flex-col gap-1">
        {tables.map((t) => (
          <OtherTable key={t.tableId} tabKey={t.key} tableId={t.tableId} title={t.title} />
        ))}
      </ul>
      {rest > 0 && <p className="mt-2 text-2xs text-text-3">{rest === 1 ? "1 more open table is" : `${rest} more open tables are`} not checked here: bring one to the front to check it.</p>}
    </section>
  );
}

/** `archiveId`: the client whose page is in front, when no table is. */
export function ProblemsPanel({ tableId, archiveId = null }: { tableId: number | null; archiveId?: number | null }) {
  const failed = useApp((s) => s.logs.filter((l) => l.level === "error").length);
  // A table opened from a file on disk has no client (its `archiveId` is 0, which no open archive has).
  const of = useApp((s) => (tableId === null ? null : (s.tables[tableId] ?? null)));
  const client = of ? of.archiveId : archiveId;
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      {tableId !== null && (
        <>
          <SectionLabel className="mb-2">This table</SectionLabel>
          <TableProblems key={tableId} tableId={tableId} />
        </>
      )}
      {client !== null && <ClientProblems key={client} archiveId={client} entry={of ? of.entry : null} className={cx(tableId !== null && "mt-5")} />}
      <OtherTables front={tableId} className={cx((tableId !== null || client !== null) && "mt-5")} />
      <SectionLabel className={cx("mb-2", (tableId !== null || client !== null) && "mt-5")}>This run</SectionLabel>
      {failed === 0 ? (
        <p className="text-xs text-text-2">No errors in Output.</p>
      ) : (
        <div className="flex items-center gap-2 text-xs text-text-1">
          <CircleAlert size={13} className="shrink-0 text-err" />
          <span className="min-w-0 flex-1">{failed === 1 ? "1 error" : `${failed} errors`} in Output since the studio started.</span>
          <Button icon={Terminal} onClick={() => useApp.getState().setBottom(true, "logs")}>Open Output</Button>
        </div>
      )}
    </div>
  );
}
