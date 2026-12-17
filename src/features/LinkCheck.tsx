// Check links: the ids in the tables that no row has, as a list; a click opens the row. Check files (`files`): the
// models, textures and icons that the tables name and are not there, and the files no table names. Read
// only, as a job with Cancel. Loads in its own chunk.
import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Link2Off } from "lucide-react";
import { create } from "zustand";
import { api, errorMessage } from "../lib/api";
import { formatBytes, formatCount } from "../lib/format";
import { allThere, byTable, fileSums, linkFocus, linkPlace, linkRest, linkSums, perhapsUsed, type BrokenLink, type LinkCheck as Check, type LinkTable } from "../lib/links";
import { openStart, showTable, useApp } from "../stores/app";
import { Button } from "../components/ui/primitives";
import { Modal } from "../components/Modal";
import { FOLD, OperationProgress } from "./legacy/OperationUI";
import { askNpc } from "./table/npcAsk";

/** The last check of each kind of an archive: it outlives the window, so the list is there again after a row was opened, but not its client. */
const useChecks = create<{ jobs: Record<string, { id: number; of: number }>; done: Record<number, { check: Check; at: Date }> }>(() => ({ jobs: {}, done: {} }));
useApp.subscribe((now, was) => {
  if (now.archives === was.archives) return;
  const { jobs, done } = useChecks.getState();
  const kept = Object.entries(jobs).filter(([, job]) => job.of in now.archives);
  if (kept.length === Object.keys(jobs).length) return;
  const ids = new Set(kept.map(([, job]) => job.id));
  useChecks.setState({ jobs: Object.fromEntries(kept), done: Object.fromEntries(Object.entries(done).filter(([id]) => ids.has(Number(id)))) });
});
/** Heard before the first job starts, and for as long as the studio runs. */
let heard: Promise<unknown> | null = null;
const hear = () =>
  (heard ??= listen<{ jobId: number; check: Check }>("link-check", ({ payload }) =>
    useChecks.setState((s) => ({ done: { ...s.done, [payload.jobId]: { check: payload.check, at: new Date() } } })),
  ).catch((e) => {
    heard = null;
    throw e;
  }));

/** Opens the table and asks how the NPC numbers of the line's type are repaired (table/NpcNumbers.tsx). */
async function repair(table: LinkTable, link: BrokenLink): Promise<void> {
  const tableId = await open(table, link, undefined); // no row: the question covers it
  if (tableId === null || !link.npc) return; // not opened, which was said
  askNpc({ tableId, about: link.npc.wrong, kind: link.npc.kind });
}

async function open(table: LinkTable, link: BrokenLink, focus: ReturnType<typeof linkFocus>): Promise<number | null> {
  const start = openStart();
  const { tables, archives, openTable, focusTable } = useApp.getState();
  const there = table.tableId === null ? undefined : tables[table.tableId];
  // Only its number finds a row without a key, so the row must still be the one that was checked.
  const still = async (tableId: number) => {
    const same = link.held === null || (await invoke<boolean>("link_row_is", { tableId, path: link.path, was: link.held }));
    if (!same) throw new Error(`${table.title} changed since the check: check again`);
  };
  if (there) {
    await still(there.tableId);
    showTable(there, start, true, undefined, undefined, focus);
    return there.tableId;
  }
  const archive = table.archiveId !== null && table.archiveId in archives ? table.archiveId : null;
  if (archive === null) throw new Error(`${table.title} was closed since the check: check again`);
  if (link.held === null || !focus) return openTable(archive, table.entry, focus, undefined, undefined, start);
  const tableId = await openTable(archive, table.entry, undefined, undefined, undefined, start);
  if (tableId === null) return null;
  await still(tableId);
  focusTable(tableId, focus);
  return tableId;
}

/** What a reference leads to, by the backend's name for it. */
const TARGET_LABEL: Record<string, string> = {
  item: "Item", monster: "Monster", npc: "NPC", quest: "Quest", playerSkill: "Player skill",
  npcSkill: "NPC skill", set: "Set", costume: "Costume", map: "Map", message: "Message",
};

