// Select, move and turn places in an old client's map in 3D. A click picks the nearest
// marker; the selected row of a moved list gets handles in the scene: its place moves it on the ground, the grip at the
// top of the vertical line sets its height, the ring around it turns it (only where the client reads a facing). Nothing is written before the mouse is let go, Escape ends a drag, and the arrows step it the way the
// camera looks. Ctrl snaps to whole steps and 15 degrees; End puts the place on the ground. Each finished move or turn is one edit in the tab's own edit list, the Edit view's (Undo drops the
// last, Save stays in the Edit view). Rules and maths: move3d.ts.
// With `boxes` (the .wld page's own 2D and 3D views): portals, sound and music zones and named boxes move too, by the
// middle of their floor, and the gold dots at a box's corners and the ring of an ambient sound size them (tools/clientRows.ts
// `sizeOf`, as the Size tool), and objects move and turn; in a server map tab's Client map view a ladder's object moves
// with its server ladder (ladderPair.ts). Without a stage (the 2D view) the keys still step the selected place, `move`
// takes a drag's step and `size` a drag of a box's corner or a sound's ring.

import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type RefObject } from "react";
import * as THREE from "three";
import { mainBox } from "../servermap/splitViews.ts";
import { errorMessage } from "../../lib/api";
import { NO_DRAFT, backInTurn, canStepBack, editInTurn, mapEditApi, markOf, redoStep, undoStep, type MapDraft, type MapOp } from "../../lib/legacy/mapEditApi";
import { keepChanges } from "../../lib/legacy/editApi";
import { logOf, steppedBackOver } from "../servermap/tools/gestureLog";
import { useApp } from "../../stores/app";
import { moveWithLadder, pairTableOf, redoBoth, redoesBoth, undoBoth, useRevision, type Halves } from "./ladderPair";
import { moveWithPortal } from "./portalPair";
import { still } from "../gameview/gameView";
import { matches, shown } from "../../lib/keyBindings";
import { modalOpen } from "../workspace/commands";
import type { GameStage } from "../gameview/useGameView";
import { AREA_LAYERS, objectBox, type LayerDef, type MapSel, type V3, type WorldDoc } from "../world/mapModel";
import { HEARD_TIMES } from "../servermap/atmosphere/atmosphere";
import { cornerTo, radiusSet, resizedBox, sizeOf, type By } from "../servermap/tools/clientRows";
import { copyLinks, copyRow, copyStep, copyWhy, pairs, placeCopied } from "../servermap/tools/altCopy";
import { BOX_LISTS, boxPlace, groundChange, hitsAt, movedList, moveInTurn, NO_FACING, NO_GROUND, nextHit, nudgeOf, onLevel, PICK, placeOf, sizeBase, sizedInTurn, TURN_STEP, whyNot, withBoxes, type Change, type Floor, type Place, type Ray, type Screen } from "./move3d";
import { dragOf, gripAt, onSurface, RING_AT, type Grip, type Shown } from "./gizmo3d";
import { drawHandles, GOLD } from "./gizmoDraw";
import { axesOf, type Axes } from "./turn3d";
import { handleSize, viewFrom } from "./viewFrom";

/** The handles shown with no tool chosen (the .wld page's own views): all of them. */
const ALL_HANDLES = "all";

export interface Move3DProps {
  archiveId: number;
  entry: number;
  tabKey?: string;
  editable: boolean;
  /** The SHA-256 of the file the page read (`legacy_map_open`). */
  read: string;
  /** The file as read, and as the page shows it (the tab's moves drawn over it). */
  file: WorldDoc;
  doc: WorldDoc;
  layers: LayerDef[];
  visible: Record<string, boolean>;
  selection: MapSel | null;
  onSelect: (s: MapSel | null) => void;
  stage: RefObject<GameStage | null>;
  /** The ground or floor under a place, for End; without it End does nothing. */
  floor?: Floor;
  /** Boxes move and are sized too, and sounds sized: the .wld page's own views, not a server map's (its portals go in pairs). */
  boxes?: boolean;
  /** The Snap switch: every move and turn ends on whole steps, as with Ctrl held. */
  snap?: boolean;
  /** Which handles the place has: the arrows, squares and middle (`move`), the rings (`turn`), or all. */
  tool?: "move" | "turn" | "all";
  /** The handles lie along the place's own directions (turn3d `axesOf`), not the world's. */
  local?: boolean;
  /** What a snapped move ends on (whole steps unless given), and a snapped turn (radians; 15 degrees unless given). */
  grid?: number;
  step?: number;
  /** Surface moving: where the pointer's ray meets the ground. With it, a drag of the middle or of the ground's square
   *  follows the ground under the pointer, the place keeping its height over the floor. */
  surface?: ((ray: Ray) => V3 | null) | null;
  /** false: the place has no handles of its own here (the handles of many, or of a pivot set by hand, move it). */
  handles?: boolean;
  /** The places whose model's triangles the ray meets, nearest first (ClientMap `pickModels`): a click on a model
   *  picks its place, after the marks under the pointer and before the boxes. */
  models?: ((ray: Ray) => readonly MapSel[]) | null;
  /** false for a place a click does not pick (a locked one). */
  pickable?: ((s: MapSel) => boolean) | null;
}

