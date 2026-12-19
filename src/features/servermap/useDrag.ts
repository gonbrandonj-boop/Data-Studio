// Moving the selected shape with the mouse or the arrow keys, and resizing an area by its corner blocks. What is drawn
// meanwhile is what will be written (shapes.ts), and the mouse writes nothing before its button goes up.

import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type RefObject } from "react";
import { api, type ServerMapView, type TableState } from "../../lib/api.ts";
import { STILL } from "../gameview/gameView.ts";
import type { StageHandle } from "./MapStage";
import { arrowStep } from "./steps.ts";
import { after, gripOf, moved, onLevel, resized, stored, type Change, type Floor, type Ray, type Shape } from "./shapes.ts";

export interface Aimed { ray: Ray; pixel: number }
interface Args {
  view: ServerMapView | null;
  map: Floor | null;
  /** The selected row's. It is another object once the table was read again. */
  shape: Shape | null;
  handle: RefObject<StageHandle | null>;
  aim: (x: { clientX: number; clientY: number; target: EventTarget | null }) => Aimed | null;
  /** `view` is the table as it is now. */
  fresh: boolean;
  /** A typed value is not saved yet. */
  typing: () => boolean;
  /** Says that the last change has to end first. */
  refuse: () => void;
  /** Says why the shape cannot be moved. */
  locked: () => void;
  write: (change: Change) => Promise<boolean>;
}

export function useDrag(a: Args) {
  const { view, map, shape } = a, latest = useRef(a);
  latest.current = a;
  const free = !!shape && !!view?.editable.includes(shape.list);
  /** Where the shape `of` is drawn until the table is read again. */
  const [ghost, setGhost] = useState<{ of: Shape; shape: Shape } | null>(null);
  const press = useRef<{ of: Shape; on: boolean; stop: () => void } | null>(null);
  const dragged = useRef(false); // the last press was no click, also when it ended where it began
  const written = useRef<Shape | null>(null); // its change is on its way, or not in `view` yet
  const steps = useRef<(Pick<Shape, "list" | "row"> & { dx: number; dz: number })[]>([]); // arrow keys that wait for the change before them

  const ready = () => latest.current.fresh && !latest.current.typing() && written.current !== latest.current.shape;
  const send = async (view: ServerMapView, of: Shape, change: Change) => {
    written.current = of;
    setGhost({ of, shape: after(view, of, change) });
    if (await latest.current.write(change)) return;
    written.current = null;
    steps.current = [];
    setGhost(null);
  };

  const onDown = (x: PointerEvent) => {
    dragged.current = false;
    press.current?.stop();
    const aimed = x.button === 0 ? a.aim(x) : null, grip = aimed && shape && map && gripOf(aimed.ray, shape, map, aimed.pixel, free);
    if (!grip || !view) return;
    const canvas = x.target as HTMLCanvasElement, { clientX, clientY } = x, off = new AbortController(), first = ready(); // a value typed until now is saved by this very press
    let change: Change | null = null;
    const mine = { of: shape, on: false, stop: () => (off.abort(), (press.current = null), setGhost(null)) };
    press.current = mine;
    const move = (m: globalThis.PointerEvent) => {
      if (m.buttons !== 1) return mine.stop();
      if (!mine.on) {
        if (Math.hypot(m.clientX - clientX, m.clientY - clientY) <= STILL) return;
        dragged.current = true;
        if (!free || !first || latest.current.shape !== shape) {
          mine.stop();
          return free ? latest.current.refuse() : latest.current.locked();
        }
        mine.on = true;
      }
      const now = a.aim(m), to = now && onLevel(now.ray, grip.at[1]);
      if (!to) return;
      const dx = to[0] - grip.at[0], dz = to[1] - grip.at[2], box = shape.boxes[0];
      change = grip.corner === null || !box ? moved(view, shape, dx, dz, map, grip.point) : resized(view, shape, grip.corner, (grip.corner === 1 || grip.corner === 2 ? box.x1 : box.x0) + dx, (grip.corner > 1 ? box.z1 : box.z0) + dz);
      setGhost({ of: shape, shape: change ? after(view, shape, change) : shape });
    };
    const up = () => {
      mine.stop();
      if (!change) return;
      if (ready() && latest.current.shape === shape) void send(view, shape, change);
      else latest.current.refuse();
    };
    canvas.setPointerCapture(x.pointerId); // a drag goes on outside the map and the window
    canvas.addEventListener("pointermove", move, { signal: off.signal });
    canvas.addEventListener("pointerup", up, { signal: off.signal });
    canvas.addEventListener("lostpointercapture", mine.stop, { signal: off.signal });
    window.addEventListener("blur", mine.stop, { signal: off.signal });
    window.addEventListener("keydown", (k) => {
      if (k.key !== "Escape" || !mine.on) return;
      k.preventDefault();
      k.stopImmediatePropagation();
      mine.stop();
    }, { signal: off.signal, capture: true });
  };
  useEffect(() => {
    const held = press.current;
    if (!held?.on || held.of === shape) return; // a press that has not moved yet is refused once it does
    held.stop(); // the table changed under the pointer, by Ctrl+Z for example
    latest.current.refuse();
  }, [shape]);
  useEffect(() => () => press.current?.stop(), []);

  const next = () => {
    const { view, map, shape } = latest.current;
    steps.current = steps.current.filter((s) => s.list === shape?.list && s.row === shape.row);
    if (steps.current.length > 0 && latest.current.typing()) return (steps.current = []), latest.current.refuse(); // not at some later change
    while (view && map && shape && steps.current.length > 0 && ready()) {
      const { dx, dz } = steps.current.shift()!, change = moved(view, shape, dx, dz, map);
      if (change) void send(view, shape, change);
    }
  };
  useEffect(next, [shape, a.fresh]);
  /** The arrow keys, in the direction the camera looks: one step, with Shift ten. */
  const onKey = (x: KeyboardEvent) => {
    const camera = a.handle.current?.camera, step = camera && arrowStep(x.code, x.shiftKey, camera.rotation.y);
    if (!step || x.ctrlKey || x.altKey || x.metaKey) return;
    x.preventDefault();
    if (!shape || !map || press.current?.on || (x.repeat && !(free && ready()))) return; // a held key waits
    if (!free) return a.locked();
    if (a.typing()) return a.refuse();
    steps.current.push({ list: shape.list, row: shape.row, dx: step[0], dz: step[1] });
    next();
  };

  return {
    onDown, onKey, dragged, free,
    /** The selected shape where it is to be drawn. */
    shape: ghost && ghost.of === shape ? ghost.shape : shape,
    /** The pointer would move it. */
    holds: (aimed: Aimed) => free && !!shape && !!map && gripOf(aimed.ray, shape, map, aimed.pixel, true) !== null,
    moving: press.current?.on === true,
  };
}

