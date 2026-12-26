// The UV view: where each face takes its picture from, drawn over that picture. A click selects the face whose UVs
// lie under it, a drag on nothing a box of faces, a drag on a selected face moves the selected faces' UVs: shown at
// once, a step of the document when the button is let go, nothing when Escape is pressed first. The corners of the
// selected faces are drawn as small squares: a click on one chooses that corner, a drag moves it alone, or with the
// corners that share its point and UV when they are kept joined. The wheel zooms at
// the pointer; the middle or right button moves the view. With the brush taken up, the left button paints on the
// picture instead: one drag is one stroke.

import { useEffect, useMemo, useRef, useState } from "react";
import type { Stroke } from "./paint.ts";
import type { Picture } from "./scene.ts";
import { pick, type How, type Selection } from "./select.ts";
import { cornerAtUv, cornerIndex, cornerPair, cornersOf, faceAtUv, facesInUvBox, fitted, resized, toPixel, toUv, uvIsIdentity, uvMove, withMates, zoomed, type M23, type UV, type UvFrame } from "./uv.ts";
import type { Painter } from "./usePaint.ts";
import type { SourceMesh } from "./wire.ts";

const DRAG_FROM = 4;
const ZOOM_STEP = 1.15;
/** How near a corner's square the pointer takes hold of it, in pixels, and half the square's side. */
const CORNER_REACH = 7;
const CORNER_HALF = 3;
/** With more faces selected than this, their corners are neither drawn nor taken hold of one by one. */
const CORNERS_UP_TO = 2000;

interface Props {
  mesh: SourceMesh;
  selection: Selection;
  picture: Picture | null;
  /** One more whenever the picture's pixels changed in place. */
  pictureAt?: number;
  /** Corners of other faces at the same point and UV go with the selected faces. */
  sticky: boolean;
  /** A drag snaps to this many UV units; null: to none. */
  step: number | null;
  busy: boolean;
  onSelect: (next: Selection) => void;
  /** A drag was let go: the step to make of these corners (indices). */
  onMove: (m: M23, corners: number[]) => Promise<boolean>;
  /** The one corner chosen, as the document names it; null: none. */
  corner: [number, number] | null;
  onCorner: (corner: [number, number] | null) => void;
  onDragging: (words: string | null) => void;
  /** The brush is taken up: the left button paints. */
  paint?: Painter | null;
  label: string;
}

/** The theme's colours, read where the view is drawn. */
function colours(el: HTMLElement) {
  const css = getComputedStyle(el);
  const of = (name: string, or: string) => css.getPropertyValue(name).trim() || or;
  return { back: of("--color-bg-1", "#0e0f12"), frame: of("--color-edge", "#6b707c"), line: of("--color-text-3", "#a3a9b6"), chosen: "#ffb020", box: of("--color-gold", "#4c8fe6") };
}