/** What the Size dots and ring of the selected row are (clientRows.ts `sizeOf`). */
type Sized = NonNullable<ReturnType<typeof sizeOf>>;
type SizeGrip = { corner: [0 | 1, 0 | 1] } | { ring: { center: V3; radius: number } };

/** The Size handle under the pointer at `at`: a box's corner dot, or a point of a sound's ring. */
function sizeAt(at: { x: number; y: number }, sized: Sized, screen: Screen): SizeGrip | null {
  const near = (p: V3) => {
    const s = screen(p);
    return !!s && Math.hypot(s.x - at.x, s.y - at.y) <= PICK;
  };
  const corner = sized.corners.find((c) => near(c.spot));
  if (corner) return { corner: corner.at };
  const ring = sized.ring, r = ring && ring.radius * HEARD_TIMES;
  return ring && r && Array.from({ length: 64 }, (_, k) => (k / 64) * 2 * Math.PI).some((t) => near({ x: ring.center.x + Math.sin(t) * r, y: ring.center.y, z: ring.center.z + Math.cos(t) * r })) ? { ring } : null;
}

/** The camera's screen and the pointer's ray in client space (the scene's client group is scaled 1, 1, -1). */
export function viewOf(stage: RefObject<GameStage | null>, el: Element) {
  const cam = stage.current?.eye ?? stage.current?.camera;
  if (!cam) return null;
  return viewFrom(cam, mainBox(el)); // the edited view, where the canvas shows more than one
}

/** What the keys in force (lib/keyBindings.ts) do to the selected place, for the view's name. */
const keysWords = (floor: boolean) =>
  `${shown("stepForward")}, ${shown("stepBack")}, ${shown("stepLeft")} and ${shown("stepRight")} move it, ${shown("up")} and ${shown("down")} set its height, ${shown("turnLeft")} and ${shown("turnRight")} turn it${floor ? `, ${shown("ground")} puts it on the ground` : ""}; with Ctrl the steps are whole and the turns 15 degrees. ${shown("undo")} takes the last edit back`;

/** The handles of a place (gizmoDraw.ts), with the line of its facing where it turns, and the corners of a box and
 *  the ring of a sound, where they are sized, at their own size. */
function handlesOf(p: Place, axes: Axes, shown: Shown, sized: Sized | null) {
  const h = drawHandles(p.position, axes, shown), extra: (THREE.Line | THREE.Points)[] = [];
  const gold = () => new THREE.LineBasicMaterial({ color: GOLD, depthTest: false, transparent: true });
  const points = (pts: number[]) => new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3));
  const f = p.forward, flat = f && Math.hypot(f.x, f.y, f.z);
  if (shown.turn && f && flat) extra.push(h.at.add(new THREE.LineSegments(points([0, 0, 0, (f.x / flat) * RING_AT, (f.y / flat) * RING_AT, (f.z / flat) * RING_AT]), gold())).children.at(-1) as THREE.Line);
  if (sized?.corners.length) extra.push(new THREE.Points(points(sized.corners.flatMap((c) => [c.spot.x, c.spot.y, c.spot.z])), new THREE.PointsMaterial({ color: GOLD, size: 11, sizeAttenuation: false, depthTest: false, transparent: true })));
  const ring = sized?.ring;
  if (ring) {
    const r = ring.radius * HEARD_TIMES;
    extra.push(new THREE.LineLoop(points(Array.from({ length: 64 }, (_, k) => [ring.center.x + Math.sin((k / 64) * 2 * Math.PI) * r, ring.center.y, ring.center.z + Math.cos((k / 64) * 2 * Math.PI) * r]).flat()), gold()));
  }
  for (const o of extra) {
    o.renderOrder = 13;
    if (!o.parent) h.root.add(o);
  }
  return { root: h.root, at: h.at, dispose: () => (h.dispose(), extra.forEach((o) => (o.geometry.dispose(), (o.material as THREE.Material).dispose()))) };
}

