// "Measure distance" on the 3D map page: left clicks on the ground make a path, and the window says how long each piece
// and the whole of it is. It only reads: nothing is written to the map, its draft or the server's table, so there is
// nothing to undo. While its window is open the left button on the map is its own, and no other tool's.
import { useEffect, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import * as THREE from "three";
import { errorMessage } from "../../../lib/api";
import { Button, cx } from "../../../components/ui/primitives";
import { still } from "../../gameview/gameView";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import type { StageHandle } from "../MapStage";
import { onLevel, type Floor } from "../shapes";
import { ndcAt } from "../splitViews.ts";
import { groundUnder } from "../tools/groundHit";
import { added, copyWords, measured, placeWords, riseWords, spanOf, stepsWords, type Point, type Span } from "./measure.ts";
import { measureOverlay, type MeasureOverlay } from "./overlay.ts";

interface Props {
  /** The key the workspace's menus open its window by. */
  tool: string;
  handle: RefObject<StageHandle | null>;
  /** The page's 3D box: a left press on its canvas is the tool's while the window is open. */
  box: RefObject<HTMLDivElement | null>;
  /** The client's map (`ClientMap`): its ground is what is clicked. */
  map: Floor | null;
  /** Where the map has no ground of its own (a dungeon), the height the points lie on. Without one no point is taken
   *  there. */
  level?: number | null;
}

/** Where the pointer is on the ground, and in the 3D box (pixels from its upper left). */
interface Pointer { spot: Point; left: number; top: number }
interface Note { words: string; warn: boolean }

/** The length at the pointer stands this far right of and under it, in pixels. */
const BESIDE = 16;
const NOT_ON_GROUND = "No point was added: the pointer was not over the ground.";
const EMPTY: Span = { straight: 0, flat: 0, rise: 0 };

/** Where the pointer meets the ground, in the game's steps; null on a look-only view and beside the ground. */
function spotAt(stage: StageHandle, map: Floor, canvas: HTMLCanvasElement, at: { clientX: number; clientY: number }, level: number | null): Point | null {
  const ndc = ndcAt(canvas, at), caster = new THREE.Raycaster();
  if (!ndc) return null;
  caster.setFromCamera(new THREE.Vector2(...ndc), stage.eye);
  const { origin: o, direction: d } = caster.ray, ray = { from: [o.x, o.y, -o.z], way: [d.x, d.y, -d.z] } as const;
  const hit = groundUnder({ ray, pixel: 0 }, map);
  if (hit || level === null) return hit;
  const flat = onLevel(ray, level);
  return flat && { x: flat[0], y: level, z: flat[1] };
}

/** Whether a key is the path's: the map or this window has the focus, and nothing is typed into. */
function keysAreMine(box: HTMLElement, body: HTMLElement | null): boolean {
  const on = document.activeElement, mine = body?.closest('[role="dialog"]') ?? body;
  if (!(on instanceof HTMLElement) || on.isContentEditable || on instanceof HTMLInputElement || on instanceof HTMLTextAreaElement || on instanceof HTMLSelectElement) return false;
  return on === box || (on instanceof HTMLCanvasElement && box.contains(on)) || !!mine?.contains(on);
}

function Row({ name, cells, className }: { name: string; cells: readonly [string, string, string]; className?: string }) {
  return (
    <div role="row" className={cx("grid grid-cols-[1fr_4rem_5.5rem_4rem] gap-x-2 px-0.5", className)}>
      <span role="rowheader" className="truncate">{name}</span>
      {cells.map((words, i) => <span key={i} role="cell" className="text-right tabular">{words}</span>)}
    </div>
  );
}
const cellsOf = (s: Span) => [stepsWords(s.straight), stepsWords(s.flat), riseWords(s.rise)] as const;

export default function MeasureTool({ tool, handle, box, map, level = null }: Props) {
  const [open] = useShared(tool, false);
  const [points, setPoints] = useState<readonly Point[]>([]);
  const [pointer, setPointer] = useState<Pointer | null>(null);
  const [note, setNote] = useState<Note | null>(null);
  const body = useRef<HTMLDivElement>(null), drawn = useRef<MeasureOverlay | null>(null);
  const now = useRef({ map, level });
  now.current = { map, level };

  const removeLast = () => (setNote(null), setPoints((path) => path.slice(0, -1)));
  const clear = () => (setNote(null), setPoints((path) => (path.length ? [] : path)));
  // Another map's ground, or the window closed: the path was of what was shown.
  useEffect(() => void (clear(), setPointer(null)), [open, map]);

  // ---- drawing ----
  useEffect(() => {
    const stage = handle.current;
    if (!open || !stage || !map) return;
    const made = (drawn.current = measureOverlay());
    stage.scene.add(made.group);
    return () => ((drawn.current = null), made.dispose(), stage.draw());
  }, [handle, map, open]);
  useEffect(() => {
    if (!drawn.current) return;
    drawn.current.set(points, pointer?.spot ?? null);
    handle.current?.draw();
  }, [handle, map, open, points, pointer]);

  // ---- the pointer and the keys ----
  useEffect(() => {
    const el = box.current;
    if (!open || !el) return;
    let pressed: { x: number; y: number; id: number; canvas: HTMLCanvasElement } | null = null, taken = false, frame = 0;
    const canvasOf = (e: Event) => (e.target instanceof HTMLCanvasElement && el.contains(e.target) ? e.target : null);
    const spot = (canvas: HTMLCanvasElement, at: { clientX: number; clientY: number }) => {
      const stage = handle.current, { map, level } = now.current;
      return stage && map ? spotAt(stage, map, canvas, at, level) : null;
    };
    const down = (e: PointerEvent) => {
      const canvas = canvasOf(e);
      // The right and middle buttons are the camera's, and so is the left one with Alt (its orbit); the click after an
      // orbit is the tool's all the same, so it selects nothing.
      taken = !!canvas && e.button === 0;
      if (!canvas || !taken || e.altKey) return;
      // Before the page and every tool on it hear of the press: nothing is chosen, moved, drawn or painted by it.
      e.stopPropagation();
      e.preventDefault();
      canvas.focus({ preventScroll: true }); // Backspace and Escape are then the path's
      pressed = { x: e.clientX, y: e.clientY, id: e.pointerId, canvas };
    };
    const up = (e: PointerEvent) => {
      const was = pressed;
      if (!was || e.pointerId !== was.id) return;
      pressed = null;
      e.stopPropagation();
      if (e.button !== 0 || !still(was, e)) return; // a drag adds no point
      const at = spot(was.canvas, e);
      if (!at) return setNote({ words: NOT_ON_GROUND, warn: true });
      setNote(null);
      setPoints((path) => added(path, at));
    };
    const lost = () => void (pressed = null);
    // The click that follows a press of the tool's selects nothing.
    const swallow = (e: MouseEvent) => taken && e.button === 0 && canvasOf(e) && e.stopPropagation();
    const leave = () => (cancelAnimationFrame(frame), setPointer(null));
    const move = (e: PointerEvent) => {
      const canvas = canvasOf(e), at = { clientX: e.clientX, clientY: e.clientY };
      if (!canvas) return leave(); // over a window or a look-only view
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const found = spot(canvas, at), from = el.getBoundingClientRect();
        setPointer(found && { spot: found, left: at.clientX - from.left, top: at.clientY - from.top });
      });
    };
    const key = (e: KeyboardEvent) => {
      if ((e.key !== "Escape" && e.key !== "Backspace") || e.ctrlKey || e.metaKey || e.altKey || !keysAreMine(el, body.current)) return;
      // Also with no point left, where the key does nothing: the page's Escape would let go of what is chosen, the
      // window's would close it.
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") clear();
      else removeLast();
    };
    // On the window, before the page: React hears a press at its root, so a listener on the box would come after the
    // page's own, which starts its drags there.
    const off = new AbortController(), first = { capture: true, signal: off.signal };
    window.addEventListener("pointerdown", down, first);
    window.addEventListener("pointerup", up, first);
    window.addEventListener("pointercancel", lost, first);
    window.addEventListener("pointermove", move, first);
    window.addEventListener("click", swallow, first);
    window.addEventListener("dblclick", swallow, first);
    window.addEventListener("keydown", key, first);
    window.addEventListener("blur", lost, { signal: off.signal });
    el.addEventListener("pointerleave", leave, { signal: off.signal });
    const cursor = el.style.cursor;
    el.style.cursor = "crosshair";
    return () => {
      off.abort();
      cancelAnimationFrame(frame);
      el.style.cursor = cursor;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [box, handle, open]);

  const copy = () => {
    const text = copyWords(points), clipboard: Clipboard | undefined = navigator.clipboard;
    if (!text) return;
    if (!clipboard) return setNote({ words: "Not copied: this window has no clipboard to copy to.", warn: true });
    clipboard.writeText(text).then(
      () => setNote({ words: "The path's distances are on the clipboard.", warn: false }),
      (x: unknown) => setNote({ words: `Not copied: ${errorMessage(x)}`, warn: true }),
    );
  };

  if (!open) return null;
  const whole = measured(points), first = points[0], last = points[points.length - 1];
  const toPointer = last && pointer ? spanOf(last, pointer.spot) : null;
  const ground =
    !map ? "The map's ground is not there yet: no point can be put on it."
    : map.field ? null
    : level === null ? "The studio reads no floor of this map (a dungeon): no point can be put on it."
    : `The studio reads no floor of this map (a dungeon): the points lie on the level ${stepsWords(level)}, so no heights are measured. Look from above for exact places.`;
  return (
    <Float tool={tool} title="Measure distance">
      <div ref={body} role="group" aria-label="Measure distance" className="flex w-96 cursor-default flex-col gap-1.5 px-2 py-1.5 text-xs text-text-1">
        <p className="text-2xs text-text-2">Click the ground to add a point. The right and middle buttons, and Alt with the left one, still move the camera. Distances are in the game's steps; nothing on the map is changed.</p>
        {ground && <p role="note" className="text-2xs text-warn">{ground}</p>}
        <div role="table" aria-label="The path's segments" className="max-h-56 overflow-y-auto">
          <Row name="Segment" cells={["Straight", "Over the map", "Height"]} className="sticky top-0 bg-bg-0 text-2xs text-text-2" />
          {whole?.spans.map((s, i) => <Row key={i} name={`${i + 1} to ${i + 2}`} cells={cellsOf(s)} />)}
          {toPointer && <Row name="To the pointer" cells={cellsOf(toPointer)} className="text-text-2" />}
          <Row name={`Path of ${points.length} point${points.length === 1 ? "" : "s"}`} cells={cellsOf(whole?.total ?? EMPTY)} className="sticky bottom-0 border-t border-line bg-bg-0 font-medium text-text-0" />
        </div>
        {first && last && (
          <p className="tabular">
            From {placeWords(first)}
            {points.length > 1 && <><br />To {placeWords(last)}</>}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-1">
          <Button disabled={points.length === 0} onClick={removeLast} title="Backspace, while the map or this window has the focus">Remove the last point</Button>
          <Button disabled={points.length === 0} onClick={clear} title="Escape, while the map or this window has the focus">Clear</Button>
          <Button disabled={points.length < 2} onClick={copy} title="Copies the whole path's distances and its two ends as text">Copy</Button>
        </div>
        {note && <p role="status" className={cx("text-2xs", note.warn ? "text-warn" : "text-text-2")}>{note.words}</p>}
      </div>
      {pointer && toPointer && box.current && createPortal(
        <div aria-hidden className="pointer-events-none absolute z-10 rounded-sm bg-bg-0/90 px-1.5 py-0.5 text-xs text-text-0 tabular" style={{ left: pointer.left + BESIDE, top: pointer.top + BESIDE }}>
          {stepsWords(toPointer.straight)}
        </div>,
        box.current,
      )}
    </Float>
  );
}
