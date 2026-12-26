// Save all: the run in progress, then what was saved and what was not and why. The documents' tabs come to the front one
// after another, because only the tab in front has its editor, and each editor saves with its own save (lib/savers).
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { savingAll } from "../../lib/savers";
import { runningWrites, stillWorking, useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { unsavedTabs } from "./documents";
import { READY_MS, saverWhenReady } from "./ready";
import { databaseSaid, ended as endedAs, leftAlone, runAll, sectionsOf, summaryText, type Doc, type Ended, type Io } from "./run";
import { UNTICKED, clientNames, goesTo, isArchivePath, serverWaiting } from "../reviewAll/rules";
import { useServerDrafts } from "../review/serverDrafts";

export { notNow } from "./run";

const rest = (ms: number) => new Promise((r) => setTimeout(r, ms));

const unsaved = (doc: Doc) => unsavedTabs(useApp.getState()).some((t) => t.key === doc.key);

const io = (stopped: () => boolean, at: Io["at"]): Io => ({
  unsaved,
  settled: ({ key }) => {
    const { tabs, tables } = useApp.getState();
    const table = tables[tabs.find((t) => t.key === key)?.tableId ?? -1];
    return Promise.allSettled([...stillWorking(table ? [table] : []), ...runningWrites()]);
  },
  open: ({ key }) => {
    useApp.getState().activate(key);
    return saverWhenReady(key, READY_MS, stopped);
  },
  // An editor tells the store that it is clean once it is drawn again.
  clean: async (doc) => {
    for (let i = 0; i < 20 && unsaved(doc); i++) await rest(25);
  },
  stopped,
  at,
  words: errorMessage,
});

/** The open clients as the summary names them: two named alike are told apart by where they are on the disk. */
const namesNow = (): Record<number, string> => {
  const { archives, tabs } = useApp.getState();
  return clientNames(Object.values(archives).map((a) => ({ id: a.id, path: a.path, name: tabs.find((t) => t.kind === "archive" && t.archiveId === a.id)?.title ?? a.client?.name ?? a.path })));
};

/** The open documents with unsaved work, each with where its save writes. */
function docsNow(): Doc[] {
  const s = useApp.getState();
  const names = namesNow();
  return unsavedTabs(s).map(({ key, title, kind, tableId, archiveId }): Doc => {
    const table = kind === "table" && tableId !== undefined ? s.tables[tableId] : undefined;
    if (!table) return { key, title, where: "own", to: goesTo({ kind: "other", file: null }, null) };
    const client = table.file ? null : (table.archiveId ?? archiveId ?? null);
    const folder = client !== null && !isArchivePath(s.archives[client]?.path ?? "data.sah");
    const locked = table.editable ? undefined : (table.readOnlyReason ?? "It is read-only.");
    return { key, title, ...(locked && { locked }), where: table.file ? "disk" : "list", to: goesTo({ kind: "table", file: table.file ?? null }, client === null ? null : (names[client] ?? null), folder) };
  });
}

function List({ title, note, rows, goTo }: { title: string; note: string; rows: Ended[]; goTo?: (key: string) => void }) {
  if (!rows.length) return null;
  return (
    <section className="mt-3" aria-label={title}>
      <h3 className="text-xs font-semibold text-text-1">{title}</h3>
      {note && <p className="text-2xs text-text-3">{note}</p>}
      <ul className="mt-1 divide-y divide-line">
        {rows.map((r, i) => (
          <li key={`${r.key}:${i}`} className="flex items-start gap-3 py-1.5">
            <div className="min-w-0 flex-1" data-selectable>
              <div className="truncate font-mono text-xs text-text-0" title={r.title}>{r.title}</div>
              {r.why && <div className="text-xs break-words text-text-2">{r.why}</div>}
              {r.to && <div className="text-2xs break-words text-text-3">Goes to: {r.to}</div>}
            </div>
            {goTo && useApp.getState().tabs.some((t) => t.key === r.key) && <Button tone="ghost" aria-label={`Go to ${r.title}`} onClick={() => goTo(r.key)}>Go to it</Button>}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** `only`: the documents to save, by their tabs (Review all's ticks); the others are named as left unsaved. */
export default function SaveAllDialog({ onClose, only = null }: { onClose: () => void; only?: readonly string[] | null }) {
  const [all] = useState<Doc[]>(docsNow);
  const [docs] = useState<Doc[]>(() => all.filter((d) => !only || only.includes(d.key)));
  const [at, setAt] = useState(0);
  const [stopping, setStopping] = useState(false);
  const [ended, setEnded] = useState<Ended[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  
  const stop = useRef(false);

  useEffect(() => {
    if (savingAll()) return; // React's development double mount
    const from = useApp.getState().activeTab;
    const back = async () => {
      const s = useApp.getState();
      if (s.tabs.some((t) => t.key === from)) s.activate(from);
      await rest(50); // the tab left last has gone from the screen, and the first one is back
    };
    void runAll(docs, io(() => stop.current, (i) => setAt(i)), back, () => [...all.filter((d) => !docs.includes(d)).map((d) => endedAs(d, "skipped", d.locked ? `It cannot be saved from here: ${d.locked}` : UNTICKED)), ...leftAlone(useApp.getState())]).then((r) => {
      setProblem(r.problem);
      setEnded(r.ended);
    });
  }, [docs, all]);

  // Nothing is typed into a tab that comes to the front during the run: its keys end here. A question over it keeps its own.
  const running = ended === null;
  useEffect(() => {
    if (!running) return;
    const block = (e: Event) => {
      if (e.target instanceof Element && e.target.closest('[role="dialog"]')) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const events = ["keydown", "paste", "cut", "drop"] as const;
    for (const name of events) window.addEventListener(name, block, true);
    return () => {
      for (const name of events) window.removeEventListener(name, block, true);
    };
  }, [running]);

  const close = useCallback(() => {
    if (!running) return onClose();
    stop.current = true;
    setStopping(true);
  }, [running, onClose]);
  const goTo = (key: string) => {
    useApp.getState().activate(key);
    onClose();
  };

  if (running)
    return (
      <Modal title="Save all" onClose={close} footer={<Button key="stop" autoFocus disabled={stopping} onClick={close}>{stopping ? "Stopping…" : "Stop after this one"}</Button>}>
        <p role="status" className="text-sm text-text-1">
          {docs.length > 0 && <>Saving {at + 1} of {docs.length}: <span className="font-mono text-text-0">{docs[at]?.title}</span></>}
        </p>
      </Modal>
    );
  return (
    <Modal title="Save all" onClose={close} width={620} footer={<Button key="done" tone="primary" autoFocus onClick={onClose}>Close</Button>}>
      <p role="status" className="text-sm text-text-0">{summaryText(ended)}</p>
      {problem && <p className="mt-1 text-xs text-text-1" data-selectable>Something went wrong at the end of the run: {problem}</p>}
      {sectionsOf(ended).map((s) => (
        <List key={s.title} title={s.title} note={s.note} rows={s.rows} goTo={s.goTo ? goTo : undefined} />
      ))}
      <p className="mt-3 text-xs break-words text-text-2" data-selectable>{databaseSaid(serverWaiting(useServerDrafts.getState().drafts, namesNow()))}</p>
    </Modal>
  );
}
