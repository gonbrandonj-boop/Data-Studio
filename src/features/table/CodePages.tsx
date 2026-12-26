// "Code pages of open tables…": the page of each open client (Automatic, or one chosen for it and kept with it), for
// each open table the code page its texts fit and where the one it has came from, and one page chosen for several
// tables at once. Nothing is chosen or ticked beforehand. Only how the texts are shown and typed changes, no file.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type PageFrom } from "../../lib/api";
import { tableTitle, useApp } from "../../stores/app";
import { Button, cx, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { clientTitle } from "../legacy/clients";
import { AUTOMATIC, adviceWords, changedWords, clientWords, fromWords, misfits, missing, rolledBack, sampleLines, steppedPages, stillOpen, withSince, type ClientPage, type LastChange, type PageAdvice, type PageChange } from "./pageAdvice";

/** The last change of several tables, for its Undo and Redo, also when the window is opened again. */
let kept: LastChange | null = null;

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
  /** Keeps the change for Undo as soon as it is made, also when this window went away meanwhile. */
  const keep = (next: LastChange | null) => {
    kept = next;
    setLast(next);
  };
  // With every table of the change closed there is nothing left to undo.
  const over = !!last && !stillOpen(last, (id) => !!tables[id]).change;
  useEffect(() => {
    if (over) keep(null);
  }, [over]);
  const [busy, setBusy] = useState(false);
  // While a change is made the window stays: what it did is said here.
  const close = () => {
    if (!busy) onClose();
  };
  const [problem, setProblem] = useState<string | null>(null);
  // The open clients that have a table open, each with its page.
  const [clients, setClients] = useState<ReadonlyMap<number, ClientPage>>(new Map());
  useEffect(() => {
    let live = true;
    const failed = (e: unknown) => live && setProblem(errorMessage(e));
    api.projectCodePages().then((p) => live && setPages(p), failed);
    const ids = [...new Set(Object.values(useApp.getState().tables).filter((t) => !t.file && t.archiveId !== 0).map((t) => t.archiveId))];
    for (const id of ids) {
      // An archive that is no old client has no page of its own, and is left out.
      invoke<ClientPage>("legacy_client_page", { id }).then((p) => live && setClients((c) => new Map(c).set(id, p)), () => undefined);
    }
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

  /** The client's page: one chosen and kept with it, or Automatic (`""`). Its open tables without edits follow. */
  const chooseClient = async (id: number, label: string) => {
    setBusy(true);
    setProblem(null);
    setStatus("Changing…");
    try {
      const said = await invoke<ClientPage>("legacy_client_page_set", { id, label: label || null });
      setClients((c) => new Map(c).set(id, said));
      // With Automatic each table may take the page of its own texts: each is asked what it has now.
      const now = await Promise.all(said.changed.map((tableId) => api.tableInfo(tableId).catch(() => null)));
      for (const info of now) if (info) useApp.getState().setCodePageAll(info.codePage, [info.tableId], info.pageFrom, info.pageUnsure);
      setDone(new Map());
      keep(null);
      setStatus(said.kept ?? `Changed. ${said.changed.length} open table${said.changed.length === 1 ? "" : "s"} of the client took the page.`);
    } catch (e) {
      setStatus("");
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  /** The tables given back to Automatic: none keeps a page chosen for it, and each is asked what it has now. */
  const automatic = async (ids: number[]): Promise<PageChange[]> => {
    const said = await invoke<PageChange[]>("table_reset_pages", { tableIds: ids });
    const now = await Promise.all(said.filter((c) => c.why === null).map((c) => api.tableInfo(c.tableId).catch(() => null)));
    for (const info of now) if (info) useApp.getState().setCodePageAll(info.codePage, [info.tableId], info.pageFrom, info.pageUnsure);
    return said;
  };

  const change = async () => {
    setBusy(true);
    setProblem(null);
    setStatus("Changing…");
    try {
      const auto = page === AUTOMATIC;
      const said = auto ? await automatic(chosen) : await invoke<PageChange[]>("table_set_pages", { tableIds: chosen, label: page });
      if (!auto) useApp.getState().setCodePageAll(page, said.filter((c) => c.why === null).map((c) => c.tableId), "table");
      setDone(new Map(said.map((c) => [c.tableId, c.why ?? (c.notKept ? `kept:${c.notKept}` : null)])));
      setStatus(changedWords(said));
      // What each table has now: for Automatic, what the studio gave it. One closed meanwhile has nothing to undo.
      const after = useApp.getState().tables;
      const ids = said.filter((c) => c.why === null && tables[c.tableId] && after[c.tableId] && (tables[c.tableId]?.codePage !== after[c.tableId]?.codePage || tables[c.tableId]?.pageFrom !== after[c.tableId]?.pageFrom)).map((c) => c.tableId);
      if (ids.length)
        keep({
          was: ids.map((id) => [id, tables[id]!.codePage]),
          told: ids.map((id) => [tables[id]!.pageFrom, tables[id]!.pageUnsure]),
          now: ids.map((id) => [id, after[id]!.codePage]),
          open: Object.keys(after).map(Number),
          undone: false,
          auto,
        });
    } catch (e) {
      setStatus("");
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  /** Gives each table its page, in all of them or in none. `told`: where each page came from; null: chosen by hand. */
  const put = async (pages: [number, string][], told: [PageFrom, boolean][] | null): Promise<string | null> => {
    const lost = await invoke<string | null>("table_put_pages", { pages, told });
    pages.forEach(([id, label], at) => {
      const [from, unsure] = told ? told[at]! : (["table", false] as const);
      useApp.getState().setCodePageAll(label, [id], from, unsure);
    });
    return lost;
  };

  /** The change goes back, or comes back, in every table of it that is still open or in none. */
  const step = async (last: LastChange) => {
    // Which are open is asked before any is changed: a closed one would refuse the others.
    const { change, closed } = stillOpen(last, (id) => !!useApp.getState().tables[id]);
    if (!change) return keep(null);
    setBusy(true);
    setProblem(null);
    setStatus("Changing…");
    try {
      // One opened since on the same texts goes with them: the choice by hand is that file's, not one table's.
      const since = await invoke<[number, number][]>("table_pages_since", { tableIds: change.was.map(([id]) => id), open: change.open });
      const whole = withSince(change, since, (id) => useApp.getState().tables[id]?.codePage);
      const { was, told, now, undone, auto } = whole;
      const pages = undone ? now : was;
      let lost: string | null = null;
      if (undone && auto) {
        const said = await automatic(pages.map(([id]) => id));
        const refused = said.find((c) => c.why !== null);
        if (refused) {
          // Automatic again in every table or in none: those that took it get the page they had, and Redo stays.
          const took = stillOpen(whole, (id) => said.some((c) => c.tableId === id && c.why === null)).change;
          const back = took
            ? await put(took.was, took.told).catch((e: unknown) => {
                throw new Error(`Only some of the tables went back to Automatic. One keeps its page: ${refused.why}. The others could not be given back the page they had: ${errorMessage(e)}`);
              })
            : null;
          // What the studio said of a page it could not keep on the way there or back is said with the refusal.
          throw new Error(rolledBack(refused.why, [said.find((c) => c.notKept)?.notKept ?? null, back]));
        }
        lost = said.find((c) => c.notKept)?.notKept ?? null;
      } else {
        lost = await put(pages, undone ? null : told);
      }
      keep({ ...whole, open: Object.keys(useApp.getState().tables).map(Number), undone: !undone });
      setDone(new Map());
      setStatus(`${steppedPages(undone, pages.length, closed)}${lost ? ` ${lost}` : ""}`);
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
      onClose={close}
      footer={
        <>
          {last && !over && <Button tone="ghost" disabled={busy || reading} onClick={() => void step(last)}>{last.undone ? "Redo the change" : "Undo the change"}</Button>}
          <select aria-label="Code page for the ticked tables" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none" value={page} onChange={(e) => setPage(e.target.value)}>
            <option value="">Choose a code page</option>
            <option value={AUTOMATIC}>Automatic: no page chosen for them</option>
            {pages.map(([label, words]) => <option key={label} value={label}>{words}</option>)}
          </select>
          <WithReason reason={reason}>
            <Button tone="primary" disabled={busy || reason !== null} onClick={() => void change()}>{`Change ${chosen.length} table${chosen.length === 1 ? "" : "s"}`}</Button>
          </WithReason>
          <Button tone="ghost" disabled={busy} onClick={close}>Close</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm">
        <p className="text-text-1">
          A file does not say which code page its texts were written in. A table opens in the page its own texts tell, or the one its client&rsquo;s large tables tell. Where that is not right, read the table&rsquo;s own texts below as each page shows them, then choose a page for the client, or tick tables and change only those. No byte of a file changes, only how texts are shown and typed.
        </p>
        {clients.size > 0 && (
          <ul aria-label="Code page of each open client" className="divide-y divide-line rounded-sm border border-line bg-bg-1">
            {[...clients].map(([id, client]) => (
              <li key={id} className="flex flex-col gap-1 px-3 py-2">
                <span className="flex items-center justify-between gap-3">
                  <label htmlFor={`client-page-${id}`} className="min-w-0 break-words text-text-0" title={archives[id]?.path}>{archives[id]?.client?.name || clientTitle(archives[id]?.path ?? "")}</label>
                  <select id={`client-page-${id}`} disabled={busy} className="h-7 shrink-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none" value={client.chosen ?? ""} onChange={(e) => void chooseClient(id, e.target.value)}>
                    <option value="">Automatic</option>
                    {client.codePages.map(([label, words]) => <option key={label} value={label}>{words}</option>)}
                  </select>
                </span>
                <span className="text-xs break-words text-text-1">{clientWords(client, name)}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="text-xs text-text-2">A page chosen for a client is kept with that client and is no other client&rsquo;s. A page chosen for ticked tables is kept for those tables, also the next time they open, and comes before their client&rsquo;s; Automatic for them takes that choice away.</p>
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
                        <span className={cx("shrink-0 text-xs", misfits(a, info.codePage) ? "text-warn" : "text-text-1")}>Now {name(info.codePage)}, {fromWords(info.pageFrom)}</span>
                      </span>
                      <span className="block text-xs break-words text-text-1">{adviceWords(a, name)}</span>
                      {sampleLines(a, name).map((line) => <span key={line} className="block text-xs break-words text-text-2">{line}</span>)}
                      {why?.startsWith("kept:") ? <span className="block text-xs break-words text-warn">Changed, but the choice could not be kept for the next time it opens: {why.slice(5)}</span>
                        : why && <span className="block text-xs break-words text-err">Not changed: {why}.</span>}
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
