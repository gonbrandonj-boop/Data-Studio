// The pointer's gestures of the tool row (useMapTools.ts): a box drawn on the screen selects what lies in it; with the
// Move tool, a drag of one of many chosen things moves them all (or of a ladder's client object alone, with its ladder); with an area, sound zone or named box tool, a box drawn on the
// ground is the new area; with the Size tool, a client box's corner or a sound's ring is dragged. Nothing is written
// before the button goes up; Escape, a lost pointer or a lost focus end the gesture with nothing written.

import { useMemo, useRef, useState, type MutableRefObject, type PointerEvent } from "react";
import { STILL } from "../../gameview/gameView";
import type { MapSel, V3 } from "../../world/mapModel";
import { objectBox } from "../../world/mapModel";
import { gripOf, onLevel, shapeOf, type Ray } from "../shapes";
import { groundBox } from "./serverRows";
import { cornerTo, radiusSet, resizedBox, sizeOf } from "./clientRows";
import { grabbable, rectOf, samePick, spotOf, type Picked, type Rect, type Spot } from "./picked";
import { inLasso, inRectByBounds } from "./selection";
import { movesWhole } from "./altCopy";
import type { Marquee, Mode, ToolArgs } from "./useMapTools";

/** The lists a box drawn on the ground adds a row to, by the tool: the server's areas, the client's sound zones and
 *  named boxes. */
export const DRAWN = { area: "monster_areas", respawn: "respawn_areas", soundZone: "soundZones", namedBox: "areas" } as const;
export type Drawn = (typeof DRAWN)[keyof typeof DRAWN];
import { groundUnder } from "./groundHit";
import { portalHeld } from "./portals";
import { checkDraft } from "../../legacy/move3d";
import { modalOpen } from "../../workspace/commands";

/** How near a thing's place the pointer has to be to hold it, in pixels. */
const NEAR = 14;
/** How many times its radius a sound is heard within (marks3d.ts). */
const HEARD = 20;

/** A handle under the pointer (`handleAt`). */
type Handle = { move: Spot; ray: Ray } | { corner: { at: [0 | 1, 0 | 1] } } | { ring: { center: V3; radius: number } } | { grip: true };

interface GestureArgs {
  latest: MutableRefObject<ToolArgs>;
  mode: Mode;
  picks: Picked[];
  many: Picked[];
  /** The one thing chosen moves by these gestures too (a ladder's client object, useMapTools `alonePick`). */
  alone: boolean;
  setMany: (p: Picked[]) => void;
  pointer: MutableRefObject<{ clientX: number; clientY: number; target: EventTarget | null } | null>;
  screenOf: () => ((s: Spot) => { x: number; y: number } | null) | null;
  pickUnder: (x: { clientX: number; clientY: number; target: EventTarget | null }) => Picked | null;
  clientShown: () => { doc: NonNullable<ToolArgs["client"]["doc"]>; layers: ToolArgs["client"]["layers"] } | null;
  moveAll: (dx: number, dz: number) => void;
  /** Copies of what is chosen by this step, and what is chosen stays (useMapTools `copyAll`). */
  copyAll: (dx: number, dz: number) => void;
  drawn: (box: { x0: number; z0: number; x1: number; z1: number }, list: Drawn) => void;
  /** How a drag over empty ground chooses: a rectangle, or a line drawn round the things. */
  marquee: Marquee;
  /** These are what is chosen now: one is the row selected, more are the many. */
  taken: (found: readonly Picked[]) => Picked[];
  /** The pivot tool's click: the handles stand at this point of the ground. */
  setPivot: (at: Spot) => void;
}

/** A line drawn round things takes a new point once the pointer is this far from the last, in pixels. */
const LASSO_STEP = 4;