export default function LinkCheck({ archiveId, files = false, onClose }: { archiveId: number; files?: boolean; onClose: () => void }) {
  const command = files ? "files_check_client" : "links_check_client";
  const of = `${command} ${archiveId}`;
  const name = useApp((s) => s.archives[archiveId]?.client?.name ?? "");
  const jobId = useChecks((s) => s.jobs[of]?.id);
  const last = useChecks((s) => (jobId === undefined ? undefined : s.done[jobId]));
  const check = last?.check;
  const job = useApp((s) => (jobId === undefined ? undefined : s.jobs[jobId]));
  const [problem, setProblem] = useState<string | null>(null);
  const finished = job?.finished;
  const running = jobId !== undefined && !check && !finished;

  const starting = useRef(false); // a double click starts one check
  const start = async () => {
    if (starting.current) return;
    starting.current = true;
    setProblem(null);
    try {
      await hear();
      const id = await invoke<number>(command, { id: archiveId });
      useChecks.setState(({ jobs, done }) => {
        const kept = { ...done };
        if (jobs[of]) delete kept[jobs[of].id];
        return { jobs: { ...jobs, [of]: { id, of: archiveId } }, done: kept };
      });
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      starting.current = false;
    }
  };
  // Closed first: a table opens behind a window that is still there.
  const go = (table: LinkTable, link: BrokenLink, to: (table: LinkTable, link: BrokenLink) => Promise<unknown> = (t, l) => open(t, l, linkFocus(l))) => {
    onClose();
    window.setTimeout(() => void to(table, link).catch((e) => useApp.getState().toast("error", errorMessage(e))), 0);
  };

  const rest = check && linkRest(check);
  const perhaps = check && perhapsUsed(check);
  const fine = check && allThere(check, files);
  return (
    <Modal
      title={`Check ${files ? "files" : "links"} of ${name}`}
      width={760}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose} title={running ? "The check goes on under Jobs" : undefined}>Close</Button>
          {running ? (
            <Button tone="danger" onClick={() => void api.jobCancel(jobId)}>Cancel the check</Button>
          ) : (
            <Button tone="primary" icon={Link2Off} onClick={() => void start()}>{jobId === undefined ? "Check" : "Check again"}</Button>
          )}
        </>
      }
    >
      <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
        <p className="text-xs text-text-2">
          {files
            ? `Looks for models, textures and icons that this client's tables name and that are not there, and for files in the model folders that no table names. The cloak lists are not looked at.`
            : `Looks for ids of items, skills, monsters, NPCs, quests and more that no row has, and for wrong NPC numbers, in this client's own tables.`}{" "}
          An open table is read with your unsaved changes. Nothing is written.
        </p>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {jobId !== undefined && !check && (
          <OperationProgress label={files ? "Check files" : "Check links"} job={job}>{finished ? finished.message : "Reading the tables…"}</OperationProgress>
        )}
        {check && (
          <>
            <p className="text-sm font-medium text-text-0 tabular" aria-live="polite">{files ? fileSums(check) : linkSums(check)} <span className="text-xs text-text-2">(checked at {last.at.toLocaleTimeString()})</span></p>
            {fine && <p className="text-xs text-ok">{fine}</p>}
            {rest && <p className="text-xs text-warn">{rest}</p>}
            {byTable(check).map(({ table, links }, i) => (
              <details key={i} open={check.tables.length === 1} className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-warn">{table.title} ({formatCount(table.found)})</summary>
                {table.found > links.length && <p className="mt-1 text-xs text-text-2">The first {formatCount(links.length)} are listed.</p>}
                <ul className="mt-2 flex flex-col divide-y divide-line">
                  {links.map((link, n) => (
                    <li key={n}>
                      <button type="button" title="Open the row" onClick={() => go(table, link)} className="block w-full rounded-xs px-1.5 py-1.5 text-left text-xs hover:bg-bg-3">
                        <span className="font-medium text-text-0">{link.name ?? link.key ?? ""}</span> <span className="text-text-2">{linkPlace(link.path)}</span>
                        <span className="block break-words text-text-2">{link.why}</span>
                      </button>
                      {link.npc && <Button className="mb-2 ml-1.5" onClick={() => go(table, link, repair)}>{link.npc.wrong === "gap" ? "Repair the gap…" : link.npc.wrong === "twin" ? "Repair the double number…" : "Repair the numbers…"}</Button>}
                      {link.files.length > 0 && (
                        <details className="mb-1 ml-3 text-xs">
                          <summary className="cursor-pointer text-text-2">The files ({formatCount(link.filesFound)})</summary>
                          {link.filesFound > link.files.length && <p className="mt-1 text-text-2">The first {formatCount(link.files.length)} are listed.</p>}
                          <ul className="mt-1 flex flex-col gap-0.5">
                            {link.files.map((f) => <li key={f} className="font-mono break-all text-text-1" data-selectable>{f}</li>)}
                          </ul>
                        </details>
                      )}
                    </li>
                  ))}
                </ul>
              </details>
            ))}
            {check.idleFound > 0 && (
              <details className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-text-1">Not there, but no item, monster or NPC uses them ({formatCount(check.idleFound)})</summary>
                <p className="mt-1 text-xs text-text-2">
                  A list names these files in rows that nothing draws. They are not counted above.{perhaps && ` ${perhaps}`}
                  {check.idleFound > check.idle.length && ` The first ${formatCount(check.idle.length)} are listed.`}
                </p>
                <ul className="mt-1 flex flex-col gap-0.5 text-xs">
                  {check.idle.map((f) => (
                    <li key={f.name} className="font-mono break-all text-text-1" data-selectable>{f.name} <span className="text-text-3">in {f.list}</span></li>
                  ))}
                </ul>
              </details>
            )}
            {check.unusedFound > 0 && (
              <details className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-text-1">Not used by a table ({formatCount(check.unusedFound)})</summary>
                <p className="mt-1 text-xs text-text-2">
                  The game&apos;s code can also load a file by its name: this does not say that a file is not needed.{perhaps && ` ${perhaps}`}
                  {check.unusedFound > check.unused.length && ` The first ${formatCount(check.unused.length)} are listed.`}
                </p>
                <ul className="mt-1 flex flex-col gap-0.5 text-xs">
                  {check.unused.map((f) => (
                    <li key={`${f.archiveId}-${f.entry}`} className="font-mono break-all text-text-1" data-selectable>{f.name} <span className="text-text-3">{formatBytes(f.size)}</span></li>
                  ))}
                </ul>
              </details>
            )}
            {check.notChecked.length + check.unread.length > 0 && (
              <details className={FOLD}>
                <summary className="cursor-pointer text-sm font-medium text-text-2">Not checked</summary>
                <ul className="mt-1 flex flex-col gap-1 text-xs text-text-2">
                  {check.notChecked.map(({ target, links }) => (
                    <li key={target}>
                      {TARGET_LABEL[target] ?? target}: {formatCount(links)} {links === 1 ? "link" : "links"}. {target === "map" ? "A map without a name can still be there." : "The table they lead to was not found."}
                    </li>
                  ))}
                  {check.unread.map((u) => (
                    <li key={u.title}><span className="font-mono break-all text-text-1">{u.title}</span>: {u.why}</li>
                  ))}
                </ul>
              </details>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
