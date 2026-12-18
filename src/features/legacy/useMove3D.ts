// Select, move and turn places in an old client's map in 3D. A click picks the nearest
// marker; the selected row of a moved list gets handles in the scene: its place moves it on the ground, the grip at the
// top of the vertical line sets its height, the ring around it turns it (only where the client reads a facing). Nothing is written before the mouse is let go, Escape ends a drag, and the arrows step it the way the
// camera looks. Ctrl snaps to whole steps and 15 degrees; End puts the place on the ground. Each finished move or turn is one edit in the tab's own edit list, the Edit view's (Undo drops the
// last, Save stays in the Edit view). Rules and maths: move3d.ts.

import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type RefObject } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { NO_DRAFT, editInTurn, mapEditApi, markOf, undoStep, type MapDraft, type MapOp } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";
import { still } from "../gameview/gameView";
import type { GameStage } from "../gameview/useGameView";
import { AREA_LAYERS, type LayerDef, type MapSel, type V3, type WorldDoc } from "../world/mapModel";
import { angleOn, gripAt, groundChange, heightOn, hitsAt, moveBy, movedList, moveInTurn, NO_FACING, NO_GROUND, nextHit, nudgeOf, onLevel, placeOf, placeOp, RING, whyNot, withMoves, type Change, type Floor, type Place, type Ray, type Screen } from "./move3d";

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
}

