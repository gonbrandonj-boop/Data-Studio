// The tool row of a server map's 3D page: Select (Q), Move (W), Turn (E), Size (R), and more than one thing selected
// (Ctrl+click, a box drawn with the left button on empty ground, "Select all like this"). The handles move them all as
// one undo step of each half; Copy, Paste under the pointer (a copy of another map: crossPaste.ts), Duplicate (Ctrl+D)
// and Delete take both halves of a portal, NPC or ladder. A new monster or respawn area, or a client sound zone or named box, is drawn as a box on the ground; a
// guard's points are added and taken
// out. Escape, a lost pointer or a lost focus end a gesture with nothing written. The rows' rules: serverRows.ts and
// clientRows.ts; the pointer's gestures: gestures.ts.

import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type RefObject } from "react";
import * as THREE from "three";
import { mainBox } from "../splitViews.ts";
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
import { boundsOf, clientPick, keyOf, likeThis, movesAlone, npcHalves, serverPick, spotOf, toggled, unpaired, withHalves, type Picked, type Rect, type Spot } from "./picked";
import { portalHalves, portalsMoved, portalsOutOfPair, portalStep } from "./portals";
import { boxShift } from "../../legacy/move3d";
import { copiedRows, countOf, movedRows, newArea, pointAdded, pointRemoved, removedRows, staleWhy, type Row, type RowsEdit, type Seen } from "./serverRows";
import { copiedMany, joinedFrom, movedMany, removedMany, type By } from "./clientRows";
import { editRows } from "./rowsApi";
import { drawPicks } from "./drawPicks";
import { useGestures, type Drawn } from "./gestures";
import { copyLinks, type Copied } from "./altCopy";
import { boxAdded, soundNames } from "../library/added";
import { withOp } from "../library/library";
import { groundUnder } from "./groundHit";
import { logOf, next as nextGesture, nextOverSave, recorded, stepped, withGesture, withoutGesture } from "./gestureLog";
import type { CrossBody } from "./crossMap";
import { bodyOf } from "./crossRead";
import { clipApi, keptBody, keptWords } from "./clipStore";
import { pasteAcross } from "./crossPaste";
import { ladderAdded, ladderHalves, laddersOutOfPair, ladderUnpaired, objectFollows, objectsMoved, objectsShifted, withObjects } from "./ladders";
import type { Change } from "../shapes";
import { matches, shown } from "../../../lib/keyBindings";
import { groundChange, moveBy, moveInTurn, placeOf, TURN_STEP, type Change as PlaceChange } from "../../legacy/move3d";
import { add, axesOf, ontoNormal, slopeNormal, times, WORLD, type Spin } from "../../legacy/turn3d";
import { aligned, changeFor, changes, distributed, middleOf, serverStep, type AlignTo, type AxisKey, type TransformSettings } from "./transform";
import { changeBack, changeTo, rowsKept, type ManyField } from "./manyValues";
import { byKind, byName, everything, inverted, pickKey, withinRadius, without, type Shown as ShownAll } from "./selection";
import { shifted } from "./serverRows";
import { unmoved } from "./clientRows";
import { useGroupGizmo } from "./useGroupGizmo";
import { samePick } from "./picked";

/** A place whose up is this near the ground's normal, in radians, stands on the slope. */
const ON_SLOPE = 2e-4;
export type Mode = "select" | "move" | "turn" | "size" | "area" | "respawn" | "soundZone" | "namedBox" | "pivot";
/** How a drag over empty ground chooses: a rectangle, or a line drawn round the things. */
export type Marquee = "rect" | "lasso";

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
  /** The tab's list as it is kept this instant (`draft` is the picture's, a render behind after an awaited step). */
  now: () => MapDraft;
  /** Before an Undo: steps back over the tab's last save when it has no edit of its own left (useMove3D.ts `ready`).
   *  False when that was refused, which is said. */
  ready: () => Promise<boolean>;
  deselect: () => void;
  /** Selects a place where it is. */
  choose: (s: MapSel) => void;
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
  /** This map's client and `.wld` entry: what a paste from another map is checked against. */
  clientFiles?: { archiveId: number | null; entry: number | null };
  /** The tool chosen, which the page keeps (the client place's own handles follow it). */
  mode: Mode;
  setMode: (m: Mode) => void;
  /** The handles' settings (transform.ts), and the Snap switch. */
  transform: TransformSettings;
  snap: boolean;
  /** The things not drawn and the things not to be changed, by their keys (selection.ts `pickKey`); the page keeps them
   *  and gives `layers` and the client's layers without the hidden. */
  hidden: ReadonlySet<string>;
  setHidden: (keys: ReadonlySet<string>) => void;
  locked: ReadonlySet<string>;
  setLocked: (keys: ReadonlySet<string>) => void;
  /** How many of `hidden` and `locked` the tools themselves hid and locked, when a folder of the list hides or locks
   *  others (outline.ts `layersOf`): those follow their rows and are not let go by "Show all" or "Unlock all". */
  own?: { hidden: number; locked: number };
  /** The corners of the box around a client row's model, where it draws one (ClientMap `cornersOf`). */
  corners: (s: MapSel) => readonly Spot[] | null;
}

/** What was copied last, in any map's page: the rows, where their middle stood, and what each held (`keyOf`), so that a
 *  row number that names another row by the paste is not copied. */
let clip: { tableId: number; picks: Picked[]; at: Spot; keys: string[]; rows: Promise<{ body: CrossBody; left: string[] }> } | null = null;
/** The copy the studio keeps for a paste after it starts again (clipStore.ts): read once, and the last one copied
 *  since. null: none, or one that is not whole. */
let keptClip: { body: CrossBody; left: string[]; words: () => string } | null = null;
let keptAsked: Promise<void> | null = null;
/** Reads the kept copy once for all the map pages; a studio that cannot be asked (the browser preview) has none. */
const askKept = (): Promise<void> =>
  (keptAsked ??= clipApi.get().then(
    (c) => {
      const body = c && keptBody(c.rows);
      if (c && body && !keptClip) keptClip = { body, left: c.left, words: () => keptWords(c, body, Date.now()) };
    },
    () => undefined,
  ));
/** The table's revision as the editor knows it. */
const revisionOf = (tableId: number) => useApp.getState().tables[tableId]?.state.revision;

const NAMES: Record<Kind, string> = { monster_areas: "monster area", npcs: "NPC", portals: "portal", respawn_areas: "respawn area", ladders: "ladder", named_areas: "named area" };

const serverRows = (picks: readonly Picked[]): Row[] => picks.flatMap((p) => (p.half === "server" ? [{ list: p.list, row: p.row }] : []));
const clientSels = (picks: readonly Picked[]): MapSel[] => picks.flatMap((p) => (p.half === "client" ? [{ layer: p.layer, row: p.row }] : []));

