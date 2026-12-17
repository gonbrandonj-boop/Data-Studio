// "Code pages of open tables…": for each open table the code page its texts fit, and one page chosen for several
// of them at once. Nothing is chosen or ticked beforehand. Only how the texts are shown and typed changes, no file.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage } from "../../lib/api";
import { tableTitle, useApp } from "../../stores/app";
import { Button, cx, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { adviceWords, changedWords, misfits, missing, type PageAdvice, type PageChange } from "./pageAdvice";

/** The last change of several tables, for its Undo and Redo, also when the window is opened again. */
type Last = { was: [number, string][]; now: [number, string][]; undone: boolean };
let kept: Last | null = null;

export default function CodePages({ onClose }: { onClose: () => void }) {
  const tables = useApp((s) => s.tables);
  const tabs = useApp((s) => s.tabs);
  const archives = useApp((s) => s.archives);
  const [pages, setPages] = useState<[string, string][]>([]);
  const [list, setList] = useState<PageAdvice[]>([]);
  // What is being done, or what a change did: read out by a screen reader.
  const [status, setStatus] = useState("");
  const [reading, setReading] = useState(true);
  const [ticked, setTicked] = useState<ReadonlySet<number>>(new Set());
  const [page, setPage] = useState("");
  const [done, setDone] = useState<ReadonlyMap<number, string | null>>(new Map());
  const [last, setLast] = useState(kept);
  useEffect(() => void (kept = last), [last]);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    const failed = (e: unknown) => live && setProblem(errorMessage(e));
    api.projectCodePages().then((p) => live && setPages(p), failed);
    const read = async () => {
      const { tables, tabs } = useApp.getState();
      const ids = Object.keys(tables).map(Number);
      for (const [i, tableId] of ids.entries()) {
        setStatus(`Reading ${tabs.find((t) => t.tableId === tableId)?.title ?? tableTitle(tables[tableId]!)} (${i + 1} of ${ids.length})…`);
        const said = await invoke<PageAdvice | null>("table_page_advice", { tableId });
        if (!live) return;
        if (said) setList((l) => [...l, said]);
      }
    };
    setList([]);
    read().catch(failed).finally(() => live && (setStatus(""), setReading(false)));
    return () => void (live = false);
  }, []);

  const name = (label: string) => pages.find(([l]) => l === label)?.[1] ?? label;
  // A table closed meanwhile is gone from the list.
  const shown = list.filter((a) => tables[a.tableId]);
  const free = shown.filter((a) => !a.fixed).map((a) => a.tableId);
  const chosen = free.filter((id) => ticked.has(id));
  const tick = (ids: number[], on: boolean) => setTicked((t) => new Set(on ? [...t, ...ids] : [...t].filter((id) => !ids.includes(id))));

  const change = async () => {
    setBusy(true);
    setProblem(null);
    setStatus("Changing…");
    try {
      const said = await invoke<PageChange[]>("table_set_pages", { tableIds: chosen, label: page });
      useApp.getState().setCodePageAll(page, said.filter((c) => c.why === null).map((c) => c.tableId));
      setDone(new Map(said.map((c) => [c.tableId, c.why])));
      setStatus(changedWords(said));
      const ids = said.filter((c) => c.why === null && tables[c.tableId]?.codePage !== page).map((c) => c.tableId);
      if (ids.length) setLast({ was: ids.map((id) => [id, tables[id]!.codePage]), now: ids.map((id) => [id, page]), undone: false });
    } catch (e) {
      setStatus("");
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  /** The change goes back, or comes back, in every table of it or in none. */
  const step = async ({ was, now, undone }: Last) => {
    const pages = undone ? now : was;
    setBusy(true);
    setProblem(null);
    setStatus("Changing…");
    try {
      await invoke("table_put_pages", { pages });
      for (const [id, label] of pages) useApp.getState().setCodePageAll(label, [id]);
      setLast({ was, now, undone: !undone });
      setDone(new Map());
      setStatus(`${undone ? "Changed again" : "Undone"} in ${pages.length} table${pages.length === 1 ? "" : "s"}.`);
    } catch (e) {
      setStatus("");
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const reason = reading ? "The texts are still being read" : missing(page, chosen.length);
  return (
    <Modal
      title="Code pages of open tables"
      width={860}
      onClose={onClose}
      footer={
        <>
          {last && <Button tone="ghost" disabled={busy || reading} onClick={() => void step(last)}>{last.undone ? "Redo the change" : "Undo the change"}</Button>}
          <select aria-label="Code page for the ticked tables" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none" value={page} onChange={(e) => setPage(e.target.value)}>
            <option value="">Choose a code page</option>
            {pages.map(([label, words]) => <option key={label} value={label}>{words}</option>)}
          </select>
          <WithReason reason={reason}>
            <Button tone="primary" disabled={busy || reason !== null} onClick={() => void change()}>{`Change ${chosen.length} table${chosen.length === 1 ? "" : "s"}`}</Button>
          </WithReason>
          <Button tone="ghost" onClick={onClose}>Close</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm">
        <p className="text-text-1">
          A file does not say which code page its texts were written in. Below is what the texts of each open table fit. This is only a suggestion: tick the tables, choose a page and change them. No byte of a file changes, only how texts are shown and typed.
        </p>
        <p className="text-xs text-text-2">The choice holds while a table is open. A table opened later takes the project&rsquo;s code page.</p>
        {problem && <p role="alert" className="break-words text-err">{problem}</p>}
        <p role="status" className="min-h-5 break-words text-text-1">{status}</p>
        {!reading && !problem && !shown.length && <p className="text-text-1">No open table has texts that need a code page.</p>}
        {free.length > 1 && (
          <label className="flex items-center gap-3 px-3 text-text-1">
            <input type="checkbox" checked={chosen.length === free.length} onChange={(e) => tick(free, e.target.checked)} />
            All {free.length} tables
          </label>
        )}
        {shown.length > 0 && (
          <ul className="divide-y divide-line rounded-sm border border-line bg-bg-1">
            {shown.map((a) => {
              const info = tables[a.tableId]!;
              const why = done.get(a.tableId);
              return (
                <li key={a.tableId}>
                  <label className="flex items-start gap-3 px-3 py-2">
                    <input type="checkbox" className="mt-1" disabled={a.fixed || busy} checked={!a.fixed && ticked.has(a.tableId)} onChange={(e) => tick([a.tableId], e.target.checked)} />
                    <span className="min-w-0 flex-1">
                      <span className="flex justify-between gap-3">
                        <span className="min-w-0 break-words text-text-0" title={info.file ?? archives[info.archiveId]?.path}>{tabs.find((t) => t.tableId === a.tableId)?.title ?? tableTitle(info)}</span>
                        <span className={cx("shrink-0 text-xs", misfits(a, info.codePage) ? "text-warn" : "text-text-1")}>Now {name(info.codePage)}</span>
                      </span>
                      <span className="block text-xs break-words text-text-1">{adviceWords(a, name)}</span>
                      {a.fixed && <span className="block text-xs text-text-2">A file on your disk keeps the page it was opened with. For another one, choose the project&rsquo;s code page, close the file and open it again.</span>}
                      {why && <span className="block text-xs break-words text-err">Not changed: {why}.</span>}
                      {why === null && <span className="block text-xs text-ok">Changed.</span>}
                    </span>
                  </label>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </Modal>
  );
}
