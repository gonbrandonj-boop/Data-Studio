// The tool row of a server map's 3D page: Select (Q), Move (W), Turn (E), Size (R), and more than one thing selected
// (Ctrl+click, a box drawn with the left button on empty ground, "Select all like this"). The handles move them all as
// one undo step of each half; Copy, Paste under the pointer, Duplicate (Ctrl+D) and Delete take both halves of a portal,
// NPC or ladder. A new monster or respawn area is drawn as a box on the ground; a guard's points are added and taken
// out. Escape, a lost pointer or a lost focus end a gesture with nothing written. The rows' rules: serverRows.ts and
// clientRows.ts; the pointer's gestures: gestures.ts.

import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type RefObject } from "react";
import * as THREE from "three";
import { api, errorMessage, type ServerMapView, type TableState } from "../../../lib/api";
import { NO_DRAFT, type MapDraft, type MapOp } from "../../../lib/legacy/mapEditApi";
import { useApp } from "../../../stores/app";
import { stepLinks } from "../../table/stepLinks";
import { still } from "../../gameview/gameView";
import type { LayerDef, MapSel, WorldDoc } from "../../world/mapModel";
import { hitsAt } from "../../legacy/move3d";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import { hitsOf, under, type Kind, type Layer } from "../shapes";
import { arrowStep } from "../steps";
import type { Aimed } from "../useDrag";
import { boundsOf, clientPick, keyOf, likeThis, serverPick, spotOf, toggled, unpaired, withHalves, type Picked, type Rect, type Spot } from "./picked";
import { copiedRows, countOf, movedRows, newArea, pointAdded, pointRemoved, removedRows, staleWhy, type Row, type RowsEdit, type Seen } from "./serverRows";
import { copiedMany, movedMany, removedMany, type By } from "./clientRows";
import { editRows } from "./rowsApi";
import { drawPicks } from "./drawPicks";
import { useGestures } from "./gestures";
import { groundUnder } from "./groundHit";
import { logOf, next as nextGesture, recorded, stepped, withGesture, withoutGesture } from "./gestureLog";

export type Mode = "select" | "move" | "turn" | "size" | "area" | "respawn";

export interface ClientSide {
  sel: MapSel | null;
  doc: WorldDoc | null;
  file: WorldDoc | null;
  read: string;
  draft: MapDraft | null;
  layers: LayerDef[];
  visible: Record<string, boolean>;
  /** Whether the edit was made; a refusal is said with `about`. */
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<boolean>;
  deselect: () => void;
}

export interface ToolArgs {
  tableId: number;
  view: ServerMapView | null;
  map: ClientMap | null;
  layers: Layer[];
  handle: RefObject<StageHandle | null>;
  aim: (x: { clientX: number; clientY: number; target: EventTarget | null }) => Aimed | null;
  /** `view` is the table as it is now. */
  fresh: boolean;
  run: (fn: () => Promise<TableState>) => Promise<boolean>;
  server: { list: Kind; row: number } | null;
  show: (list: Kind, row: number | null) => void;
  client: ClientSide;
  /** A value typed on the panel is not saved yet; `refuse` says so. */
  typing: () => boolean;
  refuse: () => void;
  /** Another gesture holds the pointer. */
  busy: () => boolean;
  /** Shows or hides the turning ring (useGizmo). */
  ring: (on: boolean) => void;
  say: (words: string) => void;
  announce: (words: string) => void;
}

/** What was copied last, in any map's page: the rows, where their middle stood, and what each held (`keyOf`), so that a
 *  row number that names another row by the paste is not copied. */
let clip: { tableId: number; picks: Picked[]; at: Spot; keys: string[] } | null = null;
/** The table's revision as the editor knows it. */
const revisionOf = (tableId: number) => useApp.getState().tables[tableId]?.state.revision;

const NAMES: Record<Kind, string> = { monster_areas: "monster area", npcs: "NPC", portals: "portal", respawn_areas: "respawn area", ladders: "ladder", named_areas: "named area" };

