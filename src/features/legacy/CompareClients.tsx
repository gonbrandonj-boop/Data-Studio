// Compare with another client: which tables and item files two open old clients do not have alike. A table that
// differs opens here beside the other client's, in the list that takes its values line by line; neither client is
// written. The comparison is a job with Cancel. Loads in its own chunk.
import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { FolderOpen, GitCompare } from "lucide-react";
import { create } from "zustand";
import { api, errorMessage } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW, OperationProgress, OperationNote } from "./OperationUI";
import { startCompare } from "../table/compared";
import { openBeside } from "./actions";
import { clientTitle } from "./clients";
import { HOWS, clientSums, filesOf, opens, type ClientDifference, type Compared } from "./compareWords";

/** The last comparison of each client: it outlives the window, so the list is there again after a table was opened. */
const useRuns = create<{ runs: Record<number, { there: number; jobId: number }>; done: Record<number, Compared> }>(() => ({ runs: {}, done: {} }));
/** Heard before the first job starts, and for as long as the studio runs. */
let heard: Promise<unknown> | null = null;
const hear = () =>
  (heard ??= listen<{ jobId: number; check: Compared }>("clients-compared", ({ payload }) =>
    useRuns.setState((s) => ({ done: { ...s.done, [payload.jobId]: payload.check } })),
  ).catch((e) => {
    heard = null;
    throw e;
  }));

async function open(here: number, there: number, file: ClientDifference, [own, index]: Compared["index"]): Promise<void> {
  const { openTable } = useApp.getState();
  await invoke("legacy_compare_still", { clients: [[here, own], [there, index]] }); // else the numbers can name other files
  if (file.here === null) return void (file.there !== null && (await openTable(there, file.there)));
  const tableId = await openTable(here, file.here);
  if (tableId !== null && file.there !== null && file.how === "changed") await startCompare(tableId, { entry: { archiveId: there, entry: file.there, index, own } });
}

