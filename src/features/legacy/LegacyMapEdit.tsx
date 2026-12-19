// An old client's .wld or TacticsZone.zon edited: each list's values, a world's
// files (added from the client's own folder, renamed in their slot, taken out with their places), its heights out and
// in as .raw or .bmp, portal and NPC rows added after the last or the last taken out (with an offer to add the server
// map's row too), saved to the client's change list (Undo there takes it back) or as a new file. The tab keeps its
// edits as a list; Undo here drops the last. Loaded on first use, from LegacyMap's Edit view. Every call runs
// in turn, after the ones asked before it, and the tab keeps each answer, so an edit asked as the view closes is kept.
// The edits of a save the program did not live to end are offered here, to bring back or drop.

import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { CircleAlert, FilePlus2, MapPinned, Mountain, Pencil, Plus, Redo2, Save, Trash2, Undo2 } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { keepChanges } from "../../lib/legacy/editApi";
import { NO_DRAFT, ROW_LISTS, afterSave, broughtBack, editInTurn, entryNamed, folderOf, foldersUnder, inTurn, isConflict, keptAfter, labelsOf, mapEditApi, markOf, onBase, redoStep, undoStep, type MapDraft, type MapEdit, type MapLeft, type MapOp, type MapRefused } from "../../lib/legacy/mapEditApi";
import { pairTableOf, redoBoth, redoesBoth, undoBoth, useRevision, type Pair } from "./ladderPair";
import { mapsApi } from "../../lib/legacy/mapsApi";
import { legacyApi, type ClientRow } from "../../lib/legacy/openApi";
import { useSaver, type Say } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { Button, EmptyState, cx } from "../../components/ui/primitives";
import { openClientFile } from "./openFile";
import { mapNumberOf, mapOpens, openMapEditor } from "./openMap";

const ROW = 24;
const UNKNOWN = "The client's source does not say what this value is: it is shown as a number.";

type Cell = { row: number; column: number; text: string } | { names: string; at: number; text: string };

/** The extension of `title`, for Save as. */
const extOf = (title: string) => title.slice(title.lastIndexOf(".") + 1).toLowerCase();

