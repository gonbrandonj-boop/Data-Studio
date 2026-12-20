// The dungeon builder of a dungeon map's 3D view: the pieces of its client .DG (an object of an octree node each)
// listed, one chosen and moved by grid steps, turned a quarter, taken out, or copied; a piece of another .DG of the
// client placed. Each button is one edit the panel keeps (Undo drops the last); the backend applies them to the file as
// it is now and refuses what the client would not read. Save stages the .DG in the client's change list, with the
// lightmaps pieces of other dungeons bring. The edits are kept on disk by the client and the .DG (dungeonApi.draft,
// in the studio's world folder) until Save or Discard: closing the tab or the studio loses none. Each keep names the
// revision it was made on, so a second tab or window on the same .DG never overwrites the other's edits: it is told
// they changed elsewhere and can load them. The view draws the dungeon as saved: a gold box shows where the chosen
// piece is with the edits.

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { Blocks, Trash2, Undo2 } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { keepChanges } from "../../../lib/legacy/editApi";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import { dungeonApi, type DungeonOp, type DungeonPiece, type DungeonView, type V3 } from "../../../lib/legacy/dungeonApi";
import { useApp } from "../../../stores/app";
import { Button, cx, Switch } from "../../../components/ui/primitives";
import type { StageHandle } from "../MapStage";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { DUNGEON_KEPT } from "../useDungeonPieces";
import { kindFiles } from "../library/kindFiles";
import { KINDS } from "../library/library";
import { deleteOp, dungeonDraftKey, dungeonDraftOf, dungeonDraftValue, forgetOldDungeonDraft, GRIDS, moveOp, NO_DUNGEON_DRAFT, oldDungeonDraft, pieceLabel, piecesLike, placeOp, selectedAfter, turnOp, undoDungeon, withDungeonOp, type DungeonDraft } from "./dungeon";

/** The most pieces listed at once; a search finds the others. */
const SHOWN = 150;
/** The edits by their key, while the studio runs: where the disk refused the last keep, they live here. */
const drafts = new Map<string, DungeonDraft>();

/** The browser's storage, where older studios kept the edits; null where it cannot be reached. */
function storage(): Storage | null {
  try {
    return localStorage;
  } catch {
    return null;
  }
}

const ELSEWHERE = "Another tab or window changed this dungeon's edits since this one read them: this edit was not kept. Load theirs to go on.";

export interface DungeonPanelProps {
  archiveId: number;
  /** The .DG the map's .wld names, below World\Dungeon. */
  layout: string;
  handle: RefObject<StageHandle | null>;
  /** The key the workspace's menus open it by: its body is then a floating window, and its own button is not drawn. */
  tool?: string;
}

/** The chosen piece's box, gold, over everything. In the scene, z is the map's -z. */
function drawBox(p: DungeonPiece) {
  const box = new THREE.Box3(new THREE.Vector3(p.min[0], p.min[1], -p.max[2]), new THREE.Vector3(p.max[0], p.max[1], -p.min[2]));
  const helper = new THREE.Box3Helper(box, new THREE.Color(0xe2bf76));
  (helper.material as THREE.LineBasicMaterial).depthTest = false;
  helper.renderOrder = 12;
  return { helper, dispose: () => (helper.geometry.dispose(), (helper.material as THREE.Material).dispose()) };
}