export function UvPane(p: Props) {
  const host = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState<[number, number]>([0, 0]);
  const [frame, setFrame] = useState<UvFrame | null>(null);
  /** Whether the user placed the picture (wheel, pan): until then it stays fitted to the view (uv.ts `resized`). */
  const own = useRef(false);
  const [drag, setDrag] = useState<{ by: UV; corners: number[] } | { box: [UV, UV] } | null>(null);
  const [hover, setHover] = useState<[number, number] | null>(null);
  /** The picture on a canvas of its own, which the view draws scaled; `sheetAt` is one more whenever it changed. */
  const sheet = useRef<HTMLCanvasElement | null>(null);
  const [sheetAt, setSheetAt] = useState(0);
  const now = useRef({ p, frame, size });
  now.current = { p, frame, size };

  const chosen = useMemo(() => new Set(p.selection.faces.flatMap((id) => p.mesh.faceIndex.get(id) ?? [])), [p.selection.faces, p.mesh]);
  const moving = useMemo(() => cornersOf(p.mesh, p.selection.faces, p.sticky), [p.mesh, p.selection.faces, p.sticky]);
  const handles = chosen.size <= CORNERS_UP_TO;
  const picked = p.corner ? cornerIndex(p.mesh, p.corner) : null;
  const live = useRef({ chosen, moving, handles });
  live.current = { chosen, moving, handles };

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const sized = new ResizeObserver(() => {
      const next: [number, number] = [el.clientWidth, el.clientHeight];
      setSize(next);
      setFrame((f) => resized(f, own.current, el.dataset.pressed !== undefined, next[0], next[1]));
    });
    sized.observe(el);
    return () => sized.disconnect();
  }, []);

  // The picture's pixels are put on its canvas again whenever they change: a stroke is seen while it is drawn.
  useEffect(() => {
    const pic = p.picture;
    if (!pic) sheet.current = null;
    else {
      const c = sheet.current ?? document.createElement("canvas");
      if (c.width !== pic.width || c.height !== pic.height) [c.width, c.height] = [pic.width, pic.height];
      c.getContext("2d")?.putImageData(new ImageData(pic.rgba as Uint8ClampedArray<ArrayBuffer>, pic.width, pic.height), 0, 0);
      sheet.current = c;
    }
    setSheetAt((n) => n + 1);
  }, [p.picture, p.pictureAt]);

  useEffect(() => {
    const [c, el] = [canvas.current, host.current];
    const g = c?.getContext("2d");
    if (!c || !g || !el || !frame || !size[0] || !size[1]) return;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    c.width = Math.round(size[0] * ratio);
    c.height = Math.round(size[1] * ratio);
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    const col = colours(el);
    g.fillStyle = col.back;
    g.fillRect(0, 0, size[0], size[1]);
    const [x0, y0] = toPixel(frame, [0, 0]);
    const image = sheet.current;
    if (image) {
      g.imageSmoothingEnabled = frame.scale < image.width * 2;
      g.drawImage(image, x0, y0, frame.scale, frame.scale);
    }
    g.lineWidth = 1;
    g.strokeStyle = col.frame;
    g.strokeRect(x0 + 0.5, y0 + 0.5, frame.scale, frame.scale);
    const m = p.mesh;
    const by = drag && "by" in drag ? drag.by : null;
    const held = drag && "by" in drag ? new Set(drag.corners) : null;
    const at = (corner: number): UV => {
      const uv: UV = [m.cornerUv[corner * 2]!, m.cornerUv[corner * 2 + 1]!];
      return toPixel(frame, held?.has(corner) && by ? [uv[0] + by[0], uv[1] + by[1]] : uv);
    };
    const outline = (f: number) => {
      const first = m.faceFirst[f]!;
      g.moveTo(...at(first));
      for (let k = 1; k < m.faceCount[f]!; k++) g.lineTo(...at(first + k));
      g.closePath();
    };
    g.beginPath();
    for (let f = 0; f < m.faceIds.length; f++) if (!chosen.has(f)) outline(f);
    g.strokeStyle = col.line;
    g.globalAlpha = image ? 0.75 : 0.55;
    g.stroke();
    g.beginPath();
    chosen.forEach(outline);
    g.globalAlpha = 0.28;
    g.fillStyle = col.chosen;
    g.fill();
    g.globalAlpha = 1;
    g.strokeStyle = col.chosen;
    g.lineWidth = 1.5;
    g.stroke();
    if (handles) {
      // Each corner of the selected faces as a small square; the chosen one larger and filled.
      g.fillStyle = col.back;
      for (const f of chosen) {
        for (let k = 0; k < m.faceCount[f]!; k++) {
          const c = m.faceFirst[f]! + k;
          if (c === picked) continue;
          const [x, y] = at(c);
          g.fillRect(x - CORNER_HALF, y - CORNER_HALF, CORNER_HALF * 2, CORNER_HALF * 2);
          g.strokeRect(x - CORNER_HALF + 0.5, y - CORNER_HALF + 0.5, CORNER_HALF * 2 - 1, CORNER_HALF * 2 - 1);
        }
      }
      if (picked !== null) {
        const [x, y] = at(picked);
        g.fillStyle = col.chosen;
        g.fillRect(x - CORNER_HALF - 2, y - CORNER_HALF - 2, CORNER_HALF * 2 + 4, CORNER_HALF * 2 + 4);
      }
    }
    if (drag && "box" in drag) {
      const [a, b] = [toPixel(frame, drag.box[0]), toPixel(frame, drag.box[1])];
      g.fillStyle = col.box;
      g.globalAlpha = 0.15;
      g.fillRect(a[0], a[1], b[0] - a[0], b[1] - a[1]);
      g.globalAlpha = 1;
      g.strokeStyle = col.box;
      g.lineWidth = 1;
      g.strokeRect(a[0] + 0.5, a[1] + 0.5, b[0] - a[0], b[1] - a[1]);
    }
    if (p.paint && hover) {
      // The brush as large as it paints: its size is in pixels of the picture.
      g.beginPath();
      g.arc(hover[0], hover[1], Math.max(1.5, ((p.paint.brush.size / 2) * frame.scale) / p.paint.canvas.width), 0, Math.PI * 2);
      g.strokeStyle = col.chosen;
      g.lineWidth = 1;
      g.stroke();
    }
  }, [p.mesh, chosen, handles, picked, frame, size, sheetAt, drag, hover, p.paint]);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let press: { x: number; y: number; id: number; how: How; from: UV; on: boolean; corner: number | null; pan: UvFrame | null; dragged: boolean; by: UV; stroke: Stroke | null; painter: Painter | null } | null = null;
    const at = (e: PointerEvent | WheelEvent): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    const end = () => {
      press = null;
      delete el.dataset.pressed;
      // A size the view was told while the press was held is fitted to now.
      setFrame((f) => resized(f, own.current, false, now.current.size[0], now.current.size[1]));
      setDrag(null);
      now.current.p.onDragging(null);
    };
    /** The stroke being drawn is taken back: the picture is as it was. */
    const dropStroke = () => {
      if (!press?.stroke) return;
      press.stroke.takeBack();
      press.painter?.touched();
    };
    const down = (e: PointerEvent) => {
      const f = now.current.frame;
      if (!f || press || (e.button === 0 && now.current.p.busy)) return;
      const [x, y] = at(e);
      const from = toUv(f, x, y);
      const painter = e.button === 0 ? (now.current.p.paint ?? null) : null;
      let stroke: Stroke | null = null;
      if (painter) {
        const [px, py] = [from[0] * painter.canvas.width, from[1] * painter.canvas.height];
        if (e.altKey) return painter.pick(px, py);
        stroke = painter.begin();
        if (!stroke) return;
        stroke.to(px, py);
        painter.touched();
      }
      const under = stroke ? null : faceAtUv(now.current.p.mesh, from);
      // A corner of a selected face under the pointer is taken hold of before the face it belongs to.
      const corner = stroke || e.button !== 0 || !live.current.handles ? null : cornerAtUv(now.current.p.mesh, live.current.chosen, from, CORNER_REACH / f.scale);
      press = { x, y, id: e.pointerId, how: e.shiftKey ? "add" : e.ctrlKey || e.metaKey ? "toggle" : "replace", from, on: e.button === 0 && (corner !== null || (under !== null && live.current.chosen.has(under))), corner, pan: e.button === 0 ? null : f, dragged: false, by: [0, 0], stroke, painter };;
      // Escape is this press's while it is held, and not the editing view's (MeshEditor reads the mark).
      el.dataset.pressed = "";
      el.setPointerCapture(e.pointerId);
      el.focus();
      e.preventDefault();
    };
    const move = (e: PointerEvent) => {
      const f = now.current.frame;
      if (now.current.p.paint) setHover(at(e));
      if (!press || !f || e.pointerId !== press.id) return;
      const [x, y] = at(e);
      if (press.stroke && press.painter) {
        const to = toUv(f, x, y);
        press.stroke.to(to[0] * press.painter.canvas.width, to[1] * press.painter.canvas.height);
        return press.painter.touched();
      }
      if (!press.dragged && Math.hypot(x - press.x, y - press.y) < DRAG_FROM) return;
      press.dragged = true;
      if (press.pan) return (own.current = true), setFrame({ ...press.pan, x: press.pan.x + x - press.x, y: press.pan.y + y - press.y });
      const to = toUv(f, x, y);
      if (!press.on) return setDrag({ box: [press.from, to] });
      const step = now.current.p.step ?? (e.ctrlKey ? 0.0625 : null);
      const snap = (v: number) => (step ? Number((Math.round(v / step) * step).toFixed(9)) : v);
      press.by = [snap(to[0] - press.from[0]), snap(to[1] - press.from[1])];
      setDrag({ by: press.by, corners: press.corner === null ? live.current.moving : withMates(now.current.p.mesh, press.corner, now.current.p.sticky) });
      const signed = (v: number) => `${v < 0 ? "−" : "+"}${Math.abs(v).toFixed(4)}`;
      now.current.p.onDragging(`U ${signed(press.by[0])}, V ${signed(press.by[1])}`);
    };
    const up = (e: PointerEvent) => {
      const f = now.current.frame;
      if (!press || !f || e.pointerId !== press.id) return;
      const was = press;
      const [x, y] = at(e);
      const { mesh, selection, onSelect, onMove, onCorner, sticky } = now.current.p;
      end();
      if (was.stroke) return was.painter?.lifted(was.stroke);
      if (was.pan) return;
      const ids = (faces: number[]) => faces.map((i) => mesh.faceIds[i]!);
      if (was.corner !== null) {
        // A click chooses the corner; a drag moves it, alone or with those joined to it.
        onCorner(cornerPair(mesh, was.corner));
        const m = uvMove(was.by[0], was.by[1]);
        if (was.dragged && !uvIsIdentity(m)) void onMove(m, withMates(mesh, was.corner, sticky));
        return;
      }
      onCorner(null);
      if (!was.dragged) {
        const hit = faceAtUv(mesh, was.from);
        if (hit === null) return was.how === "replace" ? onSelect(pick(selection, "face", [], "replace")) : undefined;
        return onSelect(pick(selection, "face", ids([hit]), was.how));
      }
      if (!was.on) return onSelect(pick(selection, "face", ids(facesInUvBox(mesh, was.from, toUv(f, x, y))), was.how));
      const m = uvMove(was.by[0], was.by[1]);
      if (!uvIsIdentity(m)) void onMove(m, live.current.moving);
    };
    const cancel = () => {
      dropStroke();
      if (press) end();
    };
    const leave = () => setHover(null);
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const [x, y] = at(e);
      own.current = true;
      setFrame((f) => f && zoomed(f, x, y, e.deltaY < 0 ? ZOOM_STEP : 1 / ZOOM_STEP));
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !press) return;
      e.preventDefault();
      e.stopPropagation();
      dropStroke();
      end();
    };
    el.addEventListener("pointerleave", leave);
    el.addEventListener("pointerdown", down);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", cancel);
    el.addEventListener("wheel", wheel, { passive: false });
    window.addEventListener("keydown", key, true);
    return () => {
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("pointerdown", down);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", cancel);
      el.removeEventListener("wheel", wheel);
      window.removeEventListener("keydown", key, true);
    };
  }, []);

  return (
    <div ref={host} role="application" aria-label={p.label} tabIndex={0} data-uv-view data-uv-frame={frame ? `${frame.scale} ${frame.x} ${frame.y}` : undefined} className="relative h-full min-h-0 w-full touch-none overflow-hidden outline-none" onContextMenu={(e) => e.preventDefault()} onDoubleClick={() => !p.paint && size[0] && ((own.current = false), setFrame(fitted(size[0], size[1])))}>
      <canvas ref={canvas} className="block h-full w-full" />
      <div className="pointer-events-none absolute bottom-2 left-3 right-3 text-2xs text-text-3">{p.paint ? "Drag paints on the picture; Alt+click takes the colour under the pointer; Esc takes a stroke back while it is drawn. The wheel zooms, the middle or right button moves the view." : "Click selects a face by its UVs; drag a selected face to move the selected UVs, or one of its corners (the small squares) to move that corner. The wheel zooms, the middle or right button moves the view, a double click shows the whole picture."}</div>
    </div>
  );
}