export default function LegacyMapEdit({ archiveId, entry, tabKey, onSaved }: { archiveId: number; entry: number; tabKey: string; onSaved: () => void }) {
  const toast = useApp((s) => s.toast);
  const [view, setView] = useState<MapEdit | null>(null);
  const [list, setList] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The tab's edits that do not apply to the file as it is now: kept, and shown with the choice of what to do.
  const [stuck, setStuck] = useState<string | null>(null);
  // The tab's edits kept listed that were not applied to the file as it is now, each with its words.
  const [notApplied, setNotApplied] = useState<MapRefused[]>([]);
  /** How many gestures Undo took back that Redo can make again, as the tab keeps them. */
  const [redos, setRedos] = useState(0);
  // The reading the view shows: an edit made on it goes with its base, also the tab's first, and one refused
  // is listed in its words (fix 2).
  const shownView = useRef<MapEdit | null>(null);
  const [running, setRunning] = useState(0);
  const busy = running > 0;
  const [cell, setCell] = useState<Cell | null>(null);
  const [picked, setPicked] = useState<{ row: number | null; name: number | null }>({ row: null, name: null });
  const [adding, setAdding] = useState<{ rows: ClientRow[]; filter: string } | null>(null);
  // A portal or NPC row just added whose map has a server map: the offer to add the server's row too.
  const [offer, setOffer] = useState<{ list: string; row: number; number: number } | null>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const live = useRef(true);
  // The value being typed: taken once, so an Enter and the blur after it add one edit.
  const typing = useRef<Cell | null>(null);
  const type = (c: Cell | null) => {
    typing.current = c;
    setCell(c);
  };

  // What the tab keeps: each answer's edits, with the file they began on, also once the view has closed.
  const store = useMemo(
    () => ({
      get: () => (useApp.getState().drafts[tabKey] as MapDraft | undefined) ?? NO_DRAFT,
      set: (d: MapDraft) => useApp.getState().setDraft(tabKey, d, markOf(d)),
    }),
    [tabKey],
  );
  const call = useCallback((d: MapDraft) => mapEditApi.edit(archiveId, entry, d.name ?? null, d.base, d.ops, d.list), [archiveId, entry]);
  const counted = useCallback(async <T,>(job: Promise<T>) => {
    setRunning((n) => n + 1);
    try {
      return await job;
    } finally {
      setRunning((n) => n - 1);
    }
  }, []);
  const shown = (v: MapEdit, d: MapDraft) => live.current && ((shownView.current = v), setView(v), setList(d.list), setNotApplied(d.refused ?? []), setRedos(d.undone?.length ?? 0));

  // The tab's edits made by `next`, in turn; a refusal keeps the edits as they were, and says what was not kept.
  const ask = useCallback(
    (next: (d: MapDraft) => MapDraft, about = "") =>
      counted(editInTurn(tabKey, store, (d) => onBase(next(d), shownView.current?.base ?? null), call, labelsOf(shownView.current)))
        .then(([v, d]) => (shown(v, d), true))
        .catch((e: unknown) => {
          // A change of the file under it keeps the edit listed (editInTurn); any other refusal keeps nothing.
          if (live.current) setNotApplied(store.get().refused ?? []);
          toast("error", isConflict(e) ? errorMessage(e) : `${about}${errorMessage(e)}`, "message");
          return false;
        }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [tabKey, store, call, counted, toast],
  );

  // The tab's edits as it keeps them, on the file as it is now (`fresh`: not the file they began on). They are never
  // dropped here: when they do not apply, they stay kept and the view says so. On the file as it is now, an edit
  // whose row no longer holds what it held is not applied, and stays listed with its words.
  const load = useCallback(
    (fresh = false) =>
      counted(
        inTurn(tabKey, async () => {
          const d = { ...store.get(), ...(fresh && { base: null }) };
          try {
            let v = await call(d);
            let now = keptAfter(d, v);
            const list = d.list ?? v.lists.find((l) => l.count > 0)?.key ?? v.lists[0]?.key ?? null;
            if (list !== d.list) {
              now = { ...now, list };
              v = await call(now);
              now = keptAfter(now, v);
            }
            store.set(now);
            setStuck(null);
            shown(v, now);
          } catch (e) {
            if (!live.current) return;
            setNotApplied(d.refused ?? []);
            if (d.ops.length) setStuck(`The ${d.ops.length} edits of this tab do not apply to the file as it is now: ${errorMessage(e)}`);
            else setError(errorMessage(e));
          }
        }),
      ),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [tabKey, store, call, counted],
  );

  // A value being typed when the view closes is kept as an edit (`commit`, as the last render has it).
  const commitNow = useRef(() => {});
  useEffect(() => {
    live.current = true;
    void load();
    return () => {
      commitNow.current();
      live.current = false;
    };
  }, [load]);

  // What a save left when the program stopped before it ended: offered, never brought back unasked.
  const [left, setLeft] = useState<MapLeft | null>(null);
  const askLeft = useCallback(
    (forget: boolean) =>
      mapEditApi.left(archiveId, entry, store.get().name ?? null, forget).then(
        (l) => void (live.current && setLeft(l)),
        (e: unknown) => toast("error", errorMessage(e), "message"),
      ),
    [archiveId, entry, store, toast],
  );
  useEffect(() => void askLeft(false), [askLeft]);
  // The kept edits become the tab's, are read on the file as it is now, and only then are no longer kept on the disk.
  // Asked in turn, after every edit asked before it: a tab that has edits of its own by then keeps them, and the
  // kept ones stay kept.
  const bringBack = (l: MapLeft) =>
    void counted(
      inTurn(tabKey, async () => {
        const back = broughtBack(store.get(), l);
        if (back) store.set(back);
        return back !== null;
      }),
    ).then((back) => (back ? load().then(() => askLeft(true)) : toast("warn", "This tab has edits of its own: save or undo them first. The kept edits are still kept.", "message")));

  const current = view?.lists.find((l) => l.key === list) ?? null;
  const names = current?.names ? (view?.names.find((n) => n.key === current.names) ?? null) : null;
  const rows = view?.rows ?? [];
  const virtual = useVirtualizer({ count: rows.length, getScrollElement: () => scroll.current, estimateSize: () => ROW, overscan: 20 });
  const ops = view?.ops ?? [];
  const add = (op: MapOp, about?: string) => void ask((d) => ({ ...d, ops: [...d.ops, op] }), about);
  // On a server map's tab a gesture may have moved both halves: Undo and Redo step both as one, as the other views do.
  const table = pairTableOf(tabKey);
  useRevision(table);
  const pair: Pair | null = table === null ? null : { tableId: table, draft: store.get, edit: ask, say: (words) => toast("warn", words, "message") };
  const undo = async () => (pair && (await undoBoth(pair))) || (await ask(undoStep));
  const redo = async () => (pair && (await redoBoth(pair))) || (!!store.get().undone?.length && (await ask(redoStep)));

  // A new row after the last (like the chosen row); once added, the server map's row is offered when there is one.
  const addRow = (list: string, count: number) => {
    const number = view ? mapNumberOf(view.title) : null;
    void ask((d) => ({ ...d, ops: [...d.ops, { op: "appendRow", list, like: picked.row }] }), "The new row was not added. ").then(async () => {
      if (number === null || shownView.current?.lists.find((l) => l.key === list)?.count !== count + 1) return;
      const sources = await mapsApi.sources(archiveId, number).catch(() => null);
      if (live.current && mapOpens(sources)) setOffer({ list, row: count, number });
    });
  };
  const openServer = (number: number) =>
    void openMapEditor(archiveId, number).then(
      (ok) => ok || toast("info", `There is no server map ${number}.`),
      (e: unknown) => toast("error", errorMessage(e)),
    );

  const commit = () => {
    const cell = typing.current;
    type(null);
    if (!cell || !current) return;
    if ("names" in cell) {
      if (cell.text !== names?.names[cell.at]) add({ op: "rename", names: cell.names, at: cell.at, name: cell.text }, `Name ${cell.at} "${cell.text}" was not kept. `);
    } else {
      const column = current.columns[cell.column]!;
      const about = `${column.label} of row ${cell.row}: "${cell.text}" was not kept. `;
      if (cell.text !== rows[cell.row]?.[cell.column]) add({ op: "set", list: current.key, row: cell.row, column: column.key, value: cell.text }, about);
    }
  };
  useEffect(() => void (commitNow.current = commit));
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") commit();
    if (e.key === "Escape") type(null);
  };

  // The file a name names opens as a double-click in the Client folder opens it.
  const open = async (folder: string, name: string) => {
    try {
      const row = await entryNamed({ tree: () => legacyApi.tree(archiveId), folder: (f) => legacyApi.folder(archiveId, f) }, folder, name);
      if (!row) return toast("info", `${folder}\\${name} is not in this client.`);
      openClientFile(archiveId, row);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  // A file of the list's own folder in the client (or a folder below it), added with one place where the chosen
  // row is.
  const pickFile = async () => {
    if (!names?.folder) return;
    try {
      const nodes = await legacyApi.tree(archiveId);
      const at = folderOf(nodes, names.folder);
      if (at === null) return toast("info", `This client has no ${names.folder} folder.`);
      // Its folders' files too, named with the folders below it, as the client finds them.
      const all = await Promise.all(foldersUnder(nodes, at).map(async (f) => (await legacyApi.folder(archiveId, f.index)).map((r) => ({ ...r, name: f.path ? `${f.path}\\${r.name}` : r.name }))));
      setAdding({ rows: all.flat(), filter: "" });
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  // In turn, after every edit asked before it: the edits the tab keeps then are the ones saved.
  const save = async (asNew: boolean, say: Say = toast): Promise<boolean> => {
    if (!view) return false;
    const title = view.title;
    const target = asNew ? await api.saveFile("Save the world file as", title.split("\\").pop() ?? "world", [extOf(title)]).catch((e: unknown) => (toast("error", errorMessage(e)), null)) : null;
    if (asNew && !target) return false;
    const saved = await counted(
      inTurn(tabKey, async () => {
        const d = store.get();
        const r = await mapEditApi.save(archiveId, entry, d.name ?? view.title, d.seen ?? view.seen, d.base ?? view.base, d.ops, target);
        // The edits kept listed but not applied stay listed: they were not saved.
        if (!asNew) store.set(afterSave(d));
        return r;
      }),
    ).catch((e: unknown) => void say("error", `${title} was not saved. The edits are still here. ${errorMessage(e)}`, "message"));
    // A save refused for the kept edits of a stopped one shows them, to bring back or drop.
    if (!saved) return void askLeft(false), false;
    if (saved.changes) keepChanges({ ...saved.changes, replaced: [] });
    say("ok", saved.message);
    if (!asNew) {
      onSaved();
      await load();
    }
    return true;
  };
  useSaver((view || stuck) && !busy ? tabKey : null, async (say) => {
    if (stuck || !view?.changed) return say("warn", stuck ?? "Its edits do not apply to the file as it is now: look at them in its Edit view."), false;
    return save(false, say);
  });

  const heights = async (out: boolean) => {
    if (!view) return;
    try {
      if (out) {
        const target = await api.saveFile("Save the heights as", "heights.raw", ["raw", "bmp"], "Heights");
        const d = () => store.get();
        if (target) toast("ok", await counted(inTurn(tabKey, () => mapEditApi.heightsOut(archiveId, entry, d().name ?? view.title, d().base ?? view.base, d().ops, target))));
      } else {
        const path = await api.pickFile("Bring heights in", ["raw", "bmp"], "Heights");
        // Brought in again, it takes the place of the one before.
        if (path) void ask((d) => ({ ...d, ops: [...d.ops.filter((o) => o.op !== "heights"), { op: "heights", path, sha256: null }] }));
      }
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };

  const choices = useMemo(() => (adding ? adding.rows.filter((r) => r.name.toLowerCase().includes(adding.filter.toLowerCase())).slice(0, 200) : []), [adding]);

  // Each edit kept listed but not applied: its row or name, what was typed, and why.
  const listed = notApplied.length > 0 && (
    <ol className="ml-5 list-decimal text-left" data-selectable>
      {notApplied.map((r, i) => (
        <li key={i}>{r.why}</li>
      ))}
    </ol>
  );

  // The listed edits forgotten, in turn, where no reading can run (the error screen).
  const dropListed = () =>
    void counted(inTurn(tabKey, async () => store.set({ ...store.get(), refused: [] }))).then(() => live.current && setNotApplied([]));

  if (error)
    return (
      <EmptyState icon={CircleAlert} title="The file cannot be edited">
        <p data-selectable>{error}</p>
        {listed && (
          <>
            <p className="mt-2">These edits of the tab are kept, not applied:</p>
            {listed}
            <div className="mt-3 flex justify-center">
              <Button tone="danger" disabled={busy} onClick={dropListed} title="Forgets the edits listed here">
                Drop them
              </Button>
            </div>
          </>
        )}
      </EmptyState>
    );
  if (stuck)
    return (
      <EmptyState icon={CircleAlert} title="This tab's edits are kept">
        <p data-selectable>{stuck}</p>
        {listed && <p className="mt-2">Kept too, not applied before:</p>}
        {listed}
        {listed && <p className="mt-2">“Drop the edits” drops these too.</p>}
        <div className="mt-3 flex justify-center gap-2">
          <Button disabled={busy} onClick={() => void load(true)} title="Applies each edit whose row still holds what it held when the edit was made; the others stay listed, not applied">
            Apply them to the file as it is now
          </Button>
          <Button tone="danger" disabled={busy} onClick={() => (store.set({ ...NO_DRAFT, list: store.get().list }), void load())} title="Drops every edit of this tab, those listed here too">
            Drop the edits
          </Button>
        </div>
      </EmptyState>
    );
  if (!view) return <div className="p-6 text-sm text-text-2">Reading…</div>;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-line bg-bg-1 px-3 py-1.5">
        <Button icon={Undo2} disabled={!ops.length} onClick={() => void undo()} title="Takes the last edit back, or the last gesture of many, with the server's half of a gesture of both">
          Undo
        </Button>
        {(redos > 0 || (pair !== null && redoesBoth(pair))) && <Button icon={Redo2} disabled={busy} onClick={() => void redo()} title="Makes the edit Undo took back again">Redo</Button>}
        <span className="text-2xs text-text-2" role="status">
          {ops.length ? `${formatCount(ops.length)} edit${ops.length === 1 ? "" : "s"}, not saved` : "No edits"}
        </span>
        <div className="flex-1" />
        {view.side !== null && (
          <>
            <Button icon={Mountain} disabled={busy} onClick={() => void heights(true)} title={`The ${view.side} by ${view.side} heights as a 16-bit .raw (Unity) or an 8-bit grey .bmp`}>
              Heights out
            </Button>
            <Button disabled={busy} onClick={() => void heights(false)} title="Heights from a .raw or .bmp of this field's size">
              Heights in
            </Button>
          </>
        )}
        <Button disabled={busy} onClick={() => void save(true)}>
          Save as…
        </Button>
        <Button tone="primary" icon={Save} disabled={busy || !view.changed} onClick={() => void save(false)} title="Into the client's change list: Undo there takes it back">
          Save
        </Button>
      </div>
      {left && (
        <div className="flex items-center gap-1.5 border-b border-line bg-warn/5 px-3 py-1 text-2xs text-text-1" role="status">
          <CircleAlert size={12} className="shrink-0 text-warn" />
          <span className="flex-1" data-selectable>
            {left.words}
          </span>
          {left.ops.length > 0 && (
            <Button tone="ghost" disabled={busy || ops.length > 0} onClick={() => bringBack(left)} title={ops.length > 0 ? "This tab has edits of its own: save or undo them first, so they are not replaced" : "Makes them this tab's edits again, not saved"}>
              Bring the edits back
            </Button>
          )}
          <Button tone="ghost" disabled={busy} onClick={() => void askLeft(true)} title="Forgets the edits that save kept">
            Drop them
          </Button>
        </div>
      )}
      {notApplied.length > 0 && (
        <div className="border-b border-line bg-warn/5 px-3 py-1 text-2xs text-text-1" role="status">
          <div className="flex items-center gap-1.5">
            <CircleAlert size={12} className="shrink-0 text-warn" />
            <span className="flex-1">
              {formatCount(notApplied.length)} edit{notApplied.length === 1 ? " was" : "s were"} not applied to the file as it is now. {notApplied.length === 1 ? "It is" : "They are"} kept here, and not saved:
            </span>
            <Button tone="ghost" disabled={busy} onClick={() => void ask((d) => ({ ...d, refused: [] }))} title="Forgets the edits listed here">
              Drop them
            </Button>
          </div>
          {listed}
        </div>
      )}
      {offer && (
        <div className="flex items-center gap-1.5 border-b border-line bg-bg-1 px-3 py-1 text-2xs text-text-1" role="status">
          <MapPinned size={12} className="shrink-0" />
          <span className="flex-1" data-selectable>
            {offer.list === "npcs"
              ? `NPC row ${offer.row} was added. Server map ${offer.number} lists this map's NPCs too: add the NPC there as well, so the server has it.`
              : `Portal row ${offer.row} was added. The server finds a portal by its row: add portal ${offer.row} to server map ${offer.number} as well.`}
          </span>
          <Button tone="ghost" icon={MapPinned} onClick={() => openServer(offer.number)} title="Opens the server map, with this map in its 3D view">
            Open server map {offer.number}
          </Button>
          <Button tone="ghost" onClick={() => setOffer(null)}>
            Not now
          </Button>
        </div>
      )}
      {view.notes.map((n) => (
        <div key={n} className="flex items-center gap-1.5 border-b border-line bg-warn/5 px-3 py-1 text-2xs text-text-1" data-selectable>
          <CircleAlert size={12} className="shrink-0 text-warn" /> {n}
        </div>
      ))}
      <div className="flex min-h-0 flex-1">
        <nav className="w-[200px] shrink-0 overflow-y-auto border-r border-line bg-bg-1/60 py-1" aria-label="Lists">
          {view.lists.map((l) => (
            <button
              key={l.key}
              type="button"
              className={cx("flex w-full items-center justify-between px-3 py-1 text-left text-xs", l.key === list ? "bg-bg-3 text-text-0" : "text-text-1 hover:bg-bg-2")}
              onClick={() => {
                setPicked({ row: null, name: null });
                setAdding(null);
                setOffer(null);
                void ask((d) => ({ ...d, list: l.key }));
              }}
            >
              <span className="truncate">{l.label}</span>
              <span className="tabular text-text-3">{formatCount(l.count)}</span>
            </button>
          ))}
        </nav>
        {names && (
          <section className="flex w-[260px] shrink-0 flex-col border-r border-line" aria-label={`${names.label} files`}>
            <div className="flex items-center gap-1 border-b border-line px-2 py-1">
              <span className="flex-1 truncate text-2xs text-text-3" title={names.folder ?? "The client's source names no folder for these"}>
                {names.folder ?? "Names"}
              </span>
              {current?.files && names.folder && (
                <Button tone="ghost" icon={FilePlus2} onClick={() => void pickFile()} title={`Adds a file of the client's ${names.folder} with one place`}>
                  Add
                </Button>
              )}
              {current?.files && picked.name !== null && (
                <Button tone="ghost" icon={Trash2} onClick={() => add({ op: "delete", list: current.key, at: picked.name! })} title="Takes the file out with all its places">
                  Take out
                </Button>
              )}
            </div>
            {adding && (
              <div className="border-b border-line bg-bg-1 p-2">
                <input autoFocus aria-label="Find a file to add" className="mb-1 h-6 w-full rounded-sm border border-line bg-bg-0 px-1.5 text-xs" value={adding.filter} onChange={(e) => setAdding({ ...adding, filter: e.target.value })} onKeyDown={(e) => e.key === "Escape" && setAdding(null)} />
                <ul className="max-h-40 overflow-y-auto text-xs">
                  {choices.map((r) => (
                    <li key={r.index}>
                      <button type="button" className="w-full truncate px-1 text-left hover:bg-bg-3" onClick={() => (setAdding(null), add({ op: "add", list: current!.key, name: r.name, like: picked.row }))}>
                        {r.name}
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            )}
            <ol className="min-h-0 flex-1 overflow-y-auto text-xs">
              {names.names.map((n, i) => (
                <li key={i} className={cx("flex items-center gap-2 px-2", picked.name === i && "bg-bg-3")} onClick={() => setPicked((p) => ({ ...p, name: i }))} onDoubleClick={() => names.folder && void open(names.folder, n)}>
                  <span className="w-8 shrink-0 text-right tabular text-text-3">{i}</span>
                  {cell && "names" in cell && cell.at === i ? (
                    <input autoFocus aria-label={`Name ${i}`} className="h-5 min-w-0 flex-1 bg-bg-0 font-mono" value={cell.text} onChange={(e) => type({ ...cell, text: e.target.value })} onBlur={commit} onKeyDown={keys} />
                  ) : (
                    <span className="min-w-0 flex-1 truncate font-mono" title={`${n}${names.folder ? " (double-click opens it)" : ""}`}>
                      {n || "(empty)"}
                    </span>
                  )}
                  <button type="button" className="shrink-0 text-text-3 hover:text-text-0" aria-label={`Rename ${n || "the empty name"}`} title="Renames it in its slot: every place of it takes the new file" onClick={() => type({ names: names.key, at: i, text: n })}>
                    <Pencil size={12} />
                  </button>
                </li>
              ))}
            </ol>
          </section>
        )}
        <section className="flex min-w-0 flex-1 flex-col" aria-label={current?.label ?? "Rows"}>
          {current && (ROW_LISTS as readonly string[]).includes(current.key) && (
            <div className="flex items-center gap-1 border-b border-line px-2 py-1">
              <span className="flex-1 truncate text-2xs text-text-3">New rows go after the last, and only the last is taken out, so no row moves.</span>
              <Button tone="ghost" icon={Plus} disabled={busy} onClick={() => addRow(current.key, current.count)} title={picked.row === null ? "Adds a row of zeros after the last: type its values after" : `Adds a row like row ${picked.row} after the last`}>
                Add row
              </Button>
              <Button tone="ghost" icon={Trash2} disabled={busy || current.count === 0} onClick={() => add({ op: "removeRow", list: current.key, row: current.count - 1 }, "The last row was not taken out. ")} title={current.count ? `Takes out row ${current.count - 1}` : "There is no row to take out"}>
                Take out the last
              </Button>
            </div>
          )}
          {current && (
            <div className="flex border-b border-line bg-bg-1 text-2xs text-text-2">
              <span className="w-12 shrink-0 px-1 text-right">#</span>
              {current.columns.map((c) => (
                <span key={c.key} className={cx("w-24 shrink-0 truncate px-1", !c.known && "italic text-text-3")} title={c.known ? c.label : `${c.label}: ${UNKNOWN}`}>
                  {c.label}
                  {!c.known && " ?"}
                </span>
              ))}
            </div>
          )}
          <div ref={scroll} className="min-h-0 flex-1 overflow-auto font-mono text-xs tabular">
            <div className="relative" style={{ height: virtual.getTotalSize() }}>
              {virtual.getVirtualItems().map((item) => {
                const r = item.index;
                return (
                  <div key={item.key} className={cx("absolute left-0 flex items-center", picked.row === r && "bg-bg-3")} style={{ top: item.start, height: ROW }} onClick={() => setPicked((p) => ({ ...p, row: r }))}>
                    <span className="w-12 shrink-0 px-1 text-right text-text-3">{r}</span>
                    {current?.columns.map((c, k) =>
                      cell && !("names" in cell) && cell.row === r && cell.column === k ? (
                        <input key={c.key} autoFocus aria-label={`${c.label} of row ${r}`} className="h-5 w-24 shrink-0 bg-bg-0 px-1" value={cell.text} onChange={(e) => type({ ...cell, text: e.target.value })} onBlur={commit} onKeyDown={keys} />
                      ) : (
                        <button key={c.key} type="button" className="w-24 shrink-0 truncate px-1 text-left hover:bg-bg-2" title={rows[r]?.[k]} onClick={() => type({ row: r, column: k, text: rows[r]?.[k] ?? "" })}>
                          {rows[r]?.[k]}
                        </button>
                      ),
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </section>
      </div>
    </div>
  );
}