export function useGestures(a: GestureArgs) {
  const [rect, setRect] = useState<Rect | null>(null);
  const [lasso, setLasso] = useState<{ x: number; y: number }[] | null>(null);
  const [by, setBy] = useState<{ x: number; z: number } | null>(null);
  const [box, setBox] = useState<{ x0: number; z0: number; x1: number; z1: number; y: number } | null>(null);
  const [dragged, setDragged] = useState<Spot[] | null>(null);
  // The last press was a gesture of the tool row: the click after it is no pick.
  const took = useRef(false);

  // The one client row the Size tool works on, and its handles.
  const sizing = a.mode === "size" && a.picks.length === 1 && a.picks[0]!.half === "client" ? (a.picks[0] as MapSel & { half: "client" }) : null;
  const doc = a.latest.current.client.doc;
  const handles = useMemo(() => (sizing && doc ? sizeOf(doc, sizing) : null), [sizing?.layer, sizing?.row, doc]); // eslint-disable-line react-hooks/exhaustive-deps
  const corners = dragged ?? handles?.corners.map((c) => c.spot) ?? [];

  /** Follows the pointer on the canvas until the button goes up (`done`) or the gesture is let go (`lost`). */
  const follow = (x: PointerEvent<HTMLDivElement>, move: (m: globalThis.PointerEvent) => void, done: (m: globalThis.PointerEvent) => void, lost: () => void, own = true) => {
    const canvas = x.target as HTMLCanvasElement, off = new AbortController(), on = { signal: off.signal };
    const end = () => off.abort();
    if (own) {
      took.current = true;
      x.stopPropagation();
      x.preventDefault();
      canvas.setPointerCapture(x.pointerId);
      canvas.addEventListener("lostpointercapture", () => (end(), lost()), on);
    }
    window.addEventListener("pointermove", (m) => (m.buttons & 1 ? move(m) : (end(), lost())), on);
    // A dialog opened by a key while the button was held: the gesture is let go, not made under it.
    window.addEventListener("pointerup", (m) => (end(), modalOpen() ? lost() : done(m)), on);
    window.addEventListener("blur", () => (end(), lost()), on);
    window.addEventListener("keydown", (k) => {
      if (k.key !== "Escape") return;
      k.preventDefault();
      k.stopImmediatePropagation();
      end();
      lost();
    }, { signal: off.signal, capture: true });
  };

  /** The handle of what is chosen under the pointer, as a press there takes it: `move`, a thing held to move what is chosen
   *  (with Alt it stays and copies go); `corner` or `ring`, the Size tool's; `grip`, the server shape's own, which
   *  useDrag takes. null: none, or a box is being drawn. */
  const handleAt = (x: { clientX: number; clientY: number; target: EventTarget | null; altKey: boolean }): Handle | null => {
    const l = a.latest.current, aimed = l.map && l.view && !(a.mode in DRAWN) ? l.aim(x) : null, screen = aimed && a.screenOf();
    if (!aimed || !screen || !l.map || !l.view) return null;
    const near = (s: Spot | null) => {
      const p = s && screen(s);
      return !!p && Math.hypot(p.x - x.clientX, p.y - x.clientY) <= NEAR;
    };
    // Many things moved together, by the one that is held.
    // A client portal box chosen alone is held anywhere inside it.
    const inBox = (p: Picked) => p.half === "client" && p.layer === "portals" && !!l.client.doc && a.alone && portalHeld(l.client.doc, p.row, aimed.ray);
    const held = a.mode === "move" ? grabbable(a.many, a.picks, a.alone).flatMap((p) => { const s = spotOf(p, l.layers, l.client.doc); return s && (near(s) || inBox(p)) ? [s] : []; })[0] : undefined;
    if (held) return { move: held, ray: aimed.ray };
    // The server shape chosen, where useDrag moves or resizes it. With Alt, where a drag moves it whole, it is held
    // here: what is chosen stays and a copy goes with the pointer.
    const s = a.mode === "select" ? null : l.server, shape = s && shapeOf(l.layers.find((y) => y.list === s.list)?.shapes ?? [], s.row);
    const grip = shape ? gripOf(aimed.ray, shape, l.map, aimed.pixel, l.view.editable.includes(shape.list)) : null;
    if (s && grip && x.altKey && movesWhole(grip)) return { move: { x: grip.at[0], y: grip.at[1], z: grip.at[2] }, ray: aimed.ray };
    // The Size tool on a client box or sound.
    if (sizing && handles && doc) {
      const corner = handles.corners.find((c) => near(c.spot)), ring = handles.ring;
      if (corner) return { corner };
      if (ring && Array.from({ length: 48 }, (_, k) => (k / 48) * 2 * Math.PI).some((t) => near({ x: ring.center.x + Math.sin(t) * ring.radius * HEARD, y: ring.center.y, z: ring.center.z + Math.cos(t) * ring.radius * HEARD }))) return { ring };
    }
    return grip ? { grip: true } : null;
  };

  const onPointerDownCapture = (x: PointerEvent<HTMLDivElement>) => {
    const l = a.latest.current;
    took.current = false;
    if (x.button !== 0 || !(x.target instanceof HTMLCanvasElement) || !l.map || !l.view) return;
    a.pointer.current = { clientX: x.clientX, clientY: x.clientY, target: x.target };
    const aimed = l.aim(x), screen = a.screenOf();
    if (!aimed || !screen) return;

    // The pivot tool: the handles stand where the ground is clicked.
    if (a.mode === "pivot") {
      const at = groundUnder(aimed, l.map);
      took.current = true;
      x.stopPropagation();
      x.preventDefault();
      return at ? a.setPivot(at) : l.say("Click on the ground where the pivot is to stand.");
    }
    // A new area, sound zone or named box: a box on the ground.
    if (a.mode in DRAWN) {
      const start = groundUnder(aimed, l.map);
      if (!start) return;
      const list = DRAWN[a.mode as keyof typeof DRAWN];
      let last: ReturnType<typeof groundBox> = null;
      const move = (m: globalThis.PointerEvent) => {
        const now = l.aim(m);
        if (!now) return; // over a view that only shows the map: the box stays as it was, like every other drag
        const to = onLevel(now.ray, start.y);
        last = to && groundBox(start, { x: to[0], z: to[1] }, l.view?.size ?? 0);
        setBox(last && { ...last, y: start.y });
      };
      return follow(x, move, () => (setBox(null), last ? a.drawn(last, list) : l.say("Draw the area with the left button held: it is too small.")), () => setBox(null));
    }

    const at = handleAt(x);
    if (at && "move" in at) {
      // With Alt what is held stays, and copies go by the step (useMapTools `copyAll`).
      const held = at.move, copies = x.altKey;
      let step: { x: number; z: number } | null = null;
      const from = onLevel(at.ray, held.y);
      if (!from) return;
      const move = (m: globalThis.PointerEvent) => {
        const now = l.aim(m), to = now && onLevel(now.ray, held.y);
        if (!to) return;
        step = { x: Math.round(to[0] - from[0]), z: Math.round(to[1] - from[1]) };
        setBy(step);
      };
      return follow(x, move, () => (setBy(null), step && (copies ? a.copyAll(step.x, step.z) : a.moveAll(step.x, step.z))), () => setBy(null));
    }
    if (at && "corner" in at && sizing) return sizeCorner(x, sizing, at.corner);
    if (at && "ring" in at && sizing) return sizeRing(x, sizing, at.ring);

    // A box drawn over empty ground selects what is in it. With the Select tool it may begin on a client place too (its
    // model covers ground, and it has no handles then); a press that does not move stays the click that picks it.
    const on = a.pickUnder(x);
    if (on && (a.mode !== "select" || on.half === "server")) return;
    const down = { x: x.clientX, y: x.clientY };
    let shown: Rect | null = null;
    const line = [down], round = a.marquee === "lasso";
    const clear = () => (setRect(null), setLasso(null));
    const move = (m: globalThis.PointerEvent) => {
      if (l.busy()) return (shown = null), clear();
      if (!shown && Math.hypot(m.clientX - down.x, m.clientY - down.y) <= STILL) return;
      shown = rectOf(down, { x: m.clientX, y: m.clientY });
      took.current = true; // a line drawn round things may end where it began: the click after it is no pick
      if (!round) return setRect(shown);
      const last = line.at(-1)!;
      if (Math.hypot(m.clientX - last.x, m.clientY - last.y) >= LASSO_STEP) line.push({ x: m.clientX, y: m.clientY });
      setLasso([...line]);
    };
    const done = (m: globalThis.PointerEvent) => {
      clear();
      const now = a.screenOf();
      if (!shown || !now || l.busy()) return;
      // A rectangle takes what its box on the screen meets; a line drawn round them, the things whose place is inside it.
      const all = { server: l.layers, client: a.clientShown() };
      const found = round ? inLasso(line, now, all) : inRectByBounds(shown, now, all, l.corners);
      // With Ctrl or Shift they are added to what is chosen: the many, else the one selected.
      const got = a.taken(m.ctrlKey || m.shiftKey ? [...a.picks, ...found.filter((f) => !a.picks.some((p) => samePick(p, f)))] : found);
      l.announce(`${got.length} thing${got.length === 1 ? "" : "s"} chosen`);
    };
    follow(x, move, done, clear, false);
  };

  /** A corner of a client box dragged on the ground at the box's height. */
  const sizeCorner = (x: PointerEvent<HTMLDivElement>, s: MapSel, corner: { at: [0 | 1, 0 | 1] }) => {
    const l = a.latest.current, b = doc && objectBox(doc, s);
    if (!b) return;
    let min = { x: b.minimum.x, z: b.minimum.z }, max = { x: b.maximum.x, z: b.maximum.z };
    const move = (m: globalThis.PointerEvent) => {
      const now = l.aim(m), to = now && onLevel(now.ray, b.minimum.y);
      if (!to) return;
      const sized = cornerTo(b, corner.at, { x: to[0], z: to[1] });
      ({ min, max } = sized);
      setDragged([sized.spot]);
    };
    const done = () => {
      setDragged(null);
      const op = resizedBox(s.layer, s.row, b, min, max);
      if (op) void l.client.edit((d) => (checkDraft(d, l.client.read), { ...d, base: d.base ?? l.client.read, ops: [...d.ops, op] }), "The box was not resized: ");
    };
    follow(x, move, done, () => setDragged(null));
  };

  /** A sound's ring dragged: the radius it is heard within. */
  const sizeRing = (x: PointerEvent<HTMLDivElement>, s: MapSel, ring: { center: V3; radius: number }) => {
    const l = a.latest.current;
    let radius = ring.radius;
    const move = (m: globalThis.PointerEvent) => {
      const now = l.aim(m), to = now && onLevel(now.ray, ring.center.y);
      if (!to) return;
      radius = Math.hypot(to[0] - ring.center.x, to[1] - ring.center.z) / HEARD;
      setDragged([{ x: to[0], y: ring.center.y, z: to[1] }]);
    };
    const done = () => {
      setDragged(null);
      const op = radiusSet(s.row, ring.radius, radius);
      if (op) void l.client.edit((d) => (checkDraft(d, l.client.read), { ...d, base: d.base ?? l.client.read, ops: [...d.ops, op] }), "The sound's radius was not set: ");
    };
    follow(x, move, done, () => setDragged(null));
  };

  /** Whether a press at `x` is a handle's of what is chosen, not the camera's or a pick. */
  const holds = (x: { clientX: number; clientY: number; target: EventTarget | null; altKey: boolean }) => {
    a.pointer.current = { clientX: x.clientX, clientY: x.clientY, target: x.target }; // the screen is measured on its canvas
    return handleAt(x) !== null;
  };

  return { onPointerDownCapture, holds, rect, lasso, by, box, corners, took: () => took.current };
}
