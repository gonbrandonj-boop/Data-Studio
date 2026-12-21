// Problems: why the table in front cannot be changed, what it was opened with, what the client would refuse in it
// (the table's own Validate), what the checks of its whole client found (ClientProblems.tsx), and the errors in
// Output. A click on a problem goes to its row, on its field.
import { CircleAlert, CircleCheck, Lock, Terminal, TriangleAlert } from "lucide-react";
import { api } from "../../lib/api";
import { Badge, Button, SectionLabel, cx } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { RENEW_DELAY } from "../table/issueList";
import { runningChange } from "../table/pending";
import { ClientProblems } from "./ClientProblems";
import { goTo } from "./rules";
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
