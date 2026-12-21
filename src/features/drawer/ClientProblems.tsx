// Problems of a client: the three checks of its tables (checks/store.ts), each with what its last run found and a
// button that runs it. Beside a table: the lines that are in that table. Beside the client's own page: the lines by
// table. A click on a line opens its row, on its field. Nothing is checked until asked: a check reads every table.
import { useRef, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { allThere, byTable, CHECK_KINDS, linesIn, linkPlace, sumsOf, type BrokenLink, type CheckKind, type LinkCheck, type LinkTable } from "../../lib/links";
import { Badge, Button, SectionLabel, cx } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { checkKey, openLine, startCheck, useChecks } from "../checks/store";
import { CHECK_NAME, CHECK_WHAT, elsewhere, firstLines } from "./clientChecks";

const open = (table: LinkTable, link: BrokenLink) => void openLine(table, link).catch((e) => useApp.getState().toast("error", errorMessage(e)));

function Lines({ table, links }: { table: LinkTable; links: BrokenLink[] }) {
  const { shown, rest } = firstLines(links, table.found);
  return (
    <>
      <ul className="mt-1 flex flex-col gap-1">
        {shown.map((link, n) => (
          <li key={n}>
            <button type="button" title="Open the row" onClick={() => open(table, link)} className="block w-full rounded-sm border border-line bg-bg-0 px-2.5 py-1.5 text-left text-xs hover:border-line-strong hover:bg-bg-2">
              {link.severity && <Badge tone={link.severity === "error" ? "err" : "warn"}>{link.severity}</Badge>}{link.severity && " "}
              <span className="font-medium text-text-0">{link.name ?? link.key ?? ""}</span> <span className="text-text-3">{linkPlace(link.path)}</span>
              <span className="block break-words text-text-1">{link.why}</span>
              {link.filesFound > 0 && <span className="block text-text-3">{formatCount(link.filesFound)} {link.filesFound === 1 ? "file" : "files"}: the client's page lists them under Check files</span>}
            </button>
          </li>
        ))}
      </ul>
      {rest && <p className="mt-1 text-2xs text-text-3">{rest}</p>}
    </>
  );
}

function Found({ check, kind, archiveId, entry }: { check: LinkCheck; kind: CheckKind; archiveId: number; entry: number | null }) {
  const fine = allThere(check, kind);
  const skipped = check.unread.length;
  const here = entry === null ? null : linesIn(check, archiveId, entry);
  return (
    <>
      <p className="mt-1 text-xs text-text-1 tabular">{sumsOf(check, kind)}</p>
      {fine && <p className="text-xs text-ok">{fine}</p>}
      {skipped > 0 && <p className="text-2xs text-warn" title={check.unread.map((u) => `${u.title}: ${u.why}`).join("\n")}>{formatCount(skipped)} {skipped === 1 ? "table was" : "tables were"} not checked (hover for why).</p>}
      {entry !== null ? (
        <>
          {here ? <Lines {...here} /> : check.tables.length > 0 && <p className="mt-1 text-xs text-text-2">Nothing of it is in this table.</p>}
          {elsewhere(check, here?.table ?? null) && <p className="mt-1 text-2xs text-text-3">{elsewhere(check, here?.table ?? null)}</p>}
        </>
      ) : (
        byTable(check).map(({ table, links }, i) => (
          <details key={i} className="mt-1 rounded-sm border border-line bg-bg-1 px-2 py-1" open={check.tables.length === 1}>
            <summary className="cursor-pointer text-xs font-medium text-text-0">{table.title} <span className="text-text-3 tabular">({formatCount(table.found)})</span></summary>
            <Lines table={table} links={links} />
          </details>
        ))
      )}
    </>
  );
}

function Check({ kind, archiveId, entry }: { kind: CheckKind; archiveId: number; entry: number | null }) {
  const of = checkKey(kind, archiveId);
  const jobId = useChecks((s) => s.jobs[of]?.id);
  const last = useChecks((s) => (jobId === undefined ? undefined : s.done[jobId]));
  const job = useApp((s) => (jobId === undefined ? undefined : s.jobs[jobId]));
  const [problem, setProblem] = useState<string | null>(null);
  const running = jobId !== undefined && !last && !job?.finished;
  const starting = useRef(false); // a double click starts one check
  const start = async () => {
    if (starting.current) return;
    starting.current = true;
    setProblem(null);
    try {
      await startCheck(kind, archiveId);
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      starting.current = false;
    }
  };
  return (
    <section aria-label={CHECK_NAME[kind]} className={cx("border-t border-line py-2.5 first:border-t-0 first:pt-0")}>
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="text-xs font-medium text-text-0">{CHECK_NAME[kind]}</p>
          <p className="text-2xs text-text-3" title={last ? "What changed since then shows after the next check." : undefined}>{last ? `As it was at ${last.at.toLocaleTimeString()}` : CHECK_WHAT[kind]}</p>
        </div>
        {running ? (
          <Button tone="ghost" onClick={() => jobId !== undefined && void api.jobCancel(jobId)}>Cancel</Button>
        ) : (
          <Button onClick={() => void start()}>{jobId === undefined ? "Check" : "Check again"}</Button>
        )}
      </div>
      {problem && <p role="alert" className="mt-1 text-xs break-words text-err">{problem}</p>}
      {running && <p className="mt-1 text-xs text-text-2" aria-live="polite">Reading the tables…{job && job.total > 0 ? ` ${formatCount(job.done)} of ${formatCount(job.total)}` : ""}</p>}
      {!running && !last && job?.finished && <p className="mt-1 text-xs text-text-2">{job.finished.message}</p>}
      {last && <Found check={last.check} kind={kind} archiveId={archiveId} entry={entry} />}
    </section>
  );
}

/** The checks of the client `archiveId`; `entry`: the table in front, whose lines are shown, or null on the client's page. */
export function ClientProblems({ archiveId, entry, className }: { archiveId: number; entry: number | null; className?: string }) {
  const name = useApp((s) => s.archives[archiveId]?.client?.name);
  if (name === undefined) return null; // not an old client: no check reads it
  return (
    <>
      <SectionLabel className={cx("mb-2", className)}>{entry === null ? "This client" : `The whole client (${name})`}</SectionLabel>
      {CHECK_KINDS.map((kind) => <Check key={kind} kind={kind} archiveId={archiveId} entry={entry} />)}
    </>
  );
}
