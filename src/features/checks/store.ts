// The checks of a client's tables (lib/links.ts `CheckKind`): the last one of each kind of each open client, started
// here and heard when its job ends, and how a line of one opens its row. The window that lists a check (LinkCheck.tsx)
// and the drawer's Problems (drawer/ClientProblems.tsx) read the same ones.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { CHECK_COMMAND, linkFocus, type BrokenLink, type CheckKind, type LinkCheck, type LinkTable } from "../../lib/links";
import { openStart, showTable, useApp } from "../../stores/app";

/** The last check of each kind of an archive: it outlives the window, so the list is there again after a row was opened, but not its client. */
export const useChecks = create<{ jobs: Record<string, { id: number; of: number }>; done: Record<number, { check: LinkCheck; at: Date }> }>(() => ({ jobs: {}, done: {} }));
useApp.subscribe((now, was) => {
  if (now.archives === was.archives) return;
  const { jobs, done } = useChecks.getState();
  const kept = Object.entries(jobs).filter(([, job]) => job.of in now.archives);
  if (kept.length === Object.keys(jobs).length) return;
  const ids = new Set(kept.map(([, job]) => job.id));
  useChecks.setState({ jobs: Object.fromEntries(kept), done: Object.fromEntries(Object.entries(done).filter(([id]) => ids.has(Number(id)))) });
});

/** What names the check of `kind` of the client `archiveId` among the jobs. */
export const checkKey = (kind: CheckKind, archiveId: number): string => `${CHECK_COMMAND[kind]} ${archiveId}`;

/** Heard before the first job starts, and for as long as the studio runs. */
let heard: Promise<unknown> | null = null;
const hear = () =>
  (heard ??= listen<{ jobId: number; check: LinkCheck }>("link-check", ({ payload }) =>
    useChecks.setState((s) => ({ done: { ...s.done, [payload.jobId]: { check: payload.check, at: new Date() } } })),
  ).catch((e) => {
    heard = null;
    throw e;
  }));

/** Starts the check as a job; the one before it of the same kind and client is forgotten. Throws what the start said. */
export async function startCheck(kind: CheckKind, archiveId: number): Promise<void> {
  await hear();
  const id = await invoke<number>(CHECK_COMMAND[kind], { id: archiveId });
  const of = checkKey(kind, archiveId);
  useChecks.setState(({ jobs, done }) => {
    const kept = { ...done };
    if (jobs[of]) delete kept[jobs[of].id];
    return { jobs: { ...jobs, [of]: { id, of: archiveId } }, done: kept };
  });
}

/** Opens the table of a line and shows its row, on the line's field; the table's id, or null when it did not open
 *  (which was said). `focus` undefined: no row is shown. Throws when the table changed or was closed since the check. */
export async function openLine(table: LinkTable, link: BrokenLink, focus: ReturnType<typeof linkFocus> = linkFocus(link)): Promise<number | null> {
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
