// The editing view: the document's mesh in a three.js scene (scene.ts), and what the pointer does in it. A click
// selects what is under it, a drag on nothing selects what lies in the box or in the outline drawn, a drag on a handle
// moves, turns or scales what is selected: shown at once, a step of the document when the button is let go, nothing
// when Escape is pressed first. The view is turned with the middle button or Alt and the left one, moved with the
// right one; Alt and a click that turns nothing selects the loop of the edge under it, with Ctrl too its ring. With
// the brush taken up, the left button paints on the mesh's picture instead, where the pointer meets the mesh.

import { useEffect, useImperativeHandle, useMemo, useRef, useState, type RefObject } from "react";
import { dragged, hitHandle, isIdentity, movingOf, snappedMove, type Drag, type M34, type MoveSnap, type SnapTo, type Steps, type Tool } from "./gizmo.ts";
import { knifePlace, pathPlaces } from "./knife.ts";
import type { KnifeAt } from "./ops.ts";
import { pixelOf, type Stroke } from "./paint.ts";
import { inBox, inLasso, pickEdge, pickFace, pickPoint, uvAt, type View } from "./pick.ts";
import { EditScene, type Look, type Picture, type ViewName } from "./scene.ts";
import { bounds, middle, pick, pickedOf, pointsOf, snappedPlace, walked, type How, type Mode, type Selection } from "./select.ts";
import type { Painter } from "./usePaint.ts";
import type { Drawn, SourceMesh } from "./wire.ts";

/** A stroke's way over the view is walked in steps of this many pixels. */
const BRUSH_WALK = 3;
/** The brush goes on in one line to a place this near in the picture, in its pixels, whatever its size. */
const BRUSH_JOIN = 24;
/** How near, in pixels, the pointer is to what it picks. */
const REACH = 9;
/** How far, in pixels, the pointer moves before a press is a drag. */
const DRAG_FROM = 4;
/** How far, in pixels, the pointer moves before a drawn outline gets another point. */
const OUTLINE_STEP = 2;

export interface ViewportHandle {
  /** Looks at what is selected, or at the whole mesh. */
  frame: () => void;
  lookFrom: (side: ViewName) => void;
}

interface Props {
  mesh: SourceMesh;
  drawn: Drawn;
  mode: Mode;
  tool: Tool;
  selection: Selection;
  look: Look;
  steps: Steps;
  /** What a dragged move is brought to, and the grid's size (null: none is typed). */
  snapTo: SnapTo;
  grid: number | null;
  /** A drag on nothing draws an outline round what to select, and not a box. */
  lasso: boolean;
  /** A box takes only what faces the eye, a drawn outline and a click only what no face hides. */
  seenOnly: boolean;
  picture: Picture | null;
  /** One more whenever the picture's pixels changed in place. */
  pictureAt?: number;
  /** Each point's weight to one bone, drawn as a colour; null: the mesh as it is. */
  heat?: Float32Array | null;
  /** A step is being made: nothing is picked or dragged meanwhile. */
  busy: boolean;
  onSelect: (next: Selection) => void;
  /** A handle was let go: the step to make. False (refused): the mesh is drawn as the document has it again. */
  onTransform: (m: M34, how: "move" | "turn" | "scale", points: number[]) => Promise<boolean>;
  /** What a drag is doing, in words, while it goes on. */
  onDragging: (words: string | null) => void;
  /** The brush is taken up: the left button paints on the mesh's picture, where the pointer meets the mesh. */
  paint?: Painter | null;
  /** Lines over the mesh for what an edit that is only looked at would add or move (seen.ts `newEdges`). */
  would?: Float32Array | null;
  /** The knife is taken up, and these are the places of the cut drawn so far: a click adds the place under it and
   *  selects nothing. Null: the knife is put down. */
  knife?: readonly KnifeAt[] | null;
  /** A click of the knife: the place under it, or null where nothing of the mesh is. */
  onKnife?: (place: KnifeAt | null) => void;
  /** While a handle is dragged: what the drag would do so far; null once it is let go or dropped. */
  onDragStep?: (step: { m: M34; how: "move" | "turn" | "scale"; points: number[] } | null) => void;
  handle: RefObject<ViewportHandle | null>;
  label: string;
}