const serverRows = (picks: readonly Picked[]): Row[] => picks.flatMap((p) => (p.half === "server" ? [{ list: p.list, row: p.row }] : []));
const clientSels = (picks: readonly Picked[]): MapSel[] => picks.flatMap((p) => (p.half === "client" ? [{ layer: p.layer, row: p.row }] : []));

export function useMapTools(a: ToolArgs) {
  const latest = useRef(a);
  latest.current = a;
  const [mode, setModeNow] = useState<Mode>("move");
  const [many, setMany] = useState<Picked[]>([]);
  const pointer = useRef<{ clientX: number; clientY: number; target: EventTarget | null } | null>(null);
  // The many chosen are rows by their number: an edit of either half not made here (an undo, the panel, the grid) can
  // give the number to another row, so they are let go. A gesture here sets `stamp` to what it leaves before it is shown.
  const revision = useApp((s) => s.tables[a.tableId]?.state.revision), ops = a.client.draft?.ops.length ?? 0;
  const stamp = useRef({ revision, ops });
  useEffect(() => {
    if (stamp.current.revision === revision && stamp.current.ops === ops) return;
    stamp.current = { revision, ops };
    setMany([]);
  }, [revision, ops]);

  // The things chosen: those of a gesture of many, else the one selected on either half.
  const primary = useMemo<Picked[]>(() => (a.server ? [serverPick(a.server.list, a.server.row)] : a.client.sel ? [clientPick(a.client.sel)] : []), [a.server, a.client.sel]);
  const picks = many.length > 0 ? many : primary;
  // A new reading of the rows keeps only the picks that are still there.
  const { view, layers } = a, doc = a.client.doc;
  useEffect(() => {
    setMany((now) => now.filter((p) => spotOf(p, layers, doc) !== null));
  }, [view, layers, doc]);

  const setMode = (m: Mode) => {
    setModeNow(m);
    latest.current.ring(m === "turn");
  };

  // ---- the screen ----
  const screenOf = () => {
    const camera = a.handle.current?.camera, canvas = a.handle.current && (pointer.current?.target as HTMLCanvasElement | null);
    if (!camera || !(canvas instanceof HTMLCanvasElement)) return null;
    const r = canvas.getBoundingClientRect();
    camera.updateMatrixWorld();
    return (s: Spot) => {
      const v = new THREE.Vector3(s.x, s.y, -s.z).applyMatrix4(camera.matrixWorldInverse);
      if (v.z >= 0) return null;
      v.applyMatrix4(camera.projectionMatrix);
      return { x: r.left + ((v.x + 1) / 2) * r.width, y: r.top + ((1 - v.y) / 2) * r.height };
    };
  };
  const clientShown = () => {
    const c = latest.current.client;
    return c.doc ? { doc: c.doc, layers: c.layers.filter((l) => c.visible[l.id]) } : null;
  };

  /** The thing under the pointer, of either half: the server's first, as a click takes them. */
  const pickUnder = (x: { clientX: number; clientY: number; target: EventTarget | null }): Picked | null => {
    const { aim, map } = latest.current, aimed = aim(x);
    if (!aimed || !map) return null;
    const hit = under(hitsOf(aimed.ray, latest.current.layers, map, aimed.pixel));
    if (hit) return serverPick(hit.list, hit.row);
    const shown = clientShown(), screen = screenOf();
    if (!shown || !screen) return null;
    const { from, way } = aimed.ray, ray = { from: { x: from[0], y: from[1], z: from[2] }, way: { x: way[0], y: way[1], z: way[2] } };
    const [first] = hitsAt(shown.doc, shown.layers, { x: x.clientX, y: x.clientY }, (p) => screen(p), ray, true);
    return first ? clientPick(first) : null;
  };

  // ---- writing ----
  const ready = () => {
    const l = latest.current;
    if (!l.view || !l.map) return false;
    if (l.typing()) return (l.refuse(), false);
    if (!l.fresh) return (l.say("The map is being read again: do it once more in a moment."), false);
    return true;
  };
  /** The table's revision after `parts`, null when there were none; false when they were refused (and said). */
  const writeServer = async (parts: RowsEdit[], seen = revisionOf(latest.current.tableId)): Promise<number | null | false> => {
    const l = latest.current;
    if (parts.length === 0) return null;
    let after: number | null = null;
    try {
      const ok = await l.run(async () => {
        const { state } = await editRows(l.tableId, parts, seen);
        stamp.current.revision = after = state.revision;
        return state;
      });
      return ok && after;
    } catch (e) {
      l.say(errorMessage(e));
      return false;
    }
  };
  /** Checks the client's step on the tab's edits as they are, so that a refused one is said before the server's half is written. */
  const clientTry = (next: (d: MapDraft) => MapDraft): string | null => {
    try {
      next(latest.current.client.draft ?? NO_DRAFT);
      return null;
    } catch (e) {
      return errorMessage(e);
    }
  };
  /** Both halves of a gesture, or neither: the client's first, which is taken back exactly when the server refuses its
   *  half; then one step of the gesture log (gestureLog.ts). true: both halves were written. `seen`: what it was worked
   *  out on, refused when the map is no longer that (the session refuses another revision too). */
  const both = async (parts: RowsEdit[], next: ((d: MapDraft) => MapDraft) | null, about: string, seen?: Seen): Promise<boolean> => {
    const l = latest.current, why = (seen && staleWhy(seen, revisionOf(l.tableId), l.client.read, l.client.draft?.base ?? null)) || (next && clientTry(next));
    if (why) return (l.say(why), false);
    let half: { from: number; ops: MapOp[] } | null = null;
    const mine = next && ((d: MapDraft) => {
      const out = next(d);
      half = { from: d.ops.length, ops: out.ops.slice(d.ops.length) };
      stamp.current.ops = out.ops.length;
      return out;
    });
    if (mine && !(await l.client.edit(mine, `${about}: the client's half was refused, and nothing changed: `))) return false;
    const client = half as { from: number; ops: MapOp[] } | null;
    const written = await writeServer(parts, seen ? seen.revision : revisionOf(l.tableId));
    if (written === false) {
      if (client?.ops.length) {
        const back = await l.client.edit((d) => withoutGesture(d, client), "The client's half could not be taken back: ");
        l.say(back ? "The server's half was refused, so the client's half was taken back: nothing changed" : "The server's half was refused and the client's half stays: Undo takes it back");
      }
      return false;
    }
    if (written !== null && client?.ops.length) recorded(logOf(l.tableId), { revision: written, ...client, about });
    l.announce(about);
    return true;
  };

  /** The gesture of both halves the next Undo or Redo takes whole; null when the next step is not one. */
  const canStep = (verb: "Undo" | "Redo") => {
    const l = latest.current;
    return nextGesture(logOf(l.tableId), verb, revisionOf(l.tableId), l.client.draft ?? NO_DRAFT);
  };
  /** One Undo or Redo of the last gesture's both halves; false when the next step is not one (each half steps alone). */
  const stepBoth = async (verb: "Undo" | "Redo"): Promise<boolean> => {
    const l = latest.current, log = logOf(l.tableId), g = canStep(verb);
    if (!g) return false;
    const there = (d: MapDraft) => (verb === "Undo" ? withoutGesture(d, g) : withGesture(d, g));
    // The client's half first: it is put back exactly when the table's step fails.
    if (!(await l.client.edit(there, `${verb} of "${g.about}" was not done: `))) return true;
    let after: number | null = null;
    const ok = await l.run(async () => {
      const state = await (verb === "Undo" ? api.tableUndo : api.tableRedo)(l.tableId);
      after = state.revision;
      return state;
    });
    if (!ok || after === null) {
      const back = await l.client.edit((d) => (verb === "Undo" ? withGesture(d, g) : withoutGesture(d, g)), "The client's half could not be put back: ");
      l.say(back ? `${verb} of "${g.about}" was refused by the table: neither half changed` : `${verb} of "${g.about}" stepped the client's half only`);
      return true;
    }
    stepped(log, verb, g, after);
    l.announce(`${verb === "Undo" ? "Undone" : "Redone"}, both halves: ${g.about}`);
    return true;
  };
  useEffect(() => {
    const id = a.tableId;
    stepLinks.set(id, (verb) => (canStep(verb) ? () => stepBoth(verb) : null));
    return () => void stepLinks.delete(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a.tableId]);

  /** Every pick moved by (dx, dz) whole steps: one undo step of each half. */
  const moveAll = (dx: number, dz: number, all = picks) => {
    const l = latest.current, x = Math.round(dx), z = Math.round(dz);
    if ((!x && !z) || !ready() || !l.view || !l.map) return;
    const sels = clientSels(all), c = l.client;
    const next = sels.length && c.file ? movedMany(c.file, c.read, sels, { x, y: 0, z }) : null;
    void both(movedRows(l.view, serverRows(all), x, z, l.map), next, `${all.length} things moved`);
  };

  // ---- copy, paste, duplicate, delete ----
  const middle = (all: readonly Picked[]) => boundsOf(all.map((p) => spotOf(p, latest.current.layers, latest.current.client.doc)));
  const copy = () => {
    const l = latest.current, at = middle(picks);
    if (!l.view || !at || picks.length === 0) return void l.say("Select something to copy first.");
    const all = l.client.doc ? withHalves(picks, l.view, l.client.doc) : picks;
    const view = l.view, doc = l.client.doc;
    clip = { tableId: l.tableId, picks: all, at, keys: all.map((p) => keyOf(p, view, doc)) };
    l.announce(`${all.length} thing${all.length === 1 ? "" : "s"} copied, with their other halves`);
  };
  const pasteBy = (by: By, from: { picks: Picked[] }) => {
    const l = latest.current, c = l.client;
    if (!ready() || !l.view || !l.map) return;
    if (c.doc) {
      const why = unpaired(from.picks, l.view, c.doc);
      if (why) return void l.say(why);
    }
    const parts = copiedRows(l.view, serverRows(from.picks), by.x, by.z, l.map);
    if (typeof parts === "string") return void l.say(parts);
    const sels = clientSels(from.picks), view = l.view;
    const next = sels.length && c.file && c.doc ? copiedMany(c.file, c.read, c.doc, sels, by, l.map.floor) : null;
    // The copies are chosen once they are there: after the last rows of their lists.
    const counts = new Map<Kind, number>();
    const chosen = serverRows(from.picks).map((r) => {
      const n = (counts.get(r.list) ?? countOf(view, r.list)) + 0;
      counts.set(r.list, n + 1);
      return serverPick(r.list, n);
    });
    void both(parts, next, `${from.picks.length} thing${from.picks.length === 1 ? "" : "s"} added`).then((ok) => ok && setMany(chosen.length > 1 ? chosen : []));
  };
  const paste = () => {
    const l = latest.current;
    if (!clip) return void l.say("Nothing is copied yet: select something and press Ctrl+C.");
    if (clip.tableId !== l.tableId) return void l.say("What was copied is of another map: paste it there, or copy it again here.");
    const { view, client } = l, kept = clip;
    if (!view || kept.picks.some((p, i) => keyOf(p, view, client.doc) !== kept.keys[i])) return void l.say("What was copied was changed, moved or taken out since: copy it again.");
    const p = pointer.current, aimed = p && l.aim(p), ground = aimed && l.map && groundUnder(aimed, l.map);
    if (!ground) return void l.say("Point at the ground where the copy is to go, then paste.");
    pasteBy({ x: Math.round(ground.x - clip.at.x), y: 0, z: Math.round(ground.z - clip.at.z) }, clip);
  };
  const duplicate = () => {
    const l = latest.current, at = middle(picks);
    if (!l.view || !at) return void l.say("Select something to duplicate first.");
    const all = l.client.doc ? withHalves(picks, l.view, l.client.doc) : picks;
    pasteBy({ x: Math.max(2, Math.ceil(at.size) + 2), y: 0, z: 0 }, { picks: all });
  };
  const remove = () => {
    const l = latest.current, c = l.client;
    if (!l.view || picks.length === 0) return void l.say("Select something to delete first.");
    if (!ready()) return;
    const all = c.doc ? withHalves(picks, l.view, c.doc) : picks;
    const parts = removedRows(l.view, serverRows(all));
    if (typeof parts === "string") return void l.say(parts);
    let next: ((d: MapDraft) => MapDraft) | null = null;
    try {
      next = clientSels(all).length && c.doc ? removedMany(c.doc, c.read, clientSels(all)) : null;
    } catch (e) {
      return void l.say(errorMessage(e));
    }
    void both(parts, next, `${all.length} thing${all.length === 1 ? "" : "s"} deleted`).then((ok) => {
      if (!ok) return;
      setMany([]);
      l.show(l.server?.list ?? "monster_areas", null);
      c.deselect();
    });
  };
  const selectLike = () => {
    const l = latest.current, first = picks[0];
    if (!first) return void l.say("Select one thing first: all of its kind are then selected.");
    setMany(likeThis(first, l.layers, clientShown()));
  };

  // ---- a guard's points ----
  const npc = a.server?.list === "npcs" ? a.server.row : null;
  const addPoint = () => {
    const l = latest.current;
    if (npc === null || !l.view || !ready()) return;
    const part = pointAdded(l.view, npc, l.view.size);
    if (typeof part === "string") return void l.say(part);
    void writeServer([part]).then((ok) => ok !== false && l.announce(`A point added to NPC ${npc}'s way`));
  };
  const removePoint = (point: number) => {
    const l = latest.current;
    if (npc === null || !l.view || !ready()) return;
    const part = pointRemoved(l.view, npc, point);
    if (typeof part === "string") return void l.say(part);
    void writeServer([part]).then((ok) => ok !== false && l.announce(`Point ${point} of NPC ${npc}'s way taken out`));
  };

  // ---- a new area drawn on the ground ----
  const drawn = (box: { x0: number; z0: number; x1: number; z1: number }, list: "monster_areas" | "respawn_areas") => {
    const l = latest.current;
    if (!l.view || !l.map || !ready()) return;
    const selected = l.server?.list === list ? l.server.row : null, last = countOf(l.view, list) - 1;
    const part = newArea(l.view, list, box, selected ?? (list === "respawn_areas" && last >= 0 ? last : null), l.map);
    if (typeof part === "string") return void l.say(part);
    const row = countOf(l.view, list);
    void writeServer([part]).then((ok) => {
      if (ok === false) return;
      setModeNow("move");
      l.show(list, row);
      l.announce(`A new ${NAMES[list]} added`);
    });
  };

  const g = useGestures({ latest, mode, picks, many, setMany, pointer, screenOf, pickUnder, clientShown, moveAll, drawn });

  // ---- drawing what is chosen ----
  const shownPicks = many.length > 0 || g.by ? picks : [];
  useEffect(() => {
    const stage = a.handle.current;
    const spots = shownPicks.map((p) => spotOf(p, layers, doc)).filter((s): s is Spot => !!s);
    if (!stage || (!spots.length && !g.box && !g.corners.length)) return;
    const d = drawPicks(spots, g.by ?? { x: 0, z: 0 }, g.box, g.corners);
    stage.scene.add(d.group);
    stage.draw();
    return () => (stage.scene.remove(d.group), d.dispose(), stage.draw());
  }, [a.handle, shownPicks, layers, doc, g.by, g.box, g.corners]);

  // ---- keys ----
  const onKey = (x: KeyboardEvent<HTMLDivElement>): boolean => {
    if (!(x.target instanceof HTMLCanvasElement) && x.target !== x.currentTarget) return false;
    const ctrl = x.ctrlKey || x.metaKey, plain = !ctrl && !x.altKey && !x.shiftKey;
    const take = (run: () => void) => (x.preventDefault(), run(), true);
    // Ctrl+Z and Ctrl+Y take a gesture of both halves whole; other steps go to the halves' own Undo.
    const verb = !ctrl || x.altKey ? null : x.code === "KeyZ" && !x.shiftKey ? "Undo" : x.code === "KeyY" || x.code === "KeyZ" ? "Redo" : null;
    if (verb && canStep(verb)) return take(() => void stepBoth(verb));
    if (plain && x.code === "KeyQ") return take(() => setMode("select"));
    if (plain && x.code === "KeyW") return take(() => setMode("move"));
    if (plain && x.code === "KeyE") return take(() => setMode("turn"));
    if (plain && x.code === "KeyR") return take(() => setMode("size"));
    if (ctrl && !x.altKey && x.code === "KeyC") return take(copy);
    if (ctrl && !x.altKey && x.code === "KeyV") return take(paste);
    if (ctrl && !x.altKey && x.code === "KeyD") return take(duplicate);
    if (!ctrl && !x.altKey && x.key === "Delete") return take(remove);
    if (plain && x.key === "Escape" && (many.length > 0 || mode === "area" || mode === "respawn")) return take(() => (setMany([]), (mode === "area" || mode === "respawn") && setModeNow("move")));
    if (plain && x.code === "KeyF" && many.length > 1) {
      const at = middle(many);
      return take(() => at && a.handle.current?.goTo(at.x, at.y, at.z, Math.max(24, at.size)));
    }
    const step = many.length > 1 && !ctrl && !x.altKey && arrowStep(x.key, x.shiftKey, a.handle.current?.camera.rotation.y ?? 0);
    if (step) return take(() => !x.repeat && moveAll(step[0], step[1]));
    return false;
  };

  /** A Ctrl+click adds the thing under the pointer to what is chosen, or takes it out; a plain click lets the many go.
   *  true: the click is taken. */
  const onClick = (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }): boolean => {
    if (g.took()) return true;
    if (!(x.ctrlKey || x.metaKey) || !still(down, x) || !(x.target instanceof HTMLCanvasElement)) {
      if (still(down, x) && many.length) setMany([]);
      return false;
    }
    const p = pickUnder(x);
    if (p) setMany((now) => toggled(now.length ? now : primary, p));
    return true;
  };

  return {
    mode, setMode, many, picks, count: picks.length,
    onKey, onClick,
    onPointerDownCapture: g.onPointerDownCapture,
    onMove: (x: PointerEvent<HTMLDivElement>) => void (pointer.current = { clientX: x.clientX, clientY: x.clientY, target: x.target }),
    /** The box being drawn on the screen, relative to the page. */
    rect: g.rect as Rect | null,
    copy, paste, duplicate, remove, selectLike, addPoint, removePoint,
    /** One Undo or Redo of a gesture of both halves; false when the next step is not one. */
    step: stepBoth, canRedo: () => canStep("Redo") !== null,
    /** The selected NPC's way, for its points. */
    points: npc !== null ? (a.view?.npcs[npc]?.path.length ?? 0) : 0,
    canPaste: () => clip !== null && clip.tableId === a.tableId,
    clear: () => setMany([]),
    /** Chooses these things, as a gesture of many does (a stamp's copy). */
    choose: setMany,
    /** Whether a gesture may write now, said when not; and the write of both halves as one step each (stamps). */
    ready,
    write: both,
  };
}
