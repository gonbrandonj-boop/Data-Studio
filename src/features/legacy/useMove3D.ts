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
import { NO_DRAFT, editInTurn, mapEditApi, markOf, redoStep, undoStep, type MapDraft, type MapOp } from "../../lib/legacy/mapEditApi";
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
import { angleOn, BOX_LISTS, boxPlace, gripAt, groundChange, heightOn, hitsAt, movedList, moveInTurn, NO_FACING, NO_GROUND, nextHit, nudgeOf, onLevel, PICK, placeOf, RING, sizeBase, sizedInTurn, whyNot, withBoxes, type Change, type Floor, type Place, type Ray, type Screen } from "./move3d";

/** The handles' size, as a part of their distance from the camera. */
const SIZE = 0.12;
const GOLD = 0xd8b45a;

interface Move3DProps {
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
function viewOf(stage: RefObject<GameStage | null>, el: Element) {
  const cam = stage.current?.eye ?? stage.current?.camera;
  if (!cam) return null;
  const r = mainBox(el); // the edited view, where the canvas shows more than one
  cam.updateMatrixWorld();
  const screen: Screen = (p) => {
    const v = new THREE.Vector3(p.x, p.y, -p.z).applyMatrix4(cam.matrixWorldInverse);
    if (v.z >= 0) return null;
    v.applyMatrix4(cam.projectionMatrix);
    return { x: r.left + ((v.x + 1) / 2) * r.width, y: r.top + ((1 - v.y) / 2) * r.height };
  };
  const ray = (x: number, y: number): Ray => {
    const c = new THREE.Raycaster();
    c.setFromCamera(new THREE.Vector2(((x - r.left) / r.width) * 2 - 1, -((y - r.top) / r.height) * 2 + 1), cam);
    const { origin: o, direction: d } = c.ray;
    return { from: { x: o.x, y: o.y, z: -o.z }, way: { x: d.x, y: d.y, z: -d.z } };
  };
  return { screen, ray };
}

/** The change a drag of `grip` from `a` to `b` makes to a place at `at`; null where the pointer's ray says nothing. */
function dragged(grip: "height" | "ground" | "turn", a: Ray, b: Ray, at: V3): Change | null {
  const none = { dx: 0, dy: 0, dz: 0, turn: 0 };
  if (grip === "ground") {
    const p = onLevel(a, at.y), q = onLevel(b, at.y);
    return p && q ? { ...none, dx: q.x - p.x, dz: q.z - p.z } : null;
  }
  if (grip === "height") {
    const p = heightOn(a, at), q = heightOn(b, at);
    return p !== null && q !== null ? { ...none, dy: q - p } : null;
  }
  const p = angleOn(a, at), q = angleOn(b, at);
  return p !== null && q !== null ? { ...none, turn: q - p } : null;
}

/** What the keys in force (lib/keyBindings.ts) do to the selected place, for the view's name. */
const keysWords = (floor: boolean) =>
  `${shown("stepForward")}, ${shown("stepBack")}, ${shown("stepLeft")} and ${shown("stepRight")} move it, ${shown("up")} and ${shown("down")} set its height, ${shown("turnLeft")} and ${shown("turnRight")} turn it${floor ? `, ${shown("ground")} puts it on the ground` : ""}; with Ctrl the steps are whole and the turns 15 degrees. ${shown("undo")} takes the last edit back`;

/** The handles of a place: unit sized, at the place, in client space; the ring and the facing line where it turns; the
 *  corners of a box and the ring of a sound, where they are sized, at their own size. */
function handlesOf(p: Place, turns: boolean, sized: Sized | null) {
  const root = new THREE.Group(), at = new THREE.Group();
  root.scale.set(1, 1, -1);
  at.position.set(p.position.x, p.position.y, p.position.z);
  root.add(at);
  const line = (pts: number[], loop = false) => {
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3));
    const m = new THREE.LineBasicMaterial({ color: GOLD, depthTest: false, transparent: true });
    const o = loop ? new THREE.LineLoop(g, m) : new THREE.LineSegments(g, m);
    o.renderOrder = 12;
    at.add(o);
  };
  const dots = (pts: number[], size: number) => {
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3));
    const o = new THREE.Points(g, new THREE.PointsMaterial({ color: GOLD, size, sizeAttenuation: false, depthTest: false, transparent: true }));
    o.renderOrder = 13;
    at.add(o);
  };
  line([0, 0, 0, 0, 1, 0]);
  dots([0, 1, 0], 12);
  dots([0, 0, 0], 16);
  const f = p.forward, flat = f && Math.hypot(f.x, f.z);
  if (turns && f && flat) {
    line(Array.from({ length: 64 }, (_, k) => [Math.sin((k / 64) * 2 * Math.PI) * RING, 0, Math.cos((k / 64) * 2 * Math.PI) * RING]).flat(), true);
    line([0, 0, 0, (f.x / flat) * RING, 0, (f.z / flat) * RING]);
  }
  if (sized?.corners.length) {
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(sized.corners.flatMap((c) => [c.spot.x, c.spot.y, c.spot.z]), 3));
    const o = new THREE.Points(g, new THREE.PointsMaterial({ color: GOLD, size: 11, sizeAttenuation: false, depthTest: false, transparent: true }));
    o.renderOrder = 13;
    root.add(o);
  }
  const ring = sized?.ring;
  if (ring) {
    const r = ring.radius * HEARD_TIMES, pts = Array.from({ length: 64 }, (_, k) => [ring.center.x + Math.sin((k / 64) * 2 * Math.PI) * r, ring.center.y, ring.center.z + Math.cos((k / 64) * 2 * Math.PI) * r]).flat();
    const o = new THREE.LineLoop(new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3)), new THREE.LineBasicMaterial({ color: GOLD, depthTest: false, transparent: true }));
    o.renderOrder = 12;
    root.add(o);
  }
  return { root, at };
}

