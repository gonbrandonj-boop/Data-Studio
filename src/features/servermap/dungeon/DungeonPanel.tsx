// The dungeon builder of a dungeon map's 3D view: the pieces of its client .DG (an object of an octree node each)
// listed, one chosen and moved by grid steps, turned a quarter, taken out, or copied; a piece of another .DG of the
// client placed. Each button is one edit the panel keeps (Undo drops the last); the backend applies them to the file as
// it is now and refuses what the client would not read. Save stages the .DG in the client's change list, with the
// lightmaps pieces of other dungeons bring. The edits are kept by the client and the .DG (dungeonDraftKey) until Save or
// Discard: closing the tab or the studio loses none. The view draws the dungeon as saved: a gold box shows where the
// chosen piece is with the edits.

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
import { kindFiles } from "../library/kindFiles";
import { KINDS } from "../library/library";
import { deleteOp, dungeonDraftKey, dungeonDraftText, GRIDS, keepDungeonDraft, moveOp, NO_DUNGEON_DRAFT, pieceLabel, piecesLike, placeOp, readDungeonDraft, selectedAfter, turnOp, undoDungeon, withDungeonOp, type DungeonDraft } from "./dungeon";

/** The most pieces listed at once; a search finds the others. */
const SHOWN = 150;
/** The edits by their key, while the studio runs: where the browser's storage refuses them, they live here. */
const drafts = new Map<string, DungeonDraft>();
/** The keys whose last keep the browser's storage refused: the edits held here are newer than anything it holds. */
const unsynced = new Set<string>();

function storage(): Storage | null {
  try {
    return localStorage;
  } catch {
    return null;
  }
}

/** The edits kept under `key`, and the stored text they were read from: this run's where the browser's storage is
 *  missing or refused the last keep, else the storage's. A stored draft that is not one is taken out and said (`note`). */
function keptDraft(key: string): { draft: DungeonDraft; raw: string | null; note: string | null } {
  const store = storage();
  if (!store || unsynced.has(key)) return { draft: drafts.get(key) ?? NO_DUNGEON_DRAFT, raw: null, note: null };
  let note: string | null = null;
  const draft = readDungeonDraft(store.getItem(key), (why) => {
    note = `The dungeon's kept edits were dropped: ${why}.`;
    try {
      store.removeItem(key);
    } catch {
      // Left there: it is dropped again when it is next read.
    }
  });
  return { draft, raw: store.getItem(key), note };
}

const OTHER_TAB = "Another tab or window changed this dungeon's edits: theirs are shown now, and this edit was not kept. Do it again on them.";

export interface DungeonPanelProps {
  archiveId: number;
  /** The .DG the map's .wld names, below World\Dungeon. */
  layout: string;
  handle: RefObject<StageHandle | null>;
}

/** The chosen piece's box, gold, over everything. In the scene, z is the map's -z. */
function drawBox(p: DungeonPiece) {
  const box = new THREE.Box3(new THREE.Vector3(p.min[0], p.min[1], -p.max[2]), new THREE.Vector3(p.max[0], p.max[1], -p.min[2]));
  const helper = new THREE.Box3Helper(box, new THREE.Color(0xe2bf76));
  (helper.material as THREE.LineBasicMaterial).depthTest = false;
  helper.renderOrder = 12;
  return { helper, dispose: () => (helper.geometry.dispose(), (helper.material as THREE.Material).dispose()) };
}