export function useMapTools(a: ToolArgs) {
  const latest = useRef(a);
  latest.current = a;
  const mode = a.mode, setModeNow = a.setMode;
  // The copy kept from an earlier run can be pasted once it is read: the page is drawn again then (`canPaste`).
  const [, keptRead] = useState(0);
  useEffect(() => {
    let live = true;
    void askKept().then(() => live && keptRead((n) => n + 1));
    return () => void (live = false);
  }, []);
  const [many, setManyNow] = useState<Picked[]>([]);
  /** The things chosen together: never a locked one. */
  const setMany = (next: Picked[] | ((now: Picked[]) => Picked[])) => setManyNow((now) => without(typeof next === "function" ? next(now) : next, latest.current.locked));
  const [marquee, setMarquee] = useState<Marquee>("rect");
  // A pivot set by hand: the handles stand there and turns go round it, for one thing chosen or many.
  const [pivotSet, setPivot] = useState<Spot | null>(null);
  // What a drag of the handles of many would do, while it runs.
  const [ghost, setGhost] = useState<PlaceChange | null>(null);
  // What a new sound zone plays (names split by commas), or a new named box's name.
  const [boxText, setBoxText] = useState("");
  const boxTextNow = useRef(boxText);
  boxTextNow.current = boxText;
  const pointer = useRef<{ clientX: number; clientY: number; target: EventTarget | null } | null>(null);
  // The many chosen are rows by their number: an edit of either half not made here (an undo, the panel, the grid) can
  // give the number to another row, so they are let go. A gesture here sets `stamp` to what it leaves before it is shown.
  const revision = useApp((s) => s.tables[a.tableId]?.state.revision), ops = a.client.draft?.ops.length ?? 0;
  const stamp = useRef({ revision, ops });
  useEffect(() => {
    if (stamp.current.revision === revision && stamp.current.ops === ops) return;
    stamp.current = { revision, ops };
    setManyNow([]);
  }, [revision, ops]);

  // The things chosen: those of a gesture of many, else the one selected on either half.
  const primary = useMemo<Picked[]>(() => (a.server ? [serverPick(a.server.list, a.server.row)] : a.client.sel ? [clientPick(a.client.sel)] : []), [a.server, a.client.sel]);
  const picks = many.length > 0 ? many : primary;
  // A new reading of the rows keeps only the picks that are still there.
  const { view, layers } = a, doc = a.client.doc;
  useEffect(() => {
    setManyNow((now) => now.filter((p) => spotOf(p, layers, doc) !== null));
  }, [view, layers, doc]);

  const setMode = (m: Mode) => {
    setModeNow(m);
    latest.current.ring(m === "turn");
  };

  // ---- the screen ----
  const screenOf = () => {
    const camera = a.handle.current?.eye, canvas = a.handle.current && (pointer.current?.target as HTMLCanvasElement | null);
    if (!camera || !(canvas instanceof HTMLCanvasElement)) return null;
    const r = mainBox(canvas);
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
    const free = (p: Picked | null) => (p && !latest.current.locked.has(pickKey(p)) ? p : null);
    const hit = under(hitsOf(aimed.ray, latest.current.layers, map, aimed.pixel));
    if (hit) return free(serverPick(hit.list, hit.row));
    const shown = clientShown(), screen = screenOf();
    if (!shown || !screen) return null;
    const { from, way } = aimed.ray, ray = { from: { x: from[0], y: from[1], z: from[2] }, way: { x: way[0], y: way[1], z: way[2] } };
    // The marks under the pointer, then the models whose triangles the ray meets (nearest first), then the boxes.
    const at = { x: x.clientX, y: x.clientY }, marks = hitsAt(shown.doc, shown.layers, at, (p) => screen(p), ray, false), boxes = hitsAt(shown.doc, shown.layers, at, (p) => screen(p), ray, true).slice(marks.length);
    const meshes = map.pickModels(ray).filter((m) => shown.layers.some((y) => y.id === m.layer && y.rows.includes(m.row)));
    const [first] = [...marks, ...meshes, ...boxes].filter((h) => !latest.current.locked.has(pickKey(clientPick(h))));
    return first ? clientPick({ layer: first.layer, row: first.row }) : null;
  };

  /** These are what is chosen now, the locked left out: one is the row selected (its card and panel show it), more are
   *  the many. What was taken. */
  const taken = (found: readonly Picked[]): Picked[] => {
    const l = latest.current, free = without(found, l.locked), [one] = free;
    setManyNow(free.length > 1 ? free : []);
    if (free.length === 0) (l.server && l.show(l.server.list, null), l.client.deselect());
    if (free.length === 1 && one) {
      if (one.half === "server") (l.client.deselect(), l.show(one.list, one.row));
      else (l.server && l.show(l.server.list, null), l.client.choose({ layer: one.layer, row: one.row }));
    }
    return free;
  };

  // ---- writing ----
  const ready = () => {
    const l = latest.current;
    if (!l.view || !l.map) return false;
    if (l.typing()) return (l.refuse(), false);
    if (!l.fresh) return (l.say("The map is being read again: do it once more in a moment."), false);
    return true;
  };
  /** Whether none of `all` is locked; said when one is. */
  const unlocked = (all: readonly Picked[]) => {
    // With their other halves: a change of one half is a change of both.
    const l = latest.current, n = new Set(withOthers(all).map(pickKey).filter((k) => l.locked.has(k))).size;
    if (n) latest.current.say(`${n} of the things chosen ${n === 1 ? "is" : "are"} locked: unlock ${n === 1 ? "it" : "them"} first. Nothing changed`);
    return n === 0;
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
    let half: { from: number; ops: MapOp[] } | null = null, redo: MapOp[][] | undefined;
    const mine = next && ((d: MapDraft) => {
      const out = next(d);
      half = { from: d.ops.length, ops: out.ops.slice(d.ops.length) };
      redo = d.undone;
      stamp.current.ops = out.ops.length;
      return out;
    });
    if (mine && !(await l.client.edit(mine, `${about}: the client's half was refused, and nothing changed: `))) return false;
    const client = half as { from: number; ops: MapOp[] } | null;
    const before = seen ? seen.revision : revisionOf(l.tableId);
    const written = await writeServer(parts, before);
    if (written === false) {
      if (client?.ops.length) {
        const back = await l.client.edit((d) => withoutGesture(d, client, redo), "The client's half could not be taken back: ");
        l.say(back ? "The server's half was refused, so the client's half was taken back: nothing changed" : "The server's half was refused and the client's half stays: Undo takes it back");
      }
      return false;
    }
    if (written !== null && client?.ops.length) recorded(logOf(l.tableId), { revision: written, ...client, about }, before);
    l.announce(about);
    return true;
  };

  /** The gesture of both halves the next Undo or Redo takes whole; null when the next step is not one. */
  /** The save of the client's map Undo was last refused a step back over (`stepBoth`), by its step's number. */
  const refusedOver = useRef<number | null>(null);
  const canStep = (verb: "Undo" | "Redo") => {
    const l = latest.current;
    return nextGesture(logOf(l.tableId), verb, revisionOf(l.tableId), l.client.now());
  };
  /** The gesture whose client half the tab's last save holds while the table's next Undo would take its server half
   *  (gestureLog.ts `nextOverSave`): Undo steps back over that save first, and takes the gesture whole. */
  const overSave = (verb: "Undo" | "Redo") => {
    const l = latest.current;
    return verb === "Undo" ? nextOverSave(logOf(l.tableId), revisionOf(l.tableId), l.client.now()) : null;
  };
  /** One Undo or Redo of the last gesture's both halves; false when the next step is not one (each half steps alone). */
  const stepBoth = async (verb: "Undo" | "Redo"): Promise<boolean> => {
    const l = latest.current, log = logOf(l.tableId), saved = overSave(verb);
    if (saved) {
      // A refused step back changes nothing, the server's half included. Asked again over the same save, Undo takes
      // the server's half alone, which the first refusal said it would: a save that stays refused (another tab's
      // change stands) must not hold every older step of the table behind it.
      const over = l.client.now().past?.at(-1)?.step ?? null;
      if (!(await l.client.ready())) {
        const again = over !== null && refusedOver.current === over;
        // Taken alone once, for this change only: the next one behind the same save is asked about afresh.
        refusedOver.current = again ? null : over;
        if (again) l.say(`"${saved.about}" is taken back in the server's map only: its client half stays as it was saved`);
        else l.say(`Undo did not step back over the last save of the client's map, so "${saved.about}" was not taken back and nothing changed. Undo again takes back its server half alone: its client half then stays as it was saved`);
        return !again;
      }
      refusedOver.current = null;
    }
    const g = canStep(verb);
    if (!g) {
      // Stepped back over the save, and the change of both halves is not among its edits after all: said, and the
      // table does not step alone on the strength of a link that is gone.
      if (saved) l.say(`Undo stepped back over the last save of the client's map: its edits are in this tab again, not saved. "${saved.about}" was not found among them, so nothing more was taken back`);
      return !!saved;
    }
    let redos = 0;
    const there = (d: MapDraft) => {
      const out = verb === "Undo" ? withoutGesture(d, g) : withGesture(d, g);
      redos = out.undone?.length ?? 0;
      return out;
    };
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
      const stays = saved ? ". The save of the client's map stays stepped back over: its edits are in this tab, not saved" : "";
      l.say((back ? `${verb} of "${g.about}" was refused by the table: neither half changed` : `${verb} of "${g.about}" stepped the client's half only`) + stays);
      return true;
    }
    stepped(log, verb, g, after, redos);
    l.announce(`${verb === "Undo" ? "Undone" : "Redone"}, both halves: ${g.about}`);
    return true;
  };
  /** Whether the table's next step is a gesture's server half: one of both halves now, or one its client half's save holds. */
  const linked = (verb: "Undo" | "Redo") => canStep(verb) !== null || overSave(verb) !== null;
  /** `stepBoth`; the table's own step when the gesture could not be taken whole after all (which was said). */
  const stepWhole = (verb: "Undo" | "Redo") =>
    stepBoth(verb).then((both) => both || latest.current.run(() => (verb === "Undo" ? api.tableUndo : api.tableRedo)(latest.current.tableId)));
  useEffect(() => {
    const id = a.tableId;
    stepLinks.set(id, (verb) => (linked(verb) ? () => stepWhole(verb) : null));
    return () => void stepLinks.delete(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a.tableId]);

  /** Every pick moved by (dx, dz) whole steps: one undo step of each half. */
  const moveAll = (dx: number, dz: number, all = picks) => {
    const l = latest.current, x = Math.round(dx), z = Math.round(dz);
    if ((!x && !z) || !ready() || !unlocked(all) || !l.view || !l.map) return;
    // A ladder's object moves with its server half, by the server's step (ladders.ts); alone, said, while the two lists'
    // counts differ.
    // A portal's client box moves with its server portal the same way, by the server's step (portals.ts).
    const c = l.client, withLadders = portalHalves(ladderHalves(all, l.view, c.doc), l.view, c.doc), sels = clientSels(withLadders);
    const ladder = all.some((p) => (p.half === "server" ? p.list === "ladders" : p.layer === "objects"));
    const alone = ladder && c.doc ? laddersOutOfPair(l.view, c.doc) : null;
    const portal = all.some((p) => (p.half === "server" ? p.list === "portals" : p.layer === "portals"));
    const portalsAlone = portal && c.doc ? portalsOutOfPair(l.view, c.doc) : null;
    const rows = sels.flatMap((s) => (s.layer === "objects" ? [s.row] : []));
    const objects = !c.doc ? [] : alone ? objectsShifted(c.doc, rows, x, z, l.map) : objectsMoved(l.view, c.doc, rows, x, z, l.map);
    const boxes = portalsAlone ? [] : sels.flatMap((s) => (s.layer === "portals" ? [s.row] : []));
    const others = sels.filter((s) => s.layer !== "portals" || !boxes.includes(s.row));
    const many = others.length && c.file ? movedMany(c.file, c.read, others, { x, y: 0, z }) : null;
    const follow = boxes.length && c.file ? portalsMoved(l.view, c.file, c.read, boxes, x, z, l.map) : null;
    const next = many || follow || objects.length ? (d: MapDraft) => {
      const out = follow ? follow(many ? many(d) : d) : many ? many(d) : d;
      return joinedFrom(objects.length ? withObjects(c.read, objects)(out) : out, d.ops.length);
    } : null;
    const about = withLadders.length === 1 ? "1 thing moved" : `${withLadders.length} things moved`;
    void both(movedRows(l.view, serverRows(withLadders), x, z, l.map), next, about).then((ok) => {
      if (ok && alone) l.say(`Each ladder moved one half only: ${alone}`);
      if (ok && portalsAlone) l.say(`Each portal moved one half only: ${portalsAlone}`);
    });
  };
  /** Server ladder `row` moved by `change` (a drag, an arrow step or End on its own), with its client object, as one step
   *  of both halves. null: the server's half is written alone as before, as no object pairs with it (said when the
   *  lists' counts differ). */
  const moveLadder = (row: number, change: Change): Promise<boolean> | null => {
    const l = latest.current, c = l.client;
    if (!l.view || !c.doc || !c.doc.objects[row]) return null;
    const why = laddersOutOfPair(l.view, c.doc), op = why ? null : objectFollows(l.view, c.doc, row, change);
    if (why) l.say(`Ladder ${row} moves on the server's map only: ${why}`);
    if (!op) return null;
    if (!ready()) return Promise.resolve(false);
    return both([{ kind: "set", row: change.row, edits: change.edits }], withObjects(c.read, [op]), `Ladder ${row} moved, with its client object`);
  };
  /** Server portal `row` moved by `change` (a drag, an arrow step or End on its own), with its client box by the same
   *  step, as one step of both halves. null: the server's half is written alone, as no box pairs with it (said when the
   *  lists' counts differ). */
  const movePortal = (row: number, change: Change): Promise<boolean> | null => {
    const l = latest.current, c = l.client;
    if (!l.view || !c.doc || !c.file || !c.doc.portals[row]) return null;
    const why = portalsOutOfPair(l.view, c.doc), by = why ? null : portalStep(l.view, row, change);
    if (why) l.say(`Portal ${row} moves on the server's map only: ${why}`);
    if (!by) return null;
    if (!ready()) return Promise.resolve(false);
    return both([{ kind: "set", row: change.row, edits: change.edits }], boxShift(c.file, c.read, row, by), `Portal ${row} moved, with its client box`);
  };
  /** A single pick that moves by the tool row's own gestures (a ladder's client object, a client portal box), as many do. */
  const alonePick = movesAlone(picks);


  // ---- the handles of many, and what is done to all of them (transform.ts) ----
  const spotsOf = (all: readonly Picked[]) => all.flatMap((p) => { const s = spotOf(p, latest.current.layers, latest.current.client.doc); return s ? [s] : []; });
  /** Where the handles of what is chosen stand: the pivot set by hand, else the middle of the things. */
  const pivotOf = (all: readonly Picked[]): Spot | null => pivotSet ?? middleOf(spotsOf(all));
  /** A server row and its client half go over the ground in whole steps and turn about the vertical only: `c` as that. */
  const paired = (c: PlaceChange, spot: Spot): PlaceChange => {
    const st = serverStep(spot, c);
    // A turn about a level axis would carry it up or down round the pivot: the row and its half keep their place.
    return st.tilted ? { dx: 0, dy: 0, dz: 0, turn: 0 } : { dx: Math.round(st.dx), dy: 0, dz: Math.round(st.dz), turn: st.turn };
  };
  /** Each thing of `all` changed by its own change (`of`), with the other halves of portals, NPCs and ladders, as one undo
   *  step of each half. Server rows keep to the ground, whole steps and a turn about the vertical (an NPC's angle). A
   *  portal or a ladder is moved over the ground only (`moveAll`). Whether it was written. */
  const transformEach = async (all: readonly Picked[], of: (p: Picked, spot: Spot) => PlaceChange, about: string): Promise<boolean> => {
    const l = latest.current, c = l.client;
    if (!all.length || !ready() || !unlocked(all) || !l.view || !l.map) return false;
    const view = l.view, map = l.map, each = new Map<string, [Picked, PlaceChange]>();
    let kept = 0;
    for (const p of all) {
      const spot = spotOf(p, l.layers, c.doc), halves = c.doc ? withHalves([p], view, c.doc) : [p];
      if (!spot) continue;
      const own = of(p, spot), whole = halves.some((q) => q.half === "server") ? paired(own, spot) : own;
      if (halves.some((q) => (q.half === "server" ? q.list === "portals" || q.list === "ladders" : q.layer === "portals" || q.layer === "objects")))
        return (l.say("A portal or a ladder is among the things chosen: they move over the ground only, in whole steps, with the Move tool's middle or the arrows. Nothing changed"), false);
      if (whole !== own && (own.dy || (own.spin && !serverStep(spot, own).flat))) kept++;
      for (const q of halves) each.set(pickKey(q), [q, whole]);
    }
    const parts: RowsEdit[] = [], sels: [MapSel, PlaceChange][] = [];
    let unturned = 0;
    for (const [q, change] of each.values()) {
      if (!changes(change)) continue;
      if (q.half === "client") {
        sels.push([{ layer: q.layer, row: q.row }, change]);
        continue;
      }
      const n = q.row, r = { list: q.list, row: n }, angle = r.list === "npcs" && change.turn ? view.npcs[n]?.angle : undefined;
      const turned = typeof angle === "number" && Number.isFinite(angle) ? [{ path: ["points", 0, "angle"], text: String(Math.fround(angle + change.turn)) }] : [];
      if (change.turn && !turned.length) unturned++; // an area's sides keep along the map; a row with no angle has none to turn
      const edits = [...shifted(view, r, change.dx, change.dz, map), ...turned];
      if (edits.length) parts.push({ kind: "set", row: [r.list, r.row], edits });
    }
    const file = c.file, left = sels.filter(([s]) => unmoved(s.layer)).length;
    const made = sels.length && file ? (d: MapDraft) => joinedFrom(sels.reduce((out, [s, change]) => (unmoved(s.layer) ? out : moveInTurn(file, c.read, s, change)(out)), d), d.ops.length) : null;
    // A change too small for the file's numbers to hold writes no cell: it is no edit. A refusal is `both`'s to say.
    const writes = (run: (d: MapDraft) => MapDraft) => {
      const d = c.draft ?? NO_DRAFT;
      try {
        return run(d).ops.length > d.ops.length;
      } catch {
        return true;
      }
    };
    const next = made && writes(made) ? made : null;
    const flatOnly = `${kept} of the things chosen ${kept === 1 ? "is a row" : "are rows"} of the server's map, which stand on the ground and turn about the vertical only: ${kept === 1 ? "it was" : "they were"} not lifted or tilted`;
    if (!parts.length && !next) return (kept ? l.say(`${flatOnly}. Nothing changed`) : l.announce("Nothing to change: everything chosen is there already"), false);
    const ok = await both(parts, next, about);
    if (ok && kept) l.say(flatOnly);
    else if (ok && unturned) l.say(`${unturned} of the things chosen ${unturned === 1 ? "is a row" : "are rows"} of the server's map with no direction of ${unturned === 1 ? "its" : "their"} own (an area, a portal): carried round the pivot, not turned`);
    if (ok && left) l.say(`${left} of them keep their place in the client's file here: they were not changed`);
    return ok;
  };
  /** Everything chosen changed by the handles' `change`: carried round the pivot, or each turned where it stands. */
  const transformAll = (change: PlaceChange, about: string, all: readonly Picked[] = picks): Promise<boolean> => {
    const pivot = pivotOf(all), mode = latest.current.transform.pivot;
    if (!pivot || !changes(change)) return Promise.resolve(false);
    return transformEach(all, () => changeFor(change, pivot, mode), about);
  };
  const count = (n: number) => `${n} thing${n === 1 ? "" : "s"}`;
  /** `c` ending on the grid and the angle step, with Ctrl held or the Snap switch on. */
  const snapped = (c: PlaceChange, ctrl: boolean): PlaceChange => {
    const { snap, transform } = latest.current;
    return ctrl || snap ? { ...c, snap: true, grid: transform.grid, step: (transform.angle * Math.PI) / 180 } : c;
  };
  /** A drag's change as its end counts: the step and the angle a snap leaves. Many chosen snap the step they take, not
   *  each its own place: they keep their places to one another. */
  const ended = (change: PlaceChange): PlaceChange => {
    const end = moveBy({ position: { x: 0, y: 0, z: 0 } }, { ...change, about: undefined, turn: 0, spin: undefined }).position;
    const step = change.snap ? (change.step ?? TURN_STEP) : 0, round = (v: number) => (step ? Math.round(v / step) * step : v);
    const spin: Spin | undefined = change.spin && { axis: change.spin.axis, angle: round(change.spin.angle) };
    return { dx: end.x, dy: end.y, dz: end.z, turn: round(change.turn), spin };
  };
  // The handles of many chosen, or of one with a pivot set by hand; a client place alone has its own (useMove3D).
  const grouped = picks.length > 0 && (many.length > 1 || pivotSet !== null);
  const pivotNow = grouped ? pivotOf(picks) : null;
  const group = useGroupGizmo({
    stage: a.handle, pivot: pivotNow, tool: mode === "move" ? "move" : mode === "turn" ? "turn" : null, snapped,
    preview: (change) => setGhost(change && ended(change)), // the rings stand where the things would land
    apply: (change, copies) => {
      const done = ended(change), spin = done.spin;
      if (copies) return void (done.dy || done.turn || spin?.angle ? latest.current.say("A copy is made by a move over the ground: hold Alt on the middle, the ground's square or a level arrow") : copyAll(done.dx, done.dz));
      void transformAll(done, done.turn || spin?.angle ? `${count(picks.length)} turned` : `${count(picks.length)} moved`);
    },
  });
  /** The directions typed numbers count along: the one client place chosen's own, with Local on; else the world's. */
  const typedAxes = () => {
    const [one] = picks, place = picks.length === 1 && one ? placeNow(one) : null;
    return place ? axesOf(place, latest.current.transform.local) : WORLD;
  };
  /** Everything chosen moved by the numbers typed, along the handles' directions. */
  const moveTyped = (dx: number, dy: number, dz: number) => {
    const ax = typedAxes(), by = add(add(times(ax.x, dx), times(ax.y, dy)), times(ax.z, dz));
    if (!picks.length) return void latest.current.say("Choose something first.");
    void transformAll({ dx: by.x, dy: by.y, dz: by.z, turn: 0 }, `${count(picks.length)} moved by ${dx}, ${dy}, ${dz}`);
  };
  /** Everything chosen turned by `degrees` about one of the handles' directions: about the vertical it is the yaw
   *  (clockwise seen from above). */
  const turnTyped = (axis: AxisKey, degrees: number) => {
    const k = typedAxes()[axis], angle = (degrees * Math.PI) / 180, upright = k.x === 0 && k.z === 0 && k.y === 1;
    if (!picks.length) return void latest.current.say("Choose something first.");
    void transformAll(upright ? { dx: 0, dy: 0, dz: 0, turn: angle } : { dx: 0, dy: 0, dz: 0, turn: 0, spin: { axis: k, angle } }, `${count(picks.length)} turned by ${degrees} degrees about ${axis}`);
  };
  /** Everything chosen given the number typed for all of them (the Details panel's card of many): its own x, y or z,
   *  or, for a client place the client turns, its yaw, pitch or roll. One undo step of each half. */
  const setTyped = (field: ManyField, to: number): Promise<boolean> => {
    // Text that is no number is no value for anything: nothing is set to 0 by an emptied field.
    if (!Number.isFinite(to)) return (latest.current.say("That is not a number. Nothing changed"), Promise.resolve(false));
    // A turn is the client's places' own: a server row among them says nothing of it, so its other half keeps its turn.
    const of = field === "x" || field === "y" || field === "z" ? picks : picks.filter((p) => p.half === "client");
    return transformEach(of, (p, spot) => changeTo({ spot, place: placeNow(p), name: "", kind: "" }, field, to), `${count(of.length)}: ${field} set to ${to}`);
  };
  /** Every client place chosen put back to what the file holds for `field` (any of yaw, pitch and roll: its stored
   *  forward and up). */
  const resetTyped = (field: ManyField): Promise<boolean> => {
    const c = latest.current.client, file = c.file;
    if (!file || !rowsKept(c.draft?.ops ?? [])) return (latest.current.say("Rows were added or taken out since the file was read, so a row's saved values are not known by its number. Nothing changed"), Promise.resolve(false));
    const of = picks.filter((p) => p.half === "client");
    return transformEach(of, (p, spot) => changeBack({ spot, place: placeNow(p), name: "", kind: "" }, field, p.half === "client" ? placeOf(file, p) : null), `${count(of.length)}: the saved ${field === "x" || field === "y" || field === "z" ? field : "rotation"} put back`);
  };
  /** Everything chosen lined up along `axis`, or spread evenly along it. */
  const align = (axis: AxisKey, to: AlignTo) => {
    const spots = spotsOf(picks), by = aligned(spots, axis, to);
    if (picks.length < 2 || spots.length !== picks.length) return void latest.current.say("Choose two things or more to line up.");
    void transformEach(picks, (p) => by[picks.findIndex((q) => samePick(q, p))] ?? by[0]!, `${count(picks.length)} lined up along ${axis}`);
  };
  const distribute = (axis: AxisKey) => {
    const spots = spotsOf(picks), by = distributed(spots, axis);
    if (picks.length < 3 || spots.length !== picks.length) return void latest.current.say("Choose three things or more to spread evenly: the first and the last stay.");
    void transformEach(picks, (p) => by[picks.findIndex((q) => samePick(q, p))] ?? by[0]!, `${count(picks.length)} spread evenly along ${axis}`);
  };
  /** A client place as the tab's edits leave it; null for a server row or a row that does not move here. */
  const placeNow = (p: Picked) => (p.half === "client" && latest.current.client.doc ? placeOf(latest.current.client.doc, p) : null);
  /** Everything chosen put on the ground under it; with `slope`, a place with a facing is stood on the ground's slope too. */
  const toGround = (slope: boolean) => {
    const l = latest.current, map = l.map;
    if (!map || !picks.length) return void l.say("Choose something first.");
    if (slope && !map.field) return void l.say("The studio reads no floor of this map (a dungeon): there is no slope to stand a thing on.");
    const none = { dx: 0, dy: 0, dz: 0, turn: 0 };
    void transformEach(picks, (p, spot) => {
      const place = placeNow(p), down = place && groundChange(place, map.floor);
      if (!place) return { ...none, dy: (map.floor(spot.x, spot.z, spot.y + 1) ?? spot.y) - spot.y };
      const normal = slope && place.forward && place.up ? slopeNormal((x, z) => map.floor(x, z, spot.y + 1), spot.x, spot.z, 1) : null; // the floor it is put on, not a roof over it
      const spin = normal && ontoNormal({ forward: place.forward!, up: place.up! }, normal);
      // A place that stands on the slope already (to a hundredth of a degree) is not turned again.
      return { ...(down ?? none), ...(spin && Math.abs(spin.angle) > ON_SLOPE ? { spin } : {}) };
    }, slope ? `${count(picks.length)} stood on the ground's slope` : `${count(picks.length)} put on the ground`);
  };

  // ---- choosing by a rule, hiding and locking (selection.ts) ----
  const shownAll = (): ShownAll => ({ server: latest.current.layers, client: clientShown() });
  /** These are the things chosen: one is the row selected, more are the many. */
  const choose = (found: Picked[], words: string) => {
    const l = latest.current, free = taken(found);
    l.announce(`${count(free.length)} chosen: ${words}${free.length < found.length ? `; ${found.length - free.length} locked left out` : ""}`);
  };
  const selectByName = (text: string) => (text.trim() ? choose(byName(text, shownAll()), `models named like "${text.trim()}"`) : latest.current.say("Type a part of a model's file name first."));
  const selectKind = (key: string) => choose(byKind(key, shownAll()), "all of that kind");
  const selectRadius = (radius: number) => {
    const from = pivotOf(picks);
    if (!from) return void latest.current.say("Choose the thing to measure from first.");
    choose(withinRadius(from, radius, shownAll()), `within ${radius} steps`);
  };
  const invert = () => choose(inverted(picks, shownAll()), "all but those that were");
  const keysOf = (all: readonly Picked[]) => all.map(pickKey);
  const letGo = () => {
    const l = latest.current;
    setManyNow([]);
    if (l.server) l.show(l.server.list, null);
    l.client.deselect();
  };
  const hide = () => (picks.length ? (a.setHidden(new Set([...a.hidden, ...keysOf(picks)])), letGo(), a.announce(`${count(picks.length)} hidden`)) : a.say("Choose what to hide first."));
  const isolate = () => {
    if (!picks.length) return void a.say("Choose what to keep in view first.");
    const keep = new Set(keysOf(latest.current.client.doc && a.view ? withHalves(picks, a.view, latest.current.client.doc) : picks));
    // Every place of the client's goes, also of a kind whose marks are switched off: its models are drawn all the same.
    const l = latest.current, all: ShownAll = { server: l.layers, client: l.client.doc ? { doc: l.client.doc, layers: l.client.layers } : null };
    const rest = everything(all).map(({ pick }) => pickKey(pick)).filter((k) => !keep.has(k));
    a.setHidden(new Set([...a.hidden, ...rest]));
    a.announce(`${count(rest.length)} hidden: only what is chosen is shown`);
  };
  const showAll = () => (a.setHidden(new Set()), a.announce("Everything is shown again"));
  /** `all` with their other halves (an NPC's, a portal's, a ladder's): the two rows are one thing on the map. */
  const withOthers = (all: readonly Picked[]): Picked[] => {
    const l = latest.current, doc = l.client.doc;
    return l.view && doc ? withHalves(portalHalves(ladderHalves(all, l.view, doc), l.view, doc), l.view, doc) : [...all];
  };
  // Both halves are locked, so neither is the row selected and no move of the one carries the other.
  const lock = () => (picks.length ? (a.setLocked(new Set([...a.locked, ...keysOf(withOthers(picks))])), letGo(), a.announce(`${count(picks.length)} locked: not chosen in the picture and not changed until unlocked`)) : a.say("Choose what to lock first."));
  const unlockAll = () => (a.setLocked(new Set()), a.announce("Everything is unlocked"));
  // Rows added or taken out give the row numbers to other rows: what was hidden or locked by its number is let go.
  const rowsNow = (a.view ? [a.view.areas, a.view.npcs, a.view.portals, a.view.respawns, a.view.ladders, a.view.named].map((r) => r.length) : []).join() + "|" + a.client.layers.map((y) => y.total).join();
  const rowsWere = useRef(rowsNow);
  useEffect(() => {
    if (rowsWere.current === rowsNow) return;
    const had = rowsWere.current.length > 1 && ((a.own?.hidden ?? a.hidden.size) > 0 || (a.own?.locked ?? a.locked.size) > 0);
    rowsWere.current = rowsNow;
    if (!had) return;
    a.setHidden(new Set());
    a.setLocked(new Set());
    a.say("Rows were added or taken out, so the rows' numbers changed: everything is shown and unlocked again");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rowsNow]);

  // A locked thing is not the row selected either, however it was chosen (the picture, the list of everything placed,
  // Find): so no handle, key or typed number changes it.
  const serverKey = a.server ? `s:${a.server.list}:${a.server.row}` : null, clientKey = a.client.sel ? `c:${a.client.sel.layer}:${a.client.sel.row}` : null;
  useEffect(() => {
    const l = latest.current, server = serverKey !== null && a.locked.has(serverKey), client = clientKey !== null && a.locked.has(clientKey);
    if (!server && !client) return;
    if (server && l.server) l.show(l.server.list, null);
    if (client) l.client.deselect();
    l.say("That is locked: it is not chosen or changed until it is unlocked (Unlock all, or its folder's lock in the list)");
  }, [serverKey, clientKey, a.locked]);
  // What a folder of the list hides or locks while it is chosen is let go, as Hide and Lock let go of what they take:
  // nothing that is not seen, or not to be changed, stays under the handles.
  useEffect(() => {
    const l = latest.current, out = (k: string) => a.hidden.has(k) || a.locked.has(k);
    setManyNow((now) => (now.some((p) => out(pickKey(p))) ? now.filter((p) => !out(pickKey(p))) : now));
    if (serverKey !== null && a.hidden.has(serverKey) && l.server) l.show(l.server.list, null);
    if (clientKey !== null && a.hidden.has(clientKey)) l.client.deselect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a.hidden, a.locked]);

  // ---- copy, paste, duplicate, delete ----
  const middle = (all: readonly Picked[]) => boundsOf(all.map((p) => spotOf(p, latest.current.layers, latest.current.client.doc)));
  const copy = () => {
    const l = latest.current, at = middle(picks);
    if (!l.view || !at || picks.length === 0) return void l.say("Select something to copy first.");
    const all = l.client.doc ? withHalves(picks, l.view, l.client.doc) : picks;
    const view = l.view, doc = l.client.doc, floor = l.map?.floor ?? null;
    // Read whole now, as a stamp keeps them, for a paste on another map.
    const rows = bodyOf(l.tableId, view, doc, all, { x: at.x, y: floor?.(at.x, at.z, Infinity) ?? at.y, z: at.z }, floor);
    rows.catch(() => undefined);
    const mine = (clip = { tableId: l.tableId, picks: all, at, keys: all.map((p) => keyOf(p, view, doc)), rows });
    l.announce(`${all.length} thing${all.length === 1 ? "" : "s"} copied, with their other halves`);
    // Kept by the studio as well, for a paste after it starts again: the last copy made is the one kept.
    const from = view.number === null ? "a map" : `map ${view.number}`;
    void rows.then(async ({ body, left }) => {
      if (clip !== mine) return;
      const kept = await clipApi.set(from, body, left);
      if (clip === mine) keptClip = { body, left, words: () => keptWords(kept, body, Date.now()) };
    }).catch((e: unknown) => clip === mine && l.say(`The copy is kept until the studio closes only: ${errorMessage(e)}`));
  };
  /** The server's copies, which are chosen when more than one; null: refused (and said), nothing changed. */
  const pasteBy = async (by: By, from: { picks: Picked[] }): Promise<Picked[] | null> => {
    const l = latest.current, c = l.client;
    if (!ready() || !l.view || !l.map) return null;
    if (c.doc) {
      const why = unpaired(from.picks, l.view, c.doc);
      if (why) return (l.say(why), null);
    }
    const parts = copiedRows(l.view, serverRows(from.picks), by.x, by.z, l.map);
    if (typeof parts === "string") return (l.say(parts), null);
    const sels = clientSels(from.picks), view = l.view;
    const next = sels.length && c.file && c.doc ? copiedMany(c.file, c.read, c.doc, sels, by, l.map.floor) : null;
    // The copies are chosen once they are there: after the last rows of their lists.
    const counts = new Map<Kind, number>();
    const chosen = serverRows(from.picks).map((r) => {
      const n = (counts.get(r.list) ?? countOf(view, r.list)) + 0;
      counts.set(r.list, n + 1);
      return serverPick(r.list, n);
    });
    if (!(await both(parts, next, `${from.picks.length} thing${from.picks.length === 1 ? "" : "s"} added`))) return null;
    setMany(chosen.length > 1 ? chosen : []);
    // One copy is the selected row then, as several are the chosen ones: the next key or drag is the copy's.
    const [one] = chosen;
    if (chosen.length === 1 && one?.half === "server") l.show(one.list, one.row);
    return chosen;
  };
  /** Alt with a move drag ("duplicate and move", altCopy.ts): copies of `all`, with their other halves, by the drag's
   *  step, written as Duplicate writes them, and `all` stay where they are: one undo step of each half. The copy of the
   *  server's map is chosen. What was made; false: refused and said, or the drag ended where it began. */
  const copyAll = async (dx: number, dz: number, all: readonly Picked[] = picks): Promise<Copied> => {
    const l = latest.current;
    if ((!dx && !dz) || !l.view) return false;
    const made = await pasteBy({ x: dx, y: 0, z: dz }, { picks: l.client.doc ? withHalves(all, l.view, l.client.doc) : [...all] });
    return made ? (made.length ? "server" : "client") : false;
  };
  // A client place dragged with Alt by its own handles (useMove3D) is copied here, with its server half.
  useEffect(() => {
    const id = a.tableId;
    copyLinks.set(id, (dx, dz, all) => copyAll(dx, dz, all));
    return () => void copyLinks.delete(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a.tableId]);
  const paste = () => {
    const l = latest.current;
    if (!clip && !keptClip) return void l.say(`Nothing is copied yet: select something and press ${shown("copy")}.`);
    const ground = groundSpot();
    if (!ground) return void l.say("Point at the ground where the copy is to go, or look at it, then paste.");
    // A copy of an earlier run of the studio: pasted by its names, as one of another map is.
    if (!clip) return keptClip ? (l.announce(`Pasting ${keptClip.words()}`), pasteOther(Promise.resolve({ body: keptClip.body, left: keptClip.left }), ground)) : undefined;
    if (clip.tableId !== l.tableId) return pasteOther(clip.rows, ground);
    const { view, client } = l, kept = clip;
    if (!view || kept.picks.some((p, i) => keyOf(p, view, client.doc) !== kept.keys[i])) return void l.say("What was copied was changed, moved or taken out since: copy it again.");
    void pasteBy({ x: Math.round(ground.x - clip.at.x), y: 0, z: Math.round(ground.z - clip.at.z) }, clip);
  };
  /** Where a paste goes: the ground under the pointer, else where the camera looks. */
  const groundSpot = () => {
    const l = latest.current, p = pointer.current, aimed = p && l.aim(p), under = aimed && l.map && groundUnder(aimed, l.map);
    const camera = l.handle.current?.camera;
    if (under || !camera || !l.map) return under || null;
    camera.updateMatrixWorld();
    const o = new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld), d = camera.getWorldDirection(new THREE.Vector3());
    return groundUnder({ ray: { from: [o.x, o.y, -o.z], way: [d.x, d.y, -d.z] }, pixel: 0 }, l.map);
  };
  /** A copy of another map pasted with its middle at `ground` (crossPaste.ts). */
  const pasteOther = (rows: NonNullable<typeof clip>["rows"], ground: Spot) => {
    const l = latest.current, map = l.map;
    if (!ready() || !map) return;
    const seen: Seen = { revision: revisionOf(l.tableId) ?? -1, read: l.client.read };
    const at = { x: Math.round(ground.x), y: ground.y, z: Math.round(ground.z) };
    void pasteAcross(rows, at, seen, {
      tableId: l.tableId, archiveId: l.clientFiles?.archiveId ?? null, entry: l.clientFiles?.entry ?? null, floor: map.floor,
      now: () => ({ view: latest.current.view, doc: latest.current.client.doc, read: latest.current.client.read }),
      write: both, say: l.say, announce: l.announce, confirm: (words) => window.confirm(words),
    }).then((placed) => placed && setMany(placed.length > 1 ? placed : []));
  };
  /** A ladder's object placed from the library (`op`) with its server ladder, as one step of both halves; the client's
   *  half alone, said, when the lists are not in pairs. Whether it was placed. */
  const placeLadder = async (op: MapOp, label: string): Promise<boolean> => {
    const l = latest.current, c = l.client;
    if (!ready() || !l.view || !c.doc) return false;
    const why = ladderUnpaired(l.view, c.doc), part = ladderAdded(op);
    if (why || !part) {
      const ok = await c.edit(withOp(c.read, op), `${label} was not placed: `);
      if (ok) l.say(`${label} is placed on the client's map only: ${why ?? "its place has no numbers"}, so no server ladder was added`);
      return ok;
    }
    return both([part], withOp(c.read, op), `${label} placed, with its server ladder`);
  };
  const duplicate = () => {
    const l = latest.current, at = middle(picks);
    if (!l.view || !at) return void l.say("Select something to duplicate first.");
    const all = l.client.doc ? withHalves(picks, l.view, l.client.doc) : picks;
    void pasteBy({ x: Math.max(2, Math.ceil(at.size) + 2), y: 0, z: 0 }, { picks: all });
  };
  const remove = () => {
    const l = latest.current, c = l.client;
    if (!l.view || picks.length === 0) return void l.say("Select something to delete first.");
    if (!ready() || !unlocked(picks)) return;
    const all = c.doc ? withHalves(picks, l.view, c.doc) : picks;
    const parts = removedRows(l.view, serverRows(all));
    if (typeof parts === "string") return void l.say(parts);
    let next: ((d: MapDraft) => MapDraft) | null = null;
    try {
      // An NPC whose server row goes in this step leaves the client's list from anywhere (QUESTIONS.md 13).
      next = clientSels(all).length && c.doc ? removedMany(c.doc, c.read, clientSels(all), npcHalves(all, l.view, c.doc)) : null;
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
  const drawn = (box: { x0: number; z0: number; x1: number; z1: number }, list: Drawn) => {
    const l = latest.current;
    if (!l.view || !l.map || !ready()) return;
    if (list === "soundZones" || list === "areas") return drawnBox(box, list);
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

  /** A new sound zone or named box of the client's map over `box`, from the ground at its middle: one edit. */
  const drawnBox = (box: { x0: number; z0: number; x1: number; z1: number }, list: "soundZones" | "areas") => {
    const l = latest.current, c = l.client, text = boxTextNow.current.trim();
    if (!c.doc || !l.map) return void l.say("The client's map of this server map is not open.");
    if (!text) return void l.say(list === "areas" ? "Type the named box's name first." : "Type the sound zone's sounds first, split by commas.");
    const y = l.map.floor((box.x0 + box.x1) / 2, (box.z0 + box.z1) / 2, Infinity) ?? 0;
    const op = boxAdded(list, box, y, list === "areas" ? [text] : soundNames(text));
    if (typeof op === "string") return void l.say(op);
    void both([], withOp(c.read, op), list === "areas" ? `A new named box "${text}" added` : "A new sound zone added").then((ok) => ok && setModeNow("move"));
  };

  const g = useGestures({
    latest, mode, picks, many, alone: alonePick, setMany, pointer, screenOf, pickUnder, clientShown, moveAll, copyAll: (dx, dz) => void copyAll(dx, dz), drawn, marquee, taken,
    setPivot: (at) => (setPivot(at), setModeNow("turn"), latest.current.ring(true), latest.current.announce("The pivot is set: the handles stand there, and turns go round it")),
  });

  // ---- drawing what is chosen ----
  const shownPicks = many.length > 0 || g.by || ghost ? picks : [];
  useEffect(() => {
    const stage = a.handle.current;
    const stand = shownPicks.map((p) => spotOf(p, layers, doc)).filter((s): s is Spot => !!s);
    // While the handles of many are dragged, each is drawn where the drag would take it.
    const each = ghost && pivotNow ? changeFor(ghost, pivotNow, a.transform.pivot) : null;
    const spots = each ? stand.map((s) => moveBy({ position: s }, { ...each, snap: false }).position) : stand;
    if (!stage || (!spots.length && !g.box && !g.corners.length)) return;
    const d = drawPicks(spots, g.by ?? { x: 0, z: 0 }, g.box, g.corners);
    stage.scene.add(d.group);
    stage.draw();
    return () => (stage.scene.remove(d.group), d.dispose(), stage.draw());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a.handle, shownPicks, layers, doc, g.by, g.box, g.corners, ghost, pivotNow?.x, pivotNow?.y, pivotNow?.z, a.transform.pivot]);

  // ---- keys ----
  const onKey = (x: KeyboardEvent<HTMLDivElement>): boolean => {
    if (!(x.target instanceof HTMLCanvasElement) && x.target !== x.currentTarget) return false;
    // While a handle of many is held no key changes anything: Escape gives the drag up (useGroupGizmo's own listener).
    if (group.dragging()) return x.key === "Escape" ? false : (x.preventDefault(), true);
    const ctrl = x.ctrlKey || x.metaKey, plain = !ctrl && !x.altKey && !x.shiftKey;
    const take = (run: () => void) => (x.preventDefault(), run(), true);
    // The keys are those in force (lib/keyBindings.ts). Undo and Redo take a gesture of both halves whole; other steps go
    // to the halves' own Undo.
    const verb = matches(x, "undo") ? "Undo" : matches(x, "redo") || matches(x, "redoAlso") ? "Redo" : null;
    if (verb && linked(verb)) return take(() => void stepWhole(verb));
    for (const tool of ["select", "move", "turn", "size"] as const) if (matches(x, tool)) return take(() => setMode(tool));
    if (matches(x, "copy")) return take(copy);
    if (matches(x, "paste")) return take(paste);
    if (matches(x, "duplicate")) return take(duplicate);
    if (matches(x, "remove")) return take(remove);
    const drawing = mode === "area" || mode === "respawn" || mode === "soundZone" || mode === "namedBox" || mode === "pivot";
    if (plain && x.key === "Escape" && (many.length > 0 || drawing || pivotSet)) return take(() => (setMany([]), setPivot(null), drawing && setModeNow("move")));
    // With many chosen the ground key puts each of them on the ground under it.
    if (matches(x, "ground") && many.length > 1) return take(() => !x.repeat && toGround(false));
    if (matches(x, "look") && many.length > 1) {
      const at = middle(many);
      return take(() => at && a.handle.current?.goTo(at.x, at.y, at.z, Math.max(24, at.size)));
    }
    const step = (many.length > 1 || alonePick) && !ctrl && !x.altKey && arrowStep(x.code, x.shiftKey, a.handle.current?.camera.rotation.y ?? 0);
    if (step) return take(() => !x.repeat && moveAll(step[0], step[1]));
    return false;
  };

  /** A Ctrl+click adds the thing under the pointer to what is chosen, or takes it out; a plain click lets the many go.
   *  true: the click is taken. */
  const onClick = (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }): boolean => {
    if (g.took() || group.took()) return true;
    if (onShiftClick(x, down)) return true;
    if (!(x.ctrlKey || x.metaKey) || !still(down, x) || !(x.target instanceof HTMLCanvasElement)) {
      if (still(down, x) && many.length) setMany([]);
      return false;
    }
    const p = pickUnder(x);
    if (p) setMany((now) => toggled(now.length ? now : primary, p));
    return true;
  };
  /** A click with Shift adds the thing under the pointer to what is chosen, and never takes one out. true: taken. */
  const onShiftClick = (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }): boolean => {
    if (!x.shiftKey || x.ctrlKey || x.metaKey || !still(down, x) || !(x.target instanceof HTMLCanvasElement)) return false;
    const p = pickUnder(x);
    if (p) setMany((now) => { const from = now.length ? now : primary; return from.some((q) => samePick(q, p)) ? from : [...from, p]; });
    return true;
  };

  return {
    mode, setMode, many, picks, count: picks.length,
    onKey, onClick,
    /** A new monster or respawn area over a box on the ground, as one drawn there (the generator's camp). */
    drawn,
    /** The handles of many first, then the tool row's own gestures. */
    onPointerDownCapture: (x: PointerEvent<HTMLDivElement>) => void (group.onPointerDownCapture(x) || g.onPointerDownCapture(x)),
    /** Whether a press there is a handle's of what is chosen (gestures.ts `handleAt`): with Alt it is not the camera's. */
    holds: (x: Parameters<typeof g.holds>[0]) => group.holds(x) || g.holds(x),
    /** After each picture: the handles of many keep their size on the screen. */
    follow: group.follow,
    /** The handles of many, or of a pivot set by hand, are shown: a client place chosen has none of its own then. */
    grouped,
    /** The line being drawn round things, on the screen. */
    lasso: g.lasso,
    marquee, setMarquee,
    /** The pivot set by hand; `setPivot(null)` lets it go. */
    pivot: pivotSet, setPivot,
    transformAll, align, distribute, toGround, moveTyped, turnTyped, setTyped, resetTyped,
    /** Whether a handle of many chosen is held: no key changes anything then. */
    dragging: group.dragging,
    /** How many things are hidden and locked. */
    hiddenCount: a.own?.hidden ?? a.hidden.size, lockedCount: a.own?.locked ?? a.locked.size,
    selectByName, selectKind, selectRadius, invert, hide, isolate, showAll, lock, unlockAll,
    /** The kinds that can be chosen whole (selection.ts `kindsOf`). */
    shownAll,
    onMove: (x: PointerEvent<HTMLDivElement>) => void (pointer.current = { clientX: x.clientX, clientY: x.clientY, target: x.target }),
    /** The box being drawn on the screen, relative to the page. */
    rect: g.rect as Rect | null,
    copy, paste, duplicate, remove, selectLike, addPoint, removePoint, placeLadder, moveLadder, movePortal,
    /** A new sound zone's sounds (split by commas) or a new named box's name, typed before it is drawn. */
    boxText, setBoxText,
    /** One Undo or Redo of a gesture of both halves; false when the next step is not one. */
    step: stepBoth, canRedo: () => canStep("Redo") !== null,
    /** The selected NPC's way, for its points. */
    points: npc !== null ? (a.view?.npcs[npc]?.path.length ?? 0) : 0,
    canPaste: () => clip !== null || keptClip !== null,
    clear: () => setMany([]),
    /** These are what is chosen now, the locked left out: one is the row selected, more are the many (the list of
     *  everything placed chooses so). */
    take: taken,
    /** Chooses these things, as a gesture of many does (a stamp's copy). */
    choose: setMany,
    /** Whether a gesture may write now, said when not; and the write of both halves as one step each (stamps). */
    ready,
    write: both,
  };
}