export function useMove3D({ archiveId, entry, tabKey, editable, read, file, doc, layers, visible, selection, onSelect, stage, floor, boxes = false, snap = false, tool = ALL_HANDLES, local = false, grid, step, surface = null, handles: own = true, models = null, pickable = null }: Move3DProps) {
  // The switches as they are when a drag or a key is worked out.
  const snapNow = useRef({ snap, grid, step, surface });
  snapNow.current = { snap, grid, step, surface };
  /** `c` ending on the grid and the angle step, with Ctrl held or the Snap switch on. */
  const snapped = (c: Change, ctrl: boolean): Change => (ctrl || snapNow.current.snap ? { ...c, snap: true, grid: snapNow.current.grid, step: snapNow.current.step } : c);
  const toast = useApp((s) => s.toast);
  const draft = useApp((s) => (tabKey ? (s.drafts[tabKey] as MapDraft | undefined) : undefined)) ?? NO_DRAFT;
  // The tab's edit list, the one the Edit view keeps (LegacyMapEdit).
  const store = useMemo(
    () => ({
      get: () => (tabKey ? (useApp.getState().drafts[tabKey] as MapDraft | undefined) : undefined) ?? NO_DRAFT,
      set: (d: MapDraft) => tabKey && useApp.getState().setDraft(tabKey, d, markOf(d)),
    }),
    [tabKey],
  );
  const call = useCallback((d: MapDraft) => mapEditApi.edit(archiveId, entry, d.name ?? null, d.base ?? read, d.ops, null), [archiveId, entry, read]);

  // Whether the backend edits this file at all: its words when it does not (undefined: not known yet).
  const [refused, setRefused] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    if (!editable || !tabKey) return;
    let live = true;
    setRefused(undefined);
    mapEditApi.edit(archiveId, entry, store.get().name ?? null, read, [], null).then(
      () => live && setRefused(null),
      (e: unknown) => live && setRefused(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, entry, read, editable, tabKey, store]);

  // A drag's row as it would be: drawn at once, and until the edit it makes is kept.
  const [ghost, setGhost] = useState<MapOp | null>(null);
  // The ghost of a drag begun with Alt is the copy's: the row stays, and its handles with it.
  const [copied, setCopied] = useState<MapOp | null>(null), stays = ghost !== null && ghost === copied;
  const shown = useMemo(() => (ghost ? withBoxes(doc, [ghost]) : doc), [doc, ghost]);
  const [busy, setBusy] = useState(0);
  const why = selection && whyNot(selection.layer, { editable: editable && !!tabKey, refused: refused ?? null, base: draft.base, read, ops: draft.ops, boxes });
  // The selected row's place, with handles once the backend is known to edit the file.
  const layer = selection?.layer ?? null, row = selection?.row ?? null;
  const boxList = boxes && layer !== null ? BOX_LISTS[layer] : undefined;
  const moved = layer !== null && why === null && refused !== undefined ? (movedList(layer) ?? (boxList ? { list: boxList, turns: false } : null)) : null;
  const turns = moved?.turns ?? false, movable = moved !== null;
  const place = useMemo(() => (movable && layer !== null && row !== null ? (boxList ? boxPlace : placeOf)(stays ? doc : shown, { layer, row }) : null), [movable, boxList, layer, row, shown, stays, doc]);
  const sized = useMemo(() => (boxes && movable && layer !== null && row !== null ? sizeOf(shown, { layer, row }) : null), [boxes, movable, layer, row, shown]);
  const size = useRef(0);
  const handles = useRef<ReturnType<typeof handlesOf> | null>(null);
  // The handles shown: a place the client reads no facing of has no rings. Its own directions are those of its facing.
  const showMove = own && tool !== "turn", showTurn = own && tool !== "move" && turns;
  const shownGrips = useMemo<Shown>(() => ({ move: showMove, turn: showTurn }), [showMove, showTurn]);
  const axes = useMemo(() => (place ? axesOf(place, local) : null), [place, local]);

  useEffect(() => {
    const s = stage.current;
    if (!s || !place || !axes) return;
    const h = handlesOf(place, axes, shownGrips, sized);
    h.at.scale.setScalar(size.current || 1);
    s.scene.add(h.root);
    handles.current = h;
    s.draw();
    return () => {
      s.scene.remove(h.root);
      h.dispose();
      if (handles.current === h) handles.current = null;
      s.draw();
    };
  }, [stage, place, axes, shownGrips, sized]);

  /** After each picture: the handles keep their size on the screen. `far`: the distance to count them at instead of the
   *  camera's own, for an orthographic picture, where things are as large at every distance. */
  const follow = useCallback(
    (camera: V3, far?: number | null) => {
      const h = handles.current;
      if (!h) return;
      const next = handleSize(camera, h.at.position, far);
      if (Math.abs(next - size.current) <= 0.005 * next) return;
      size.current = next;
      h.at.scale.setScalar(next);
      stage.current?.draw();
    },
    [stage],
  );

  /** Whether `job` was done; a refusal is said with `about` before it. */
  const run = (job: Promise<unknown>, about: string): Promise<boolean> => {
    setBusy((n) => n + 1);
    return job.then(
      () => true,
      (e: unknown) => (toast("error", `${about}${errorMessage(e)}`, "message"), false),
    ).finally(() => setBusy((n) => n - 1));
  };
  // Why the tab takes no edit now, in words; null: edits are taken. A tool that draws a plan on the map's ground before
  // it is kept (the generator) holds the tab so: every other edit would be measured from ground that is not the map's.
  // An edit marked `own` is that tool's, and is taken.
  const heldWhy = useRef<string | null>(null);
  const hold = (why: string | null) => void (heldWhy.current = why);
  const heldNow = (own: boolean) => !own && heldWhy.current !== null && (toast("warn", heldWhy.current, "message"), true);
  const edit = (next: (d: MapDraft) => MapDraft, about: string, own = false) => (tabKey && !heldNow(own) ? run(editInTurn(tabKey, store, next, call), about) : Promise.resolve(false));
  // The server map whose client half this tab is: a ladder's object moves with its server ladder, one Undo takes both.
  const mapTable = pairTableOf(tabKey ?? null), pairTable = boxes ? mapTable : null;
  useRevision(pairTable);
  const halves = (): Halves | null => (pairTable !== null ? { tableId: pairTable, file, draft: store.get, edit, say: (w) => toast("warn", w, "message") } : null);
  /** One edit of the selected row: `change` made to its place as the tab's edits leave it, in turn after the others. */
  const send = (sel: MapSel, change: Change | ((was: Place) => Change | null)) => {
    const next = moveInTurn(file, read, sel, change), h = sel.layer === "objects" || sel.layer === "portals" ? halves() : null;
    if (h && sel.layer === "portals") return moveWithPortal(h, sel.row, next); // with its server portal (portalPair.ts)
    return h ? moveWithLadder(h, sel.row, next) : edit(next, "The move was not kept: ");
  };
  /** With no edit of the tab's own left and a save of its edits kept (`past`), Undo first steps back over that save:
   *  the change list holds the map as it was before it, and the save's edits are the tab's again, not saved. True
   *  when the tab's edits are ready to be stepped (nothing was to be done, too); false when the step back was refused,
   *  which is said. */
  const ready = async (): Promise<boolean> => {
    if (!tabKey || !canStepBack(store.get())) return true;
    if (heldNow(false)) return false;
    let back = false, over = -1;
    const done = await run(
      backInTurn(tabKey, store, (s, d) => ((over = s.step), mapEditApi.stepBack(archiveId, entry, d.name ?? null, s.step))).then((b) => {
        if (!b) return;
        back = true;
        // On a server map's tab that save's gestures of both halves are in the log again (gestureLog.ts): the tab's
        // table, whether or not this view pairs ladders (`pairTable` is null on the map page, which pairs them itself).
        if (mapTable !== null) steppedBackOver(logOf(mapTable), over);
        keepChanges({ ...b.changes, replaced: [] });
        toast("info", b.message, "message");
      }),
      "",
    );
    return done && (back || !canStepBack(store.get()));
  };
  /** Answered once the step is done or refused: the History panel's walk waits for it. */
  const undo = (): Promise<boolean> => {
    if (!tabKey || (draft.ops.length === 0 && !draft.past?.length)) return Promise.resolve(false);
    const h = halves();
    return (async () => (await ready()) && ((!!h && (await undoBoth(h))) || (await edit(undoStep, "The last edit was not taken back: "))))();
  };
  /** The gesture the last Undo took back, made again: one of both halves first (it was taken back last), both as one.
   *  Answered, as Undo is, once the step is done or refused: a walk that took its answer for the step's end before
   *  the step was shown stopped with "Redo changed nothing". */
  const redo = (): Promise<boolean> => {
    if (!tabKey) return Promise.resolve(false);
    const h = halves();
    return (async () => (!!h && (await redoBoth(h))) || (!!store.get().undone?.length && (await edit(redoStep, "The edit was not made again: "))))();
  };
  const pair = halves();

  /** On a server map's tab (its 3D page, its Client map view) these rows are one thing with a row of the server's map. */
  const halved = (layer: string) => mapTable !== null && pairs(layer);
  /** Why a drag begun with Alt makes no copy of `sel` here; null when it makes one. */
  const noCopy = (sel: MapSel) => copyWhy(doc, read, sel, halved(sel.layer) && !copyLinks.has(mapTable!));
  /** A drag of the place begun with Alt ("duplicate and move", altCopy.ts): `sel` stays, and a copy of it goes by `by`
   *  and is selected. One edit of the tab's list, so one Undo; a thing that is one with a server row is copied with it by
   *  that map's tool row, as one step of both halves. Refused in words, and nothing changes, when no copy can be made. */
  const copy = async (sel: MapSel, by: By): Promise<boolean> => {
    const why = noCopy(sel), link = halved(sel.layer) ? copyLinks.get(mapTable!) : undefined;
    if (why) return (toast("warn", `No copy was made: ${why}`, "message"), false);
    const made = link ? await link(by.x, by.z, [{ half: "client", ...sel }]) : (await edit(placeCopied(file, read, sel, by), "No copy was made: ")) && "client";
    if (made === "client") onSelect({ layer: sel.layer, row: copyRow(withBoxes(file, store.get().ops), sel.layer) });
    return made !== false;
  };

  // The press on a handle, which OrbitControls must not see; a click after it is not a pick. `dragging`: until it ends.
  const grabbed = useRef(false), dragging = useRef(false);
  const [over, setOver] = useState(false);
  const gripUnder = (x: { clientX: number; clientY: number }, el: Element) => {
    const v = place && viewOf(stage, el);
    if (!v || !place || !axes) return null;
    const at = { x: x.clientX, y: x.clientY }, grip = gripAt(at, place.position, size.current || 1, axes, shownGrips, v.screen);
    return { v, grip: grip ?? (sized && sizeAt(at, sized, v.screen)) };
  };
  /** The edit a drag of a box's corner or a sound's ring to `ray` makes; null where the ray says nothing or nothing changes. */
  const sizedOp = (sel: MapSel, grip: SizeGrip, ray: Ray): MapOp | null => {
    const b = "ring" in grip ? null : objectBox(doc, sel), to = onLevel(ray, "ring" in grip ? grip.ring.center.y : (b?.minimum.y ?? 0));
    return to && sizedTo(sel, grip, to);
  };
  /** The edit a box's corner or a sound's ring dragged to (x, z) on its level makes; null when nothing changes. */
  const sizedTo = (sel: MapSel, grip: SizeGrip, to: { x: number; z: number }): MapOp | null => {
    if ("ring" in grip) return radiusSet(sel.row, grip.ring.radius, Math.hypot(to.x - grip.ring.center.x, to.z - grip.ring.center.z) / HEARD_TIMES);
    const b = objectBox(doc, sel);
    if (!b) return null;
    const { min, max } = cornerTo(b, grip.corner, to);
    return resizedBox(sel.layer, sel.row, b, min, max);
  };
  // The file and its reading as they are when a size is kept, not as the press saw them.
  const now = useRef({ file, read });
  now.current = { file, read };
  /** A size worked out on the row as `was` (move3d `sizeBase`), kept in turn: refused when an edit before it changed the row. */
  const sizeKept = (sel: MapSel, was: string | null, op: MapOp) =>
    tabKey && !heldNow(false) ? run(editInTurn(tabKey, store, sizedInTurn(now.current.file, () => now.current.read, sel, was, op), call), "The size was not kept: ") : Promise.resolve(false);
  const onPointerDownCapture = (x: PointerEvent<HTMLDivElement>) => {
    grabbed.current = false;
    const box = x.currentTarget, under = x.button === 0 && x.target instanceof HTMLCanvasElement ? gripUnder(x, x.target) : null;
    if (!under?.grip || !place || !selection || !axes) return;
    const { v, grip } = under, sel = selection, was = place, held = axes, sizedFrom = sizeBase(doc, sel), from = v.ray(x.clientX, x.clientY), down = { x: x.clientX, y: x.clientY };
    // Alt on a handle that moves the place: the row stays and a copy of it goes where the drag ends (`copy`).
    const copies = x.altKey && typeof grip === "string" && !grip.startsWith("r");
    // Surface moving: the middle and the ground's square follow the ground under the pointer.
    const ground = snapNow.current.surface, onGround = typeof grip === "string" && (grip === "free" || grip === "xz") ? ground : null;
    const heldAt = onGround?.(from) ?? was.position, floorAt = (px: number, pz: number) => floor?.(px, pz, was.position.y + 1) ?? null;
    const dragTo = (g: Grip, e: globalThis.PointerEvent, ray: Ray): Change | null =>
      onGround ? onSurface(was.position, heldAt, onGround(ray), floorAt) : dragOf(g, { from, to: ray, down, now: { x: e.clientX, y: e.clientY } }, was.position, held, v.view, v.screen, size.current || 1);
    x.stopPropagation();
    x.preventDefault();
    box.focus({ preventScroll: true });
    box.setPointerCapture(x.pointerId);
    grabbed.current = dragging.current = true;
    let change: Change | null = null, shownOp: MapOp | null = null;
    const ab = new AbortController(), on = { signal: ab.signal };
    const end = (keep: boolean) => {
      ab.abort();
      dragging.current = false;
      if (box.hasPointerCapture(x.pointerId)) box.releasePointerCapture(x.pointerId);
      // A size is the cells the drag shows; a move is worked out again on the row when its turn comes.
      const kept = shownOp, job = !keep || !kept ? null : typeof grip !== "string" ? sizeKept(sel, sizedFrom, kept) : !change ? null : copies ? copy(sel, copyStep(was, change)) : send(sel, change);
      if (!job) return setGhost(null);
      void job.finally(() => setGhost((g) => (g === kept ? null : g)));
    };
    box.addEventListener(
      "pointermove",
      (e: globalThis.PointerEvent) => {
        if (!shownOp && still(down, e)) return;
        // A copy that cannot be made is refused as the drag begins: nothing is drawn moving.
        const why = copies && !shownOp ? noCopy(sel) : null;
        if (why) return (toast("warn", `No copy was made: ${why}`, "message"), end(false));
        const ray = v.ray(e.clientX, e.clientY);
        if (typeof grip !== "string") shownOp = sizedOp(sel, grip, ray) ?? shownOp;
        else {
          const d = dragTo(grip, e, ray);
          change = d ? snapped(d, e.ctrlKey) : change;
          shownOp = change && (moveInTurn(doc, read, sel, change)(NO_DRAFT).ops[0] ?? null);
        }
        setGhost(shownOp);
        if (copies) setCopied(shownOp);
      },
      on,
    );
    box.addEventListener("pointerup", () => end(true), on);
    box.addEventListener("lostpointercapture", () => end(false), on);
    window.addEventListener("keydown", (e) => e.key === "Escape" && (e.preventDefault(), end(false)), on);
    window.addEventListener("blur", () => end(false), on);
  };

  /** A drag on the 2D map of a size handle (`grips`: a corner's index, or the ring) to (x, z): drawn while it goes, kept
   *  once let go, dropped with `to` null. The handles are the row's as the file and the tab's edits have it. */
  const size2d = (grip: number | "ring", to: { x: number; z: number } | null, done: boolean) => {
    const sel = selection, base = sel && movable && boxes ? sizeOf(doc, sel) : null;
    const at = grip === "ring" ? base?.ring && { ring: base.ring } : base?.corners[grip] && { corner: base.corners[grip]!.at };
    const op = sel && at && to ? sizedTo(sel, at, to) : null;
    if (!done || !op || !sel) return setGhost(done ? null : op);
    setGhost(op);
    void sizeKept(sel, sizeBase(doc, sel), op).finally(() => setGhost((g) => (g === op ? null : g)));
  };

  /** The pointer over a handle shows the move cursor. */
  const hover = (x: PointerEvent<HTMLDivElement>) => setOver(!x.buttons && x.target instanceof HTMLCanvasElement && !!gripUnder(x, x.target)?.grip);

  /** Whether a place shown is under the pointer (a mark, or a portal's box): the game's picture then names nothing. */
  const under = (x: { clientX: number; clientY: number; target: EventTarget | null }): boolean => {
    if (!(x.target instanceof HTMLCanvasElement)) return false;
    const v = viewOf(stage, x.target);
    if (!v) return false;
    // The large boxes (zones, named boxes) cover the ground: under them the game's picture still names its placements.
    const shownLayers = layers.filter((l) => visible[l.id] && (!AREA_LAYERS.has(l.id) || l.id === "portals"));
    return hitsAt(shown, shownLayers, { x: x.clientX, y: x.clientY }, v.screen, v.ray(x.clientX, x.clientY), true).length > 0;
  };

  // The last click's spot: a click there again takes the next place under it.
  const lastClick = useRef<{ x: number; y: number } | null>(null);
  /** A click that did not turn the camera picks the nearest marker shown, or none; on the spot of the last click, the
   *  next one under it. `boxes`: the boxes shown (portals, zones, named boxes) are picked too, after the marks. Whether it
   *  was such a click and found none, so that what the game's picture shows there may be selected. */
  const pick = (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }, boxes = false, byModel = true): boolean => {
    if (grabbed.current || x.detail > 1 || !(x.target instanceof HTMLCanvasElement) || !still(down, x)) return false;
    const v = viewOf(stage, x.target);
    if (!v) return false;
    const shownLayers = layers.filter((l) => visible[l.id] && (boxes || !AREA_LAYERS.has(l.id)));
    const ray = v.ray(x.clientX, x.clientY), at = { x: x.clientX, y: x.clientY }, same = (a: MapSel, b: MapSel) => a.layer === b.layer && a.row === b.row;
    // The marks under the pointer, then the models whose triangles the ray meets (nearest first), then the boxes.
    const marks = hitsAt(shown, shownLayers, at, v.screen, ray, false), inBoxes = boxes ? hitsAt(shown, shownLayers, at, v.screen, ray, true).slice(marks.length) : [];
    // A model is drawn whether or not its list's marks are switched on, so it is picked either way; a row out of its
    // layer (hidden on the page) is not.
    const meshes = (byModel ? (models?.(ray) ?? []) : []).filter((m) => layers.some((l) => l.id === m.layer && l.rows.includes(m.row)) && !marks.some((h) => same(h, m)));
    const hits = [...marks, ...meshes, ...inBoxes.filter((b) => !meshes.some((m) => same(m, b)))].filter((h) => pickable?.(h) ?? true);
    const again = lastClick.current !== null && still(lastClick.current, x);
    lastClick.current = { x: x.clientX, y: x.clientY };
    const sel = nextHit(hits, selection, again);
    onSelect(sel);
    return sel === null;
  };

  const camRight = () => {
    const c = stage.current?.camera;
    const r = c ? new THREE.Vector3().setFromMatrixColumn(c.matrixWorld, 0) : new THREE.Vector3(1, 0, 0);
    return { x: r.x, z: -r.z };
  };
  /** A key of the view, by the keys in force (lib/keyBindings.ts): Undo, Redo, to the ground, and the steps of the
   *  selected place. Whether it took the key. */
  const key = (x: KeyboardEvent<Element>): boolean => {
    // The key stops here: the table editor that shows this page listens on the window and would step its table too.
    if (matches(x, "undo")) return (x.preventDefault(), x.stopPropagation(), undo(), true);
    if (matches(x, "redo") || matches(x, "redoAlso")) return (x.preventDefault(), x.stopPropagation(), void redo(), true);
    if (matches(x, "ground") && floor && selection) return (toGround(x, selection, floor), true);
    const { snap: on, grid: unit = 1, step: angle = TURN_STEP } = snapNow.current;
    const raw = selection && !x.metaKey && !x.altKey ? nudgeOf(on ? { code: x.code, key: x.key, shiftKey: x.shiftKey, ctrlKey: true } : x, camRight()) : null;
    // A snapped step is one of the grid (ten with Shift), and a snapped turn one angle step: each ends on the grid.
    const n = raw?.snap ? snapped({ ...raw, dx: raw.dx * unit, dy: raw.dy * unit, dz: raw.dz * unit, turn: Math.sign(raw.turn) * angle }, true) : raw;
    if (!n || !selection) return false;
    x.preventDefault();
    if (dragging.current) return true;
    if (why) return (toast("info", why), true);
    if (!moved) return true;
    if (n.turn && !moved.turns) return (toast("info", NO_FACING), true);
    // A held key waits for the edit before it.
    if (!(x.repeat && busy)) void send(selection, n);
    return true;
  };
  const onKeyDown = (x: KeyboardEvent<HTMLDivElement>) => {
    if (modalOpen()) return; // a dialog over the page has the keys: nothing behind it is stepped or undone
    if (x.target !== x.currentTarget && !(x.target instanceof HTMLCanvasElement)) return; // the canvas has the focus while a button is down
    key(x);
  };

  /** End: the selected place on the ground or floor under it, as one edit. */
  const toGround = (x: KeyboardEvent<Element>, sel: MapSel, under: Floor) => {
    x.preventDefault();
    if (dragging.current || (x.repeat && busy)) return;
    if (why) return void toast("info", why);
    if (!moved || !place) return;
    if (!groundChange(place, under)) return void toast("info", NO_GROUND);
    void send(sel, (was) => groundChange(was, under));
  };

  return {
    doc: shown,
    /** A drag is showing a place where it would go: `doc` is not the tab's edits alone, and changes at every move. */
    ghosted: ghost !== null,
    follow,
    pick,
    hover,
    under,
    /** Whether a handle of the selected place is under the pointer: a press there is the handle's, with Alt too (on the
     *  place itself a copy's drag then). */
    holds: (x: { clientX: number; clientY: number; target: EventTarget | null }) => x.target instanceof HTMLCanvasElement && !!gripUnder(x, x.target)?.grip,
    undo,
    redo,
    /** How many gestures Undo took back that Redo can make again. */
    redos: (draft.undone?.length ?? 0) + (pair && redoesBoth(pair) ? 1 : 0),
    /** Any edit of the tab's list, in turn after the others (the other half of a pair, halves.ts). */
    edit,
    /** The tab's list as it is kept this instant: after an awaited step the picture's own (`draft`) may be a render behind. */
    now: () => store.get(),
    hold,
    edits: draft.ops.length,
    /** How many saves of the tab's edits Undo can step back over, once no edit of its own is left. */
    back: draft.past?.length ?? 0,
    /** Before an Undo: steps back over the last save when the tab has no edit of its own left (see `ready`). */
    ready,
    busy: busy > 0,
    why,
    /** Whether the selected place moves here now (its handles are shown). */
    movable,
    /** A key of a view without a stage (the 2D view): whether it was taken. */
    key,
    /** The selected box's corners and whether a sound's ring sizes it, for the 2D view, and a drag of one (`size2d`). */
    grips: sized ? { corners: sized.corners.map((c): [number, number] => [c.spot.x, c.spot.z]), ring: !!sized.ring } : null,
    size: size2d,
    /** The selected place moved by `change` (a drag on the 2D view, a number typed in its card), as one edit. A function
     *  is worked out on the row as the edits before it leave it. */
    move: (change: Change | ((was: Place) => Change | null)) => (selection && movable ? send(selection, change) : Promise.resolve(false)),
    pointer: {
      onPointerDownCapture,
      onKeyDown,
      tabIndex: 0,
      // A focus stop that takes keys: its name says them.
      role: "application", "aria-label": `3D view of the map. With a place selected: ${keysWords(!!floor)}`,
      moving: over || ghost !== null,
    },
  };
}