/** The write of a shape's move, resize or turn: through the grid's row `selected` of table `tableId`; `count`: its list's
 *  rows as drawn. */
export function tableWrite(tableId: number, view: ServerMapView | null, selected: Pick<Shape, "list" | "row"> | null, count: number | undefined, run: (fn: () => Promise<TableState>) => Promise<boolean>) {
  return async ({ row, edits }: Change): Promise<boolean> => {
    const list = selected?.list, point = list === "npcs" ? Number(edits[0]?.path[1] ?? 0) : 0; // the point of its way that was dragged
    const at = view && selected && stored(view, selected, point);
    if (!at) return false;
    return run(async () => {
      // The numbers it moves from must still be the table's: an editor whose tab was left may have written one just now.
      const inner = at.inside.length > 0, [rows, place] = await Promise.all([api.tableView(tableId, [list!], 0, 1, "", []), api.tableView(tableId, inner ? [...row, at.inside[0]!] : [list!], inner ? Number(at.inside[1]) : selected!.row, 1, "", [])]);
      const now = (key: string) => Number(place.rows[0]?.cells[place.columns.findIndex((c) => c.key === key)]?.text);
      if (rows.count !== count || Object.entries(at.now).some(([key, n]) => now(key) !== n)) throw new Error("The map was changed meanwhile: nothing was moved");
      return api.tableSetFields(tableId, row, edits);
    });
  };
}