export function EditViewport(p: Props) {
  const host = useRef<HTMLDivElement>(null);
  const scene = useRef<EditScene | null>(null);
  const [made, setMade] = useState(0); // one more whenever the scene is made anew (the graphics card gave the drawing back)
  const [box, setBox] = useState<{ left: number; top: number; width: number; height: number } | null>(null);
  /** The outline being drawn, as an SVG shape's points. */
  const [outline, setOutline] = useState<string | null>(null);
  const now = useRef(p);
  now.current = p;

  const chosenPoints = useMemo(() => pointsOf(p.selection, p.mode, p.mesh), [p.selection, p.mode, p.mesh]);
  const pivot = useMemo(() => middle(p.mesh, chosenPoints), [p.mesh, chosenPoints]);
  const live = useRef({ chosenPoints, pivot });
  live.current = { chosenPoints, pivot };

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const s = new EditScene(el, () => setMade((n) => n + 1));
    scene.current = s;
    const sized = new ResizeObserver(() => s.resize());
    sized.observe(el);
    return () => {
      sized.disconnect();
      s.dispose();
      scene.current = null;
    };
  }, [made]);

  useEffect(() => scene.current?.setMesh(p.mesh, p.drawn), [p.mesh, p.drawn, made]);
  useEffect(() => scene.current?.setPicture(p.picture), [p.picture, made]);
  useEffect(() => scene.current?.pictureChanged(), [p.pictureAt]);
  useEffect(() => scene.current?.setLook(p.look), [p.look, made]);
  useEffect(() => scene.current?.setHeat(p.heat ?? null), [p.heat, p.mesh, p.drawn, made]);
  useEffect(() => scene.current?.setDots(p.mode === "point"), [p.mode, made]);
  useEffect(() => scene.current?.setHandles(p.tool, pivot), [p.tool, pivot, made]);
  useEffect(() => scene.current?.setWould(p.would ?? null), [p.would, made]);
  // The cut being drawn, through its places in the mesh as it is now.
  useEffect(() => scene.current?.setPath(p.knife?.length ? pathPlaces(p.mesh, p.knife) : null), [p.knife, p.mesh, made]);
  useEffect(() => {
    const [m, d, s] = [p.mesh, p.drawn, p.selection];
    const index = (id: number) => m.pointIndex.get(id);
    const points = p.mode === "point" ? s.points.flatMap((id) => index(id) ?? []) : [];
    const edges = p.mode === "edge" ? s.edges.flatMap(([a, b]) => (index(a) !== undefined && index(b) !== undefined ? [index(a)!, index(b)!] : [])) : [];
    const faces = new Set(p.mode === "face" ? s.faces.flatMap((id) => m.faceIndex.get(id) ?? []) : []);
    const triangles: number[] = [];
    if (faces.size) for (let t = 0; t < d.triangleFace.length; t++) if (faces.has(d.triangleFace[t]!)) triangles.push(d.triangles[t * 3]!, d.triangles[t * 3 + 1]!, d.triangles[t * 3 + 2]!);
    scene.current?.setChosen(Uint32Array.from(points), Uint32Array.from(edges), Uint32Array.from(triangles));
  }, [p.mesh, p.drawn, p.selection, p.mode, made]);

  // The box is around what a move would take, or around the whole mesh with nothing selected.
  useEffect(() => scene.current?.setBounds(bounds(p.mesh, pointsOf(p.selection, p.mode, p.mesh))), [p.mesh, p.selection, p.mode, made]);

  useImperativeHandle(p.handle, () => ({
    frame: () => {
      const [m, ids] = [now.current.mesh, live.current.chosenPoints];
      scene.current?.frame(ids.length ? Uint32Array.from(ids.flatMap((id) => m.pointIndex.get(id) ?? [])) : null);
    },
    lookFrom: (side) => scene.current?.lookFrom(side),
  }));

  // The pointer. One press is one of three things: a handle dragged, a box or an outline dragged, or a click.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    // `away`: the pointer has gone far enough from where it was pressed for the press to be a drag.
    let press: { x: number; y: number; id: number; how: How; drag: Drag | null; snap: Omit<MoveSnap, "to" | "grid"> | null; moved: Uint32Array; ids: number[]; away: boolean; outline: [number, number][] | null; m: M34 | null; stroke: Stroke | null; painter: Painter | null; last: [number, number] | null; knife?: boolean; middle?: boolean } | null = null;
    /** A press with Alt, which the view's own controls have: a click for as long as it turns nothing. */
    let turning: { x: number; y: number; id: number; view: View; ring: boolean; how: How } | null = null;
    /** The brush goes on from where it was to the pixel (`x`, `y`) of the view: the way is walked a few pixels at a
     *  time, so that it is painted where it crosses the mesh and not where it does not. */
    const brushTo = (s: EditScene, x: number, y: number) => {
      if (!press?.stroke || !press.painter) return;
      const { mesh, drawn } = now.current;
      const [painter, stroke, view] = [press.painter, press.stroke, s.view()];
      const n = Math.max(1, Math.ceil(Math.hypot(x - press.x, y - press.y) / BRUSH_WALK));
      for (let k = 1; k <= n; k++) {
        const hit = uvAt(view, mesh, drawn, press.x + ((x - press.x) * k) / n, press.y + ((y - press.y) * k) / n);
        if (!hit) {
          press.last = null;
          continue;
        }
        const to = pixelOf(painter.canvas, hit.uv[0], hit.uv[1]);
        // Near where the brush was in the picture: the way between is painted. Far: another part of the picture
        // lies under the next place on the mesh, and the brush lands there.
        const joined = !!press.last && Math.hypot(to[0] - press.last[0], to[1] - press.last[1]) <= Math.max(painter.brush.size * 2, BRUSH_JOIN);
        stroke.to(to[0], to[1], joined);
        press.last = to;
      }
      [press.x, press.y] = [x, y];
      painter.touched();
    };
    const dropStroke = () => {
      if (!press?.stroke) return;
      press.stroke.takeBack();
      press.painter?.touched();
    };
    const at = (e: PointerEvent): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    /** The cut being drawn, with the place the pointer is over as its next one. */
    const showKnife = (s: EditScene, next: KnifeAt | null) => {
      const { knife, mesh } = now.current;
      if (!knife) return;
      const path = next ? [...knife, next] : knife;
      s.setPath(path.length ? pathPlaces(mesh, path) : null);
    };
    const end = () => {
      if (press?.drag) now.current.onDragStep?.(null);
      press = null;
      delete el.dataset.pressed;
      scene.current?.setHot(null);
      setBox(null);
      setOutline(null);
      now.current.onDragging(null);
    };
    const cancel = () => {
      turning = null;
      if (!press) return;
      dropStroke();
      scene.current?.preview(null, null);
      try {
        el.releasePointerCapture(press.id);
      } catch {
        // The capture is already gone with the pointer.
      }
      end();
    };
    const down = (e: PointerEvent) => {
      const s = scene.current;
      // Alt and the left button turn the view: the scene's own controls take the press.
      s?.turnsWithLeft(e.button === 0 && e.altKey);
      turning = null;
      if (!s || e.button !== 0 || now.current.busy || press) return;
      const [x, y] = at(e);
      if (e.altKey) {
        if (!now.current.paint) turning = { x, y, id: e.pointerId, view: s.view(), ring: e.ctrlKey || e.metaKey, how: e.shiftKey ? "add" : "replace" };
        return;
      }
      const { tool, mesh, drawn, mode, selection, lasso } = now.current;
      const { pivot: about, chosenPoints: ids } = live.current;
      const painter = now.current.paint ?? null;
      if (painter) {
        const stroke = painter.begin();
        if (!stroke) return;
        press = { x, y, id: e.pointerId, how: "replace", drag: null, snap: null, moved: new Uint32Array(0), ids: [], away: false, outline: null, m: null, stroke, painter, last: null };
        el.dataset.pressed = "";
        el.setPointerCapture(e.pointerId);
        e.preventDefault();
        return brushTo(s, x, y);
      }
      if (now.current.knife) {
        // The knife: a click is a place of the cut, and a drag is nothing.
        press = { x, y, id: e.pointerId, how: "replace", drag: null, snap: null, moved: new Uint32Array(0), ids: [], away: false, outline: null, m: null, stroke: null, painter: null, last: null, knife: true, middle: e.ctrlKey || e.metaKey };
        el.dataset.pressed = "";
        el.setPointerCapture(e.pointerId);
        e.preventDefault();
        return;
      }
      let drag: Drag | null = null;
      if (about && tool !== "select") {
        const size = s.handleSize(about);
        const handle = hitHandle(s.view(), tool, about, size, x, y, REACH);
        if (handle !== null) drag = { tool, handle, pivot: about, size, x, y };
      }
      const moved = Uint32Array.from(ids.flatMap((id) => mesh.pointIndex.get(id) ?? []));
      const ref = drag?.tool === "move" ? snappedPlace(selection, mode, mesh) : null;
      press = { x, y, id: e.pointerId, how: e.shiftKey ? "add" : e.ctrlKey || e.metaKey ? "toggle" : "replace", drag, snap: ref && { ref, moving: movingOf(mesh, drawn, moved) }, moved, ids, away: false, outline: lasso ? [[x, y]] : null, m: null, stroke: null, painter: null, last: null };
      // Escape is this press's while it is held, and not the editing view's (MeshEditor reads the mark).
      el.dataset.pressed = "";
      el.setPointerCapture(e.pointerId);
      e.preventDefault();
    };
    const move = (e: PointerEvent) => {
      const s = scene.current;
      if (!s) return;
      if (turning && e.pointerId === turning.id) {
        const [tx, ty] = at(e);
        if (Math.hypot(tx - turning.x, ty - turning.y) >= DRAG_FROM) turning = null;
      }
      if (!press) {
        // No button held: the handle under the pointer says it would be the one taken.
        const [about, tool] = [live.current.pivot, now.current.tool];
        const [hx, hy] = at(e);
        if (now.current.knife) {
          // The place a click would add is drawn as the cut's next one. Not while a button turns or moves the view.
          const { mesh, drawn, seenOnly, busy } = now.current;
          return showKnife(s, e.buttons || e.altKey || busy ? null : knifePlace(s.view(), mesh, drawn, hx, hy, REACH, seenOnly, e.ctrlKey || e.metaKey));
        }
        return s.setHot(about && tool !== "select" && !e.altKey ? hitHandle(s.view(), tool, about, s.handleSize(about), hx, hy, REACH) : null);
      }
      if (e.pointerId !== press.id) return;
      const [x, y] = at(e);
      if (press.stroke) return brushTo(s, x, y);
      if (Math.hypot(x - press.x, y - press.y) >= DRAG_FROM) press.away = true;
      if (press.drag) {
        const { mesh, drawn, snapTo, grid, steps } = now.current;
        const view = s.view();
        // A click on a handle that trembles by a pixel is brought nowhere.
        const snapped = press.away && press.snap && snappedMove(view, mesh, drawn, press.drag, x, y, { ...press.snap, to: snapTo, grid }, REACH);
        const made = snapped || dragged(view, press.drag, x, y, e.ctrlKey ? { move: steps.move ?? 0.1, turnDegrees: steps.turnDegrees ?? 15, scale: steps.scale ?? 0.1 } : steps);
        if (!made) return;
        press.m = made.m;
        s.preview(press.moved, made.m);
        now.current.onDragging(made.words);
        now.current.onDragStep?.({ m: made.m, how: press.drag.tool === "turn" ? "turn" : press.drag.tool === "scale" ? "scale" : "move", points: press.ids });
        return;
      }
      if (!press.away || press.knife) return;
      if (press.outline) {
        const last = press.outline.at(-1)!;
        if (Math.hypot(x - last[0], y - last[1]) >= OUTLINE_STEP) press.outline.push([x, y]);
        return setOutline(press.outline.map((p) => p.join(",")).join(" "));
      }
      setBox({ left: Math.min(x, press.x), top: Math.min(y, press.y), width: Math.abs(x - press.x), height: Math.abs(y - press.y) });
    };
    const up = (e: PointerEvent) => {
      const s = scene.current;
      const { mesh, drawn, mode, selection, seenOnly, busy, onSelect, onTransform } = now.current;
      if (turning && e.pointerId === turning.id) {
        // Asked of the view as it was pressed: the controls may have turned it by the few pixels a click moves.
        const { view, x, y, ring, how } = turning;
        turning = null;
        const edge = busy ? null : pickEdge(view, mesh, drawn, x, y, REACH, seenOnly);
        if (edge === null) return;
        const from: [number, number] = [mesh.pointIds[drawn.edges[edge * 2]!]!, mesh.pointIds[drawn.edges[edge * 2 + 1]!]!];
        const got = pickedOf(walked([from], ring ? "ring" : "loop", mode, mesh), mode);
        // No four-cornered face is beside the edge: there is no strip of faces, and what is selected stays.
        return got.length ? onSelect(pick(selection, mode, got, how)) : undefined;
      }
      if (!press || !s || e.pointerId !== press.id) return;
      const [x, y] = at(e);
      const was = press;
      end();
      if (was.stroke) return was.painter?.lifted(was.stroke);
      if (was.knife) {
        if (was.away || busy) return showKnife(s, null);
        return now.current.onKnife?.(knifePlace(s.view(), mesh, drawn, x, y, REACH, seenOnly, was.middle));
      }
      if (was.drag) {
        if (!was.m || isIdentity(was.m)) return s.preview(null, null);
        const how = was.drag.tool === "turn" ? "turn" : was.drag.tool === "scale" ? "scale" : "move";
        void onTransform(was.m, how, was.ids).then((ok) => ok || scene.current?.preview(null, null));
        return;
      }
      const view = s.view();
      const ids = (indices: number[]): number[] | [number, number][] =>
        mode === "point" ? indices.map((i) => mesh.pointIds[i]!) : mode === "face" ? indices.map((f) => mesh.faceIds[f]!) : indices.map((k): [number, number] => [mesh.pointIds[drawn.edges[k * 2]!]!, mesh.pointIds[drawn.edges[k * 2 + 1]!]!]);
      if (was.away && was.outline) return onSelect(pick(selection, mode, ids(inLasso(view, mesh, drawn, [...was.outline, [x, y]], mode, seenOnly)), was.how));
      if (was.away) {
        const rect = { left: Math.min(x, was.x), top: Math.min(y, was.y), right: Math.max(x, was.x), bottom: Math.max(y, was.y) };
        return onSelect(pick(selection, mode, ids(inBox(view, mesh, drawn, rect, mode, seenOnly)), was.how));
      }
      const hit = mode === "point" ? pickPoint(view, mesh, drawn, x, y, REACH, seenOnly) : mode === "edge" ? pickEdge(view, mesh, drawn, x, y, REACH, seenOnly) : pickFace(view, mesh, drawn, x, y);
      // A click on nothing selects nothing, unless it adds to or switches what is selected.
      if (hit === null) return was.how === "replace" ? onSelect(pick(selection, mode, [], "replace")) : undefined;
      onSelect(pick(selection, mode, ids([hit]), was.how));
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !press) return;
      e.preventDefault();
      e.stopPropagation();
      cancel();
    };
    el.addEventListener("pointerdown", down, true);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", cancel);
    const left = () => scene.current && !press && showKnife(scene.current, null);
    el.addEventListener("pointerleave", left);
    window.addEventListener("keydown", key, true);
    return () => {
      el.removeEventListener("pointerdown", down, true);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", cancel);
      el.removeEventListener("pointerleave", left);
      window.removeEventListener("keydown", key, true);
    };
  }, []);

  // Another view's step, or an undo, while a handle is held: what the drag showed is of a mesh that is gone.
  useEffect(() => () => scene.current?.preview(null, null), [p.mesh]);

  return (
    <div ref={host} role="application" aria-label={p.label} tabIndex={0} data-edit-viewport className={`relative h-full min-h-0 w-full touch-none overflow-hidden outline-none${p.paint ? " cursor-crosshair" : ""}`} onContextMenu={(e) => e.preventDefault()}>
      {box && <div aria-hidden className="pointer-events-none absolute border border-gold bg-gold/15" style={box} />}
      {outline && (
        <svg aria-hidden className="pointer-events-none absolute inset-0 h-full w-full">
          <polygon points={outline} fillRule="evenodd" className="fill-gold/15 stroke-gold" />
        </svg>
      )}
    </div>
  );
}