/** The camera's screen and the pointer's ray in client space (the scene's client group is scaled 1, 1, -1). */
function viewOf(stage: RefObject<GameStage | null>, el: Element) {
  const cam = stage.current?.camera;
  if (!cam) return null;
  const r = el.getBoundingClientRect();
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

/** The handles of a place: unit sized, at the place, in client space; the ring and the facing line where it turns. */
function handlesOf(p: Place, turns: boolean) {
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
  return { root, at };
}

export function useMove3D({ archiveId, entry, tabKey, editable, read, file, doc, layers, visible, selection, onSelect, stage, floor }: Move3DProps) {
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
  const shown = useMemo(() => (ghost ? withMoves(doc, [ghost]) : doc), [doc, ghost]);
  const [busy, setBusy] = useState(0);
  const why = selection && whyNot(selection.layer, { editable: editable && !!tabKey, refused: refused ?? null, base: draft.base, read, ops: draft.ops });
  // The selected row's place, with handles once the backend is known to edit the file.
  const layer = selection?.layer ?? null, row = selection?.row ?? null;
  const moved = layer !== null && why === null && refused !== undefined ? movedList(layer) : null;
  const turns = moved?.turns ?? false, movable = moved !== null;
  const place = useMemo(() => (movable && layer !== null && row !== null ? placeOf(shown, { layer, row }) : null), [movable, layer, row, shown]);
  const size = useRef(0);
  const handles = useRef<ReturnType<typeof handlesOf> | null>(null);

  useEffect(() => {
    const s = stage.current;
    if (!s || !place) return;
    const h = handlesOf(place, turns);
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
  }, [stage, place, turns]);

  /** After each picture: the handles keep their size on the screen. */
  const follow = useCallback(
    (camera: V3) => {
      const h = handles.current;
      if (!h) return;
      const p = h.at.position, next = SIZE * Math.hypot(camera.x - p.x, camera.y - p.y, camera.z + p.z);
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
  /** One edit of the selected row: `change` made to its place as the tab's edits leave it, in turn after the others. */
  const send = (sel: MapSel, change: Change | ((was: Place) => Change | null)) =>
    tabKey ? run(editInTurn(tabKey, store, moveInTurn(file, read, sel, change), call), "The move was not kept: ") : Promise.resolve(false);
  const undo = () => tabKey && draft.ops.length > 0 && void run(editInTurn(tabKey, store, undoStep, call), "The last edit was not taken back: ");

  // The press on a handle, which OrbitControls must not see; a click after it is not a pick. `dragging`: until it ends.
  const grabbed = useRef(false), dragging = useRef(false);
  const [over, setOver] = useState(false);
  const gripUnder = (x: { clientX: number; clientY: number }, el: Element) => {
    const v = place && viewOf(stage, el);
    return v && place ? { v, grip: gripAt({ x: x.clientX, y: x.clientY }, place.position, size.current || 1, turns, v.screen) } : null;
  };
  const onPointerDownCapture = (x: PointerEvent<HTMLDivElement>) => {
    grabbed.current = false;
    const box = x.currentTarget, under = x.button === 0 && x.target instanceof HTMLCanvasElement ? gripUnder(x, x.target) : null;
    if (!under?.grip || !place || !selection) return;
    const { v, grip } = under, sel = selection, was = place, from = v.ray(x.clientX, x.clientY), down = { x: x.clientX, y: x.clientY };
    x.stopPropagation();
    x.preventDefault();
    box.focus({ preventScroll: true });
    box.setPointerCapture(x.pointerId);
    grabbed.current = dragging.current = true;
    const m = movedList(sel.layer)!;
    let change: Change | null = null, shownOp: MapOp | null = null;
    const ab = new AbortController(), on = { signal: ab.signal };
    const end = (keep: boolean) => {
      ab.abort();
      dragging.current = false;
      if (box.hasPointerCapture(x.pointerId)) box.releasePointerCapture(x.pointerId);
      if (!keep || !change || !shownOp) return setGhost(null);
      const kept = shownOp;
      void send(sel, change).finally(() => setGhost((g) => (g === kept ? null : g)));
    };
    box.addEventListener(
      "pointermove",
      (e: globalThis.PointerEvent) => {
        if (!change && still(down, e)) return;
        const d = dragged(grip, from, v.ray(e.clientX, e.clientY), was.position);
        change = d ? { ...d, ...(e.ctrlKey && { snap: true }) } : change;
        shownOp = change && placeOp(m.list, sel.row, was, moveBy(was, change));
        setGhost(shownOp);
      },
      on,
    );
    box.addEventListener("pointerup", () => end(true), on);
    box.addEventListener("lostpointercapture", () => end(false), on);
    window.addEventListener("keydown", (e) => e.key === "Escape" && (e.preventDefault(), end(false)), on);
    window.addEventListener("blur", () => end(false), on);
  };

  /** The pointer over a handle shows the move cursor. */
  const hover = (x: PointerEvent<HTMLDivElement>) => setOver(!x.buttons && x.target instanceof HTMLCanvasElement && !!gripUnder(x, x.target)?.grip);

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
  const onKeyDown = (x: KeyboardEvent<HTMLDivElement>) => {
    if (x.target !== x.currentTarget && !(x.target instanceof HTMLCanvasElement)) return; // the canvas has the focus while a button is down
    if ((x.ctrlKey || x.metaKey) && !x.shiftKey && !x.altKey && x.code === "KeyZ") return (x.preventDefault(), void undo());
    if (x.key === "End" && floor && selection && !x.ctrlKey && !x.metaKey && !x.altKey) return void toGround(x, selection, floor);
    const n = selection && !x.metaKey && !x.altKey ? nudgeOf(x, camRight()) : null;
    if (!n || !selection) return;
    x.preventDefault();
    if (dragging.current) return;
    if (why) return void toast("info", why);
    if (!moved) return;
    if (n.turn && !moved.turns) return void toast("info", NO_FACING);
    // A held key waits for the edit before it.
    if (x.repeat && busy) return;
    void send(selection, n);
  };

  /** End: the selected place on the ground or floor under it, as one edit. */
  const toGround = (x: KeyboardEvent<HTMLDivElement>, sel: MapSel, under: Floor) => {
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
    undo,
    /** Any edit of the tab's list, in turn after the others (the other half of a pair, halves.ts). */
    edit: (next: (d: MapDraft) => MapDraft, about: string) => (tabKey ? run(editInTurn(tabKey, store, next, call), about) : Promise.resolve(false)),
    edits: draft.ops.length,
    busy: busy > 0,
    why,
    pointer: {
      onPointerDownCapture,
      onKeyDown,
      tabIndex: 0,
      // A focus stop that takes keys: its name says them.
      role: "application", "aria-label": `3D view of the map. With a place selected: the arrows move it, Page Up and Page Down set its height, [ and ] turn it${floor ? ", End puts it on the ground" : ""}; with Ctrl the steps are whole and the turns 15 degrees. Ctrl+Z takes the last edit back`,
      moving: over || ghost !== null,
    },
  };
}