export default function DungeonPanel({ archiveId, layout, handle, tool }: DungeonPanelProps) {
  const toast = useApp((s) => s.toast);
  const clientPath = useApp((s) => s.archives[archiveId]?.path ?? `client ${archiveId}`);
  const dg = `World\\Dungeon\\${layout}`;
  const key = dungeonDraftKey(clientPath, dg);
  const [open, setOpen] = useShared(tool, false);
  const [file, setFile] = useState<{ entry: number; name: string } | null | undefined>(undefined);
  const [draft, setDraftState] = useState<DungeonDraft>(() => drafts.get(key) ?? NO_DUNGEON_DRAFT);
  // The revision of the kept edits this panel last read or kept: a keep on any other is refused by the backend.
  const revision = useRef(0);
  // Keeps one after the other, so each names the revision the one before it made.
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  // The kept edits changed in another tab or window since this one read them.
  const [elsewhere, setElsewhere] = useState(false);
  const [view, setView] = useState<DungeonView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [grid, setGrid] = useState<number>(1);
  const [text, setText] = useState("");
  const [chosen, setChosen] = useState<DungeonPiece | null>(null);
  // Placing: a piece of this dungeon or of another, where and how.
  const [others, setOthers] = useState<{ name: string; entry: number }[] | null>(null);
  const [from, setFrom] = useState<{ entry: number; name: string } | null>(null);
  const [fromPieces, setFromPieces] = useState<DungeonPiece[] | null>(null);
  const [source, setSource] = useState<DungeonPiece | null>(null);
  const [at, setAt] = useState<V3>([0, 0, 0]);
  const [quarters, setQuarters] = useState(0);
  const [solid, setSolid] = useState(true);

  /** `d` kept on disk on the revision last read, whether it was: refused when another tab or window kept since. */
  const keepNow = useCallback(
    async (d: DungeonDraft): Promise<boolean> => {
      try {
        const r = await dungeonApi.putDraft(archiveId, dg, revision.current, dungeonDraftValue(d));
        if (!r.kept) {
          setElsewhere(true);
          setProblem(ELSEWHERE);
          return false;
        }
        revision.current = r.draft.revision;
      } catch (e) {
        if (d.ops.length) setProblem(`The edits could not be kept on this computer (${errorMessage(e)}): they are lost when the studio closes. Save them first.`);
      }
      if (d.ops.length) drafts.set(key, d);
      else drafts.delete(key);
      setDraftState(d);
      window.dispatchEvent(new Event(DUNGEON_KEPT)); // the list of everything placed reads the pieces again
      return true;
    },
    [archiveId, dg, key],
  );
  const keep = useCallback((d: DungeonDraft): Promise<boolean> => {
    const next = chain.current.then(() => keepNow(d));
    chain.current = next.catch(() => undefined);
    return next;
  }, [keepNow]);
  /** The kept edits read from disk (the browser's older ones moved there once); words when some were dropped. */
  const load = useCallback(async (): Promise<string | null> => {
    let note: string | null = null;
    const dropped = (why: string) => void (note = `The dungeon's kept edits were dropped: ${why}.`);
    let got;
    try {
      got = await dungeonApi.draft(archiveId, dg);
    } catch (e) {
      setDraftState(drafts.get(key) ?? NO_DUNGEON_DRAFT);
      return `The dungeon's kept edits could not be read (${errorMessage(e)}).`;
    }
    revision.current = got.revision;
    let d = dungeonDraftOf(got.draft, dropped);
    if (!d.ops.length && got.draft !== null) await keepNow(NO_DUNGEON_DRAFT);
    const store = storage();
    const old = oldDungeonDraft(store, key, dropped);
    if (old.ops.length && !d.ops.length && (await keepNow(old))) d = old;
    if (old.ops.length) forgetOldDungeonDraft(store, key);
    setElsewhere(false);
    setDraftState(d);
    if (d.ops.length) drafts.set(key, d);
    return note;
  }, [archiveId, dg, key, keepNow]);
  useEffect(() => {
    let live = true;
    void load().then((note) => live && setProblem(note));
    return () => void (live = false);
  }, [load]);
  // Back in this window: edits kept meanwhile by another are loaded when none are here, else said.
  useEffect(() => {
    const look = () => {
      dungeonApi.draft(archiveId, dg).then(
        (got) => {
          if (got.revision === revision.current) return;
          if (!drafts.get(key)?.ops.length) void load().then(setProblem);
          else (setElsewhere(true), setProblem("Another tab or window changed this dungeon's edits: load theirs, or Discard here."));
        },
        () => undefined,
      );
    };
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [archiveId, dg, key, load]);

  // The map's .DG in the client.
  useEffect(() => {
    if (!open || file !== undefined) return;
    let live = true;
    mapsApi.files(archiveId, [dg]).then(
      ([entry]) => live && setFile(entry === null || entry === undefined ? null : { entry, name: dg }),
      (e: unknown) => live && (setFile(null), setProblem(errorMessage(e))),
    );
    return () => void (live = false);
  }, [open, file, archiveId, dg]);

  // The dungeon with the edits, read again on each change of them.
  useEffect(() => {
    if (!open || !file) return;
    let live = true;
    setBusy(true);
    dungeonApi
      .edit(archiveId, file.entry, draft.name ?? file.name, draft.base, draft.ops)
      .then(
        (v) => live && (setView(v), setProblem(null)),
        (e: unknown) => live && setProblem(errorMessage(e)),
      )
      .finally(() => live && setBusy(false));
    return () => void (live = false);
  }, [open, file, archiveId, draft]);

  // The other dungeons of the client, once placing is wanted.
  useEffect(() => {
    if (!open || others) return;
    const kind = KINDS.find((k) => k.id === "dungeon");
    if (!kind) return;
    let live = true;
    kindFiles(archiveId, kind).then(
      (f) => live && setOthers((f ?? []).filter((x) => x.name.toLowerCase().endsWith(".dg")).map((x) => ({ ...x, name: `World\\Dungeon\\${x.name}` }))),
      () => live && setOthers([]),
    );
    return () => void (live = false);
  }, [open, others, archiveId]);

  useEffect(() => {
    if (!from) return setFromPieces(null);
    let live = true;
    dungeonApi.edit(archiveId, from.entry, from.name, null, []).then(
      (v) => live && setFromPieces(v.pieces),
      (e: unknown) => live && (setFromPieces([]), setProblem(`${from.name} cannot be read: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
  }, [from, archiveId]);

  // The chosen piece follows the edits; its box is drawn.
  const current = useMemo(() => (chosen && view ? (view.pieces.find((p) => p.node === chosen.node && p.object === chosen.object) ?? null) : null), [chosen, view]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !open || !current) return;
    const drawn = drawBox(current);
    stage.scene.add(drawn.helper);
    stage.draw();
    return () => (stage.scene.remove(drawn.helper), drawn.dispose(), stage.draw());
  }, [handle, open, current]);

  const edit = async (op: DungeonOp) => {
    if (!view || !file) return;
    const next = withDungeonOp(draft, { base: view.base, name: file.name, seen: view.seen }, op);
    try {
      setBusy(true);
      const v = await dungeonApi.edit(archiveId, file.entry, next.name ?? file.name, next.base, next.ops);
      setProblem(null);
      if (!(await keep(next))) return;
      setView(v);
      setChosen(selectedAfter(op, v.pieces));
    } catch (e) {
      setProblem(`Not done: ${errorMessage(e)}`);
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    if (!file || !draft.base || !draft.seen || !draft.ops.length) return;
    try {
      setBusy(true);
      const r = await dungeonApi.save(archiveId, file.entry, draft.name ?? file.name, draft.seen, draft.base, draft.ops);
      if (r.changes) keepChanges({ ...r.changes, replaced: [] });
      await keep(NO_DUNGEON_DRAFT);
      toast("ok", `${r.message} The view draws the saved dungeon when the map is opened again.`);
    } catch (e) {
      toast("error", `${file.name} was not saved. Its edits are still here. ${errorMessage(e)}`);
    } finally {
      setBusy(false);
    }
  };
  const look = (p: DungeonPiece) => handle.current?.goTo((p.min[0] + p.max[0]) / 2, p.min[1], (p.min[2] + p.max[2]) / 2, Math.max(8, p.max[0] - p.min[0], p.max[2] - p.min[2]));
  const choose = (p: DungeonPiece) => (setChosen(p), setAt([p.max[0], p.min[1], p.min[2]]), look(p));

  const shown = useMemo(() => piecesLike(view?.pieces ?? [], text), [view, text]);
  const step = (s: V3) => current && void edit(moveOp(current, s, grid));
  const place = source && (
    <Button disabled={busy || !view} onClick={() => void edit(placeOp(source, from, at, grid, quarters, solid))} title="Places a copy of the chosen source piece with its low corner at the place given, snapped to the grid">
      Place
    </Button>
  );

  const body = open && (
    <Float tool={tool} title="Dungeon builder">
      {/* A window scrolls by itself. */}
      <div role="group" aria-label="Dungeon builder" className={tool ? "flex w-[24rem] flex-col gap-2 p-2 text-xs text-text-1" : "flex max-h-[70vh] w-[24rem] flex-col gap-2 overflow-y-auto rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
        {file === null && <p role="note" className="text-warn">World\Dungeon\{layout} is not in this client.</p>}
        {view && (
          <p className="text-2xs text-text-2">
            {view.title}: {formatCount(view.pieces.length)} pieces, {formatCount(view.textures.length)} textures, {view.lightmaps} lightmaps. The view draws the dungeon as saved; the gold box is the chosen piece with the edits. A move, turn or delete takes the piece's collision along when it is the piece's own; when it cannot be told from its neighbours', only its share of its node's collision is rebuilt and the rest stays where it was (each edit's words say which). Unsaved edits are kept until Save or Discard, also when the tab or the studio closes.
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-1">
            Grid
            <select aria-label="Grid" value={grid} onChange={(e) => setGrid(Number(e.target.value))} className="h-6 rounded-sm border border-line bg-bg-0 px-1 text-xs">
              {GRIDS.map((g) => (
                <option key={g} value={g}>{g}</option>
              ))}
            </select>
          </label>
          <Button icon={Undo2} disabled={busy || !draft.ops.length} onClick={() => void keep(undoDungeon(draft))} title="Takes the last edit back">
            Undo
          </Button>
          <Button tone="primary" disabled={busy || !draft.ops.length} onClick={() => void save()} title="Saves the dungeon, and the lightmaps pieces of other dungeons bring, into the client's change list: save the client to write them into data.saf">
            Save
          </Button>
          <Button icon={Trash2} tone="ghost" disabled={busy || !draft.ops.length} onClick={() => useApp.getState().askConfirm({ title: "Discard the dungeon's edits?", text: `The ${formatCount(draft.ops.length)} unsaved edits of ${file?.name ?? layout} are forgotten. This cannot be undone.`, yes: "Discard", onYes: () => void keep(NO_DUNGEON_DRAFT) })} title="Forgets every unsaved edit of this dungeon">
            Discard
          </Button>
        </div>
        {current && (
          <div role="group" aria-label="The chosen piece" className="flex flex-col gap-1 rounded-xs border border-line p-1.5">
            <span className="truncate font-medium">{pieceLabel(current)}</span>
            <span className="text-2xs text-text-2">
              {formatCount(current.triangles)} triangles; from {current.min.map((v) => v.toFixed(2)).join(", ")}
            </span>
            <div className="flex flex-wrap gap-1">
              <Button disabled={busy} onClick={() => step([-1, 0, 0])} title="One grid step west (−x)">−x</Button>
              <Button disabled={busy} onClick={() => step([1, 0, 0])} title="One grid step east (+x)">+x</Button>
              <Button disabled={busy} onClick={() => step([0, 0, -1])} title="One grid step south (−z)">−z</Button>
              <Button disabled={busy} onClick={() => step([0, 0, 1])} title="One grid step north (+z)">+z</Button>
              <Button disabled={busy} onClick={() => step([0, -1, 0])} title="One grid step down">Down</Button>
              <Button disabled={busy} onClick={() => step([0, 1, 0])} title="One grid step up">Up</Button>
              <Button disabled={busy} onClick={() => step([0, 0, 0])} title="Puts its low corner on the grid">Snap</Button>
            </div>
            <div className="flex flex-wrap gap-1">
              <Button disabled={busy} onClick={() => void edit(turnOp(current, 1))} title="A quarter turn about the middle of its box">Turn left</Button>
              <Button disabled={busy} onClick={() => void edit(turnOp(current, -1))} title="A quarter turn the other way">Turn right</Button>
              <Button disabled={busy} onClick={() => (setFrom(null), setSource(current))} title="Chooses it as the piece to place a copy of">Copy</Button>
              <Button tone="danger" disabled={busy} onClick={() => void edit(deleteOp(current))} title="Takes it out of its node">Delete</Button>
            </div>
          </div>
        )}
        <div role="group" aria-label="Place a piece" className="flex flex-col gap-1 rounded-xs border border-line p-1.5">
          <label className="flex items-center gap-2">
            <span className="shrink-0">From</span>
            <select
              aria-label="Dungeon to take a piece from"
              value={from?.entry ?? ""}
              onChange={(e) => {
                const o = others?.find((x) => x.entry === Number(e.target.value));
                setFrom(o ? { entry: o.entry, name: o.name } : null);
                setSource(null);
              }}
              className="h-6 min-w-0 flex-1 rounded-sm border border-line bg-bg-0 px-1 text-xs"
            >
              <option value="">This dungeon (Copy on a chosen piece)</option>
              {(others ?? []).filter((o) => o.entry !== file?.entry).map((o) => (
                <option key={o.entry} value={o.entry}>{o.name}</option>
              ))}
            </select>
          </label>
          {from && (
            <select aria-label="Piece to place" value={source ? `${source.node}:${source.object}` : ""} onChange={(e) => setSource(fromPieces?.find((p) => `${p.node}:${p.object}` === e.target.value) ?? null)} className="h-6 rounded-sm border border-line bg-bg-0 px-1 text-xs">
              <option value="">{fromPieces ? "Choose a piece" : "Reading…"}</option>
              {(fromPieces ?? []).map((p) => (
                <option key={`${p.node}:${p.object}`} value={`${p.node}:${p.object}`}>{pieceLabel(p)}</option>
              ))}
            </select>
          )}
          {source && <span className="truncate text-2xs text-text-2">Placing {pieceLabel(source)}{from ? ` of ${from.name}, with its lightmap` : ""}</span>}
          <div className="flex flex-wrap items-center gap-1">
            {(["x", "y", "z"] as const).map((axis, k) => (
              <label key={axis} className="flex items-center gap-0.5">
                {axis}
                <input type="number" step={grid} value={at[k]} aria-label={`Place at ${axis}`} onChange={(e) => setAt((now) => now.map((v, i) => (i === k ? Number(e.target.value) || 0 : v)) as V3)} className="h-6 w-16 rounded-sm border border-line bg-bg-0 px-1 text-xs tabular" />
              </label>
            ))}
            <select aria-label="Turn" value={quarters} onChange={(e) => setQuarters(Number(e.target.value))} className="h-6 rounded-sm border border-line bg-bg-0 px-1 text-xs">
              {[0, 1, 2, 3].map((q) => (
                <option key={q} value={q}>{q * 90}°</option>
              ))}
            </select>
          </div>
          <div className="flex items-center gap-2">
            <Switch on={solid} onChange={setSolid} title="Its triangles are added to the dungeon's collision, so it can be walked on and bumped into">Solid</Switch>
            {place}
          </div>
        </div>
        <input aria-label="Search the pieces" placeholder="Search the pieces by texture" value={text} onChange={(e) => setText(e.target.value)} className="h-6 rounded-sm border border-line bg-bg-0 px-1.5 text-xs" />
        <ul aria-label="The dungeon's pieces" className="max-h-48 min-h-0 overflow-y-auto">
          {shown.slice(0, SHOWN).map((p) => (
            <li key={`${p.node}:${p.object}`}>
              <button type="button" aria-pressed={current === p} onClick={() => choose(p)} className={cx("w-full truncate rounded-xs px-1 py-0.5 text-left hover:bg-bg-3", current === p && "bg-gold/20")}>
                {pieceLabel(p)}
              </button>
            </li>
          ))}
        </ul>
        {elsewhere && (
          <Button onClick={() => void load().then(setProblem)} title="Shows the edits the other tab or window kept; the ones here that were not kept are forgotten">
            Load theirs
          </Button>
        )}
        {(problem || busy) && (
          <p role={problem ? "note" : "status"} className={cx("text-2xs", problem ? "text-warn" : "text-text-2")}>
            {problem ?? "Reading the dungeon…"}
          </p>
        )}
        {view && view.notes.length > 0 && <p className="text-2xs text-text-2">{view.notes.at(-1)}</p>}
        {view && view.newLightmaps.length > 0 && <p className="text-2xs text-text-2">Save adds the lightmaps brought: {view.newLightmaps.join(", ")}.</p>}
      </div>
    </Float>
  );
  // Opened by the workspace's menus, it is the window alone: closed, nothing.
  if (tool) return body || null;
  return (
    <div className="flex max-w-md flex-col gap-1.5">
      <Button icon={Blocks} aria-pressed={open} onClick={() => setOpen(!open)} title="Build the dungeon from its pieces: move, turn, copy or take out a piece, or place one of another dungeon">
        Dungeon builder{draft.ops.length ? ` (${formatCount(draft.ops.length)})` : ""}
      </Button>
      {body}
    </div>
  );
}