export default function CompareClients({ archiveId, onClose }: { archiveId: number; onClose: () => void }) {
  const archives = useApp((s) => s.archives);
  const others = Object.values(archives).filter((a) => a.client && a.id !== archiveId);
  const run = useRuns((s) => s.runs[archiveId]);
  const last = run && run.there in archives ? run : undefined; // a closed client's list opens nothing any more
  const [picked, setPicked] = useState<number | null>(last?.there ?? null);
  const there = others.find((a) => a.id === picked) ?? (others.length === 1 ? others[0] : undefined);
  const shown = last && last.there === there?.id ? last : undefined;
  const found = useRuns((s) => (shown ? s.done[shown.jobId] : undefined));
  const job = useApp((s) => (shown ? s.jobs[shown.jobId] : undefined));
  const [problem, setProblem] = useState<string | null>(null);
  const finished = job?.finished;
  const running = shown !== undefined && !found && !finished;

  const starting = useRef(false); // a double click starts one comparison
  const start = async () => {
    if (!there || starting.current) return;
    starting.current = true;
    setProblem(null);
    try {
      await hear();
      const jobId = await invoke<number>("legacy_compare_clients", { here: archiveId, there: there.id });
      useRuns.setState(({ runs, done }) => {
        const kept = { ...done };
        if (runs[archiveId]) delete kept[runs[archiveId].jobId];
        return { runs: { ...runs, [archiveId]: { there: there.id, jobId } }, done: kept };
      });
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      starting.current = false;
    }
  };
  // Closed first: a table opens behind a window that is still there.
  const go = (file: ClientDifference) => {
    if (!there || !found) return;
    onClose();
    window.setTimeout(() => void open(archiveId, there.id, file, found.index).catch((e) => useApp.getState().toast("error", errorMessage(e))), 0);
  };
  const add = async () => {
    const id = await openBeside();
    if (id !== null) setPicked(id);
  };

  return (
    <Modal
      title={`Compare ${archives[archiveId]?.client?.name ?? ""} with another client`}
      width={760}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose} title={running ? "The comparison goes on under Jobs" : undefined}>Close</Button>
          {running ? (
            <Button tone="danger" onClick={() => void api.jobCancel(shown.jobId)}>Cancel the comparison</Button>
          ) : (
            <Button tone="primary" icon={GitCompare} disabled={!there} onClick={() => void start()}>{found ? "Compare again" : "Compare"}</Button>
          )}
        </>
      }
    >
      <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
        <OperationNote icon={GitCompare} title="Read-only comparison">
          Compare tables and files in both Item folders, including unsaved changes. Both clients stay unchanged.
        </OperationNote>
        <fieldset disabled={running} className="flex flex-col gap-1.5">
          <legend className="mb-1.5 text-sm font-medium text-text-0">Compare with</legend>
          {others.map((a) => (
            <label key={a.id} className={CHOICE_ROW} title={a.path}>
              <input type="radio" name="other-client" checked={there?.id === a.id} onChange={() => setPicked(a.id)} />
              <span className="min-w-0"><span className="block truncate font-medium">{clientTitle(a.path)}</span><span className="block truncate font-mono text-2xs text-text-2">{a.path}</span></span>
            </label>
          ))}
          {others.length === 0 && <p className="text-xs text-text-2">No other client is open.</p>}
          <div><Button icon={FolderOpen} onClick={() => void add()}>Open another client…</Button></div>
        </fieldset>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {shown && !found && (
          <>
            <OperationProgress label="Compare clients" job={job}>
              {finished ? finished.message : "Reading the two clients…"}
            </OperationProgress>
          </>
        )}
        {found && (
          <>
            <p className="pt-1 text-[17px] font-semibold tracking-tight text-text-0 tabular" aria-live="polite">{clientSums(found)}</p>
            <p className="text-xs text-text-2">These results reflect the files when the comparison began. Compare again after edits.</p>
            {HOWS.map(({ how, label, hint, count }) =>
              count(found) === 0 ? null : (
                <details key={how} open={how === "changed"} className="rounded-sm border border-line bg-bg-1 px-3 py-2.5 open:bg-[var(--raised)]">
                  <summary className="cursor-pointer text-sm font-medium text-text-1 hover:text-text-0">{label} ({formatCount(count(found))})</summary>
                  <p className="mt-1 text-xs text-text-2">
                    {hint}
                    {count(found) > filesOf(found, how).length && ` The first ${formatCount(filesOf(found, how).length)} are listed.`}
                  </p>
                  <ul className="mt-2 flex flex-col divide-y divide-line text-xs">
                    {filesOf(found, how).map((f) => (
                      <li key={f.path} className="font-mono break-all">
                        {opens(f) ? (
                          <button type="button" onClick={() => go(f)} className="w-full rounded-xs px-1.5 py-1.5 text-left text-text-0 hover:bg-bg-3 hover:text-gold">{f.path}</button>
                        ) : (
                          <span className="block px-1.5 py-1.5 text-text-2" data-selectable>{f.path}</span>
                        )}
                      </li>
                    ))}
                  </ul>
                </details>
              ),
            )}
            {found.twins.length > 0 && (
              <details className="rounded-sm border border-line bg-bg-1 px-3 py-2.5 open:bg-[var(--raised)]">
                <summary className="cursor-pointer text-sm font-medium text-text-1 hover:text-text-0">More than one file of a name ({formatCount(found.twins.length)})</summary>
                <p className="mt-1 text-xs text-text-2">The last one was compared: it is the one the game reads.</p>
                <ul className="mt-1 text-xs text-text-1">
                  {found.twins.map(({ path, here }) => <li key={`${here}${path}`} className="break-all" data-selectable><span className="font-mono">{path}</span> in {here ? "this client" : "the other client"}</li>)}
                </ul>
              </details>
            )}
            {found.unread.length > 0 && (
              <details className="rounded-sm border border-line bg-bg-1 px-3 py-2.5 open:bg-[var(--raised)]">
                <summary className="cursor-pointer text-sm text-warn">Did not open as a table ({formatCount(found.unread.length)})</summary>
                <p className="mt-1 text-xs text-text-2">Only the bytes of these files were compared.</p>
                <ul className="mt-1 text-xs text-text-1">{found.unread.map((path) => <li key={path} className="font-mono break-all" data-selectable>{path}</li>)}</ul>
              </details>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