export function useMove3D({ archiveId, entry, tabKey, editable, read, file, doc, layers, visible, selection, onSelect, stage, floor, boxes = false, snap = false }: Move3DProps) {
  const snapNow = useRef(snap);
  snapNow.current = snap;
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

  useEffect(() => {
    const s = stage.current;
    if (!s || !place) return;
    const h = handlesOf(place, turns, sized);
    h.at.scale.setScalar(size.current || 1);
    s.scene.add(h.root);
    handles.current = h;
    s.draw();
    return () => {
      s.scene.remove(h.root);
      h.root.traverse((o) => {
        if (o instanceof THREE.Line || o instanceof THREE.Points) (o.geometry.dispose(), (o.material as THREE.Material).dispose());
      });
      if (handles.current === h) handles.current = null;
      s.draw();
    };
  }, [stage, place, turns, sized]);

  /** After each picture: the handles keep their size on the screen. `far`: the distance to count them at instead of the
   *  camera's own, for an orthographic picture, where things are as large at every distance. */
  const follow = useCallback(
    (camera: V3, far?: number | null) => {
      const h = handles.current;
      if (!h) return;
      const p = h.at.position, next = SIZE * (far ?? Math.hypot(camera.x - p.x, camera.y - p.y, camera.z + p.z));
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
  const edit = (next: (d: MapDraft) => MapDraft, about: string) => (tabKey ? run(editInTurn(tabKey, store, next, call), about) : Promise.resolve(false));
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
  const undo = () => {
    if (!tabKey || draft.ops.length === 0) return;
    const h = halves();
    void (async () => (h && (await undoBoth(h))) || (await edit(undoStep, "The last edit was not taken back: ")))();
  };
  /** The gesture the last Undo took back, made again: one of both halves first (it was taken back last), both as one. */
  const redo = () => {
    if (!tabKey) return;
    const h = halves();
    void (async () => (h && (await redoBoth(h))) || (!!store.get().undone?.length && (await edit(redoStep, "The edit was not made again: "))))();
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
    if (!v || !place) return null;
    const at = { x: x.clientX, y: x.clientY }, grip = gripAt(at, place.position, size.current || 1, turns, v.screen);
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
    tabKey ? run(editInTurn(tabKey, store, sizedInTurn(now.current.file, () => now.current.read, sel, was, op), call), "The size was not kept: ") : Promise.resolve(false);
  const onPointerDownCapture = (x: PointerEvent<HTMLDivElement>) => {
    grabbed.current = false;
    const box = x.currentTarget, under = x.button === 0 && x.target instanceof HTMLCanvasElement ? gripUnder(x, x.target) : null;
    if (!under?.grip || !place || !selection) return;
    const { v, grip } = under, sel = selection, was = place, sizedFrom = sizeBase(doc, sel), from = v.ray(x.clientX, x.clientY), down = { x: x.clientX, y: x.clientY };
    // Alt on the place itself: the row stays and a copy of it goes where the drag ends (`copy`).
    const copies = x.altKey && grip === "ground";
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
          const d = dragged(grip, from, ray, was.position);
          change = d ? { ...d, ...((e.ctrlKey || snapNow.current) && { snap: true }) } : change;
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
  const pick = (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }, boxes = false): boolean => {
    if (grabbed.current || x.detail > 1 || !(x.target instanceof HTMLCanvasElement) || !still(down, x)) return false;
    const v = viewOf(stage, x.target);
    if (!v) return false;
    const shownLayers = layers.filter((l) => visible[l.id] && (boxes || !AREA_LAYERS.has(l.id)));
    const hits = hitsAt(shown, shownLayers, { x: x.clientX, y: x.clientY }, v.screen, v.ray(x.clientX, x.clientY), boxes);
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
    if (matches(x, "redo") || matches(x, "redoAlso")) return (x.preventDefault(), x.stopPropagation(), redo(), true);
    if (matches(x, "ground") && floor && selection) return (toGround(x, selection, floor), true);
    const n = selection && !x.metaKey && !x.altKey ? nudgeOf(snapNow.current ? { code: x.code, key: x.key, shiftKey: x.shiftKey, ctrlKey: true } : x, camRight()) : null;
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
    edits: draft.ops.length,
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