export default function DungeonPanel({ archiveId, layout, handle }: DungeonPanelProps) {
  const toast = useApp((s) => s.toast);
  const clientPath = useApp((s) => s.archives[archiveId]?.path ?? `client ${archiveId}`);
  const key = dungeonDraftKey(clientPath, `World\\Dungeon\\${layout}`);
  const [open, setOpen] = useState(false);
  const [file, setFile] = useState<{ entry: number; name: string } | null | undefined>(undefined);
  const [draft, setDraftState] = useState<DungeonDraft>(() => drafts.get(key) ?? NO_DUNGEON_DRAFT);
  // The stored text this panel last read or kept: a keep over anything else would overwrite another tab's edits.
  const seen = useRef<string | null>(null);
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

  const load = useCallback(() => {
    const got = keptDraft(key);
    seen.current = got.raw;
    setDraftState(got.draft);
    return got.note;
  }, [key]);
  /** `d` kept, whether it was: refused when another tab or window kept its edits since (theirs are then shown). */
  const keep = useCallback(
    (d: DungeonDraft): boolean => {
      const store = storage();
      const kept = store ? keepDungeonDraft(store, key, d, unsynced.has(key) ? store.getItem(key) : seen.current) : "failed";
      if (kept === "other") {
        setProblem(load() ?? OTHER_TAB);
        return false;
      }
      if (d.ops.length) drafts.set(key, d);
      else drafts.delete(key);
      if (kept === "failed") {
        unsynced.add(key);
        if (d.ops.length) setProblem("The edits could not be kept on this computer: they are lost when the studio closes. Save them first.");
      } else unsynced.delete(key);
      seen.current = store ? store.getItem(key) : dungeonDraftText(d);
      setDraftState(d);
      return true;
    },
    [key, load],
  );
  useEffect(() => setProblem(load()), [load]);
  // Another window's keep of the same .DG: shown here, unless this one holds newer edits the storage refused.
  useEffect(() => {
    const changed = (e: StorageEvent) => {
      if (e.key !== key || e.newValue === seen.current) return;
      if (unsynced.has(key)) return setProblem("Another window kept other edits of this dungeon: the ones here are not kept on this computer, so Save or Discard here decides.");
      setProblem(load() ?? "Another window changed this dungeon's edits: theirs are shown now.");
    };
    window.addEventListener("storage", changed);
    return () => window.removeEventListener("storage", changed);
  }, [key, load]);

  // The map's .DG in the client.
  useEffect(() => {
    if (!open || file !== undefined) return;
    let live = true;
    const name = `World\\Dungeon\\${layout}`;
    mapsApi.files(archiveId, [name]).then(
      ([entry]) => live && setFile(entry === null || entry === undefined ? null : { entry, name }),
      (e: unknown) => live && (setFile(null), setProblem(errorMessage(e))),
    );
    return () => void (live = false);
  }, [open, file, archiveId, layout]);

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
      if (!keep(next)) return;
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
      keep(NO_DUNGEON_DRAFT);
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

  return (
    <div className="flex max-w-md flex-col gap-1.5">
      <Button icon={Blocks} aria-pressed={open} onClick={() => setOpen(!open)} title="Build the dungeon from its pieces: move, turn, copy or take out a piece, or place one of another dungeon">
        Dungeon builder{draft.ops.length ? ` (${formatCount(draft.ops.length)})` : ""}
      </Button>
      {open && (
        <div role="group" aria-label="Dungeon builder" className="flex max-h-[70vh] w-[24rem] flex-col gap-2 overflow-y-auto rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1">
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
            <Button icon={Undo2} disabled={busy || !draft.ops.length} onClick={() => keep(undoDungeon(draft))} title="Takes the last edit back">
              Undo
            </Button>
            <Button tone="primary" disabled={busy || !draft.ops.length} onClick={() => void save()} title="Saves the dungeon, and the lightmaps pieces of other dungeons bring, into the client's change list: save the client to write them into data.saf">
              Save
            </Button>
            <Button icon={Trash2} tone="ghost" disabled={busy || !draft.ops.length} onClick={() => useApp.getState().askConfirm({ title: "Discard the dungeon's edits?", text: `The ${formatCount(draft.ops.length)} unsaved edits of ${file?.name ?? layout} are forgotten. This cannot be undone.`, yes: "Discard", onYes: () => keep(NO_DUNGEON_DRAFT) })} title="Forgets every unsaved edit of this dungeon">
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
          {(problem || busy) && (
            <p role={problem ? "note" : "status"} className={cx("text-2xs", problem ? "text-warn" : "text-text-2")}>
              {problem ?? "Reading the dungeon…"}
            </p>
          )}
          {view && view.notes.length > 0 && <p className="text-2xs text-text-2">{view.notes.at(-1)}</p>}
          {view && view.newLightmaps.length > 0 && <p className="text-2xs text-text-2">Save adds the lightmaps brought: {view.newLightmaps.join(", ")}.</p>}
        </div>
      )}
    </div>
  );
}
