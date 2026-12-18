// The pointer's gestures of the tool row (useMapTools.ts): a box drawn on the screen selects what lies in it; with the
// Move tool, a drag of one of many chosen things moves them all; with an area, sound zone or named box tool, a box drawn on the
// ground is the new area; with the Size tool, a client box's corner or a sound's ring is dragged. Nothing is written
// before the button goes up; Escape, a lost pointer or a lost focus end the gesture with nothing written.

import { useMemo, useRef, useState, type MutableRefObject, type PointerEvent } from "react";
import { STILL } from "../../gameview/gameView";
import type { MapSel, V3 } from "../../world/mapModel";
import { objectBox } from "../../world/mapModel";
import { onLevel } from "../shapes";
import { groundBox } from "./serverRows";
import { radiusSet, resizedBox, BOX_LISTS } from "./clientRows";
import { inRect, rectOf, samePick, spotOf, type Picked, type Rect, type Spot } from "./picked";
import type { Mode, ToolArgs } from "./useMapTools";

/** The lists a box drawn on the ground adds a row to, by the tool: the server's areas, the client's sound zones and
 *  named boxes. */
export const DRAWN = { area: "monster_areas", respawn: "respawn_areas", soundZone: "soundZones", namedBox: "areas" } as const;
export type Drawn = (typeof DRAWN)[keyof typeof DRAWN];
import { groundUnder } from "./groundHit";

/** How near a thing's place the pointer has to be to hold it, in pixels. */
const NEAR = 14;
/** How many times its radius a sound is heard within (marks3d.ts). */
const HEARD = 20;

interface GestureArgs {
  latest: MutableRefObject<ToolArgs>;
  mode: Mode;
  picks: Picked[];
  many: Picked[];
  setMany: (p: Picked[]) => void;
  pointer: MutableRefObject<{ clientX: number; clientY: number; target: EventTarget | null } | null>;
  screenOf: () => ((s: Spot) => { x: number; y: number } | null) | null;
  pickUnder: (x: { clientX: number; clientY: number; target: EventTarget | null }) => Picked | null;
  clientShown: () => { doc: NonNullable<ToolArgs["client"]["doc"]>; layers: ToolArgs["client"]["layers"] } | null;
  moveAll: (dx: number, dz: number) => void;
  drawn: (box: { x0: number; z0: number; x1: number; z1: number }, list: Drawn) => void;
}

/** A client row the Size tool resizes: its corners (all four when it is not turned, else the far one), or a sound's ring. */
function sizeOf(doc: NonNullable<ToolArgs["client"]["doc"]>, s: MapSel): { corners: { spot: Spot; at: [0 | 1, 0 | 1] }[]; ring: { center: V3; radius: number } | null } | null {
  if (s.layer === "sounds") {
    const sound = doc.sounds[s.row];
    return sound ? { corners: [], ring: { center: sound.center, radius: sound.radius } } : null;
  }
  const b = BOX_LISTS[s.layer] ? objectBox(doc, s) : null;
  if (!b) return null;
  const a = b.angle || 0, c = Math.cos(a), n = Math.sin(a), ex = b.maximum.x - b.minimum.x, ez = b.maximum.z - b.minimum.z;
  const world = (lx: number, lz: number): Spot => ({ x: b.minimum.x + lx * c + lz * n, y: b.minimum.y, z: b.minimum.z - lx * n + lz * c });
  const all: [0 | 1, 0 | 1][] = a ? [[1, 1]] : [[0, 0], [1, 0], [1, 1], [0, 1]];
  return { corners: all.map((at) => ({ spot: world(at[0] * ex, at[1] * ez), at })), ring: null };
}

export function useGestures(a: GestureArgs) {
  const [rect, setRect] = useState<Rect | null>(null);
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
    window.addEventListener("pointerup", (m) => (end(), done(m)), on);
    window.addEventListener("blur", () => (end(), lost()), on);
    window.addEventListener("keydown", (k) => {
      if (k.key !== "Escape") return;
      k.preventDefault();
      k.stopImmediatePropagation();
      end();
      lost();
    }, { signal: off.signal, capture: true });
  };

  const onPointerDownCapture = (x: PointerEvent<HTMLDivElement>) => {
    const l = a.latest.current;
    took.current = false;
    if (x.button !== 0 || !(x.target instanceof HTMLCanvasElement) || !l.map || !l.view) return;
    a.pointer.current = { clientX: x.clientX, clientY: x.clientY, target: x.target };
    const aimed = l.aim(x), screen = a.screenOf();
    if (!aimed || !screen) return;
    const near = (s: Spot | null) => {
      const p = s && screen(s);
      return !!p && Math.hypot(p.x - x.clientX, p.y - x.clientY) <= NEAR;
    };

    // A new area, sound zone or named box: a box on the ground.
    if (a.mode in DRAWN) {
      const start = groundUnder(aimed, l.map);
      if (!start) return;
      const list = DRAWN[a.mode as keyof typeof DRAWN];
      let last: ReturnType<typeof groundBox> = null;
      const move = (m: globalThis.PointerEvent) => {
        const now = l.aim(m), to = now && onLevel(now.ray, start.y);
        last = to && groundBox(start, { x: to[0], z: to[1] }, l.view?.size ?? 0);
        setBox(last && { ...last, y: start.y });
      };
      return follow(x, move, () => (setBox(null), last ? a.drawn(last, list) : l.say("Draw the area with the left button held: it is too small.")), () => setBox(null));
    }

    // Many things moved together, by the one that is held.
    const held = a.mode === "move" && a.many.length > 1 ? a.many.map((p) => spotOf(p, l.layers, l.client.doc)).find(near) : undefined;
    if (held) {
      let step: { x: number; z: number } | null = null;
      const from = onLevel(aimed.ray, held.y);
      if (!from) return;
      const move = (m: globalThis.PointerEvent) => {
        const now = l.aim(m), to = now && onLevel(now.ray, held.y);
        if (!to) return;
        step = { x: Math.round(to[0] - from[0]), z: Math.round(to[1] - from[1]) };
        setBy(step);
      };
      return follow(x, move, () => (setBy(null), step && a.moveAll(step.x, step.z)), () => setBy(null));
    }

    // The Size tool on a client box or sound.
    if (sizing && handles && doc) {
      const corner = handles.corners.find((c) => near(c.spot));
      const ring = handles.ring;
      const onRing = ring && Array.from({ length: 48 }, (_, k) => (k / 48) * 2 * Math.PI).some((t) => near({ x: ring.center.x + Math.sin(t) * ring.radius * HEARD, y: ring.center.y, z: ring.center.z + Math.cos(t) * ring.radius * HEARD }));
      if (corner) return sizeCorner(x, sizing, corner);
      if (ring && onRing) return sizeRing(x, sizing, ring);
    }

    // A box drawn over empty ground selects what is in it.
    if (a.pickUnder(x)) return;
    const down = { x: x.clientX, y: x.clientY };
    let shown: Rect | null = null;
    const move = (m: globalThis.PointerEvent) => {
      if (l.busy()) return (shown = null), setRect(null);
      if (!shown && Math.hypot(m.clientX - down.x, m.clientY - down.y) <= STILL) return;
      shown = rectOf(down, { x: m.clientX, y: m.clientY });
      setRect(shown);
    };
    const done = (m: globalThis.PointerEvent) => {
      setRect(null);
      const now = a.screenOf();
      if (!shown || !now || l.busy()) return;
      const found = inRect(shown, now, l.layers, a.clientShown());
      a.setMany(m.ctrlKey || m.shiftKey ? [...a.many, ...found.filter((f) => !a.many.some((p) => samePick(p, f)))] : found);
      l.announce(`${found.length} thing${found.length === 1 ? "" : "s"} selected`);
    };
    follow(x, move, done, () => setRect(null), false);
  };

  /** A corner of a client box dragged on the ground at the box's height. */
  const sizeCorner = (x: PointerEvent<HTMLDivElement>, s: MapSel, corner: { at: [0 | 1, 0 | 1] }) => {
    const l = a.latest.current, b = doc && objectBox(doc, s);
    if (!b) return;
    const angle = b.angle || 0, c = Math.cos(angle), n = Math.sin(angle);
    let min = { x: b.minimum.x, z: b.minimum.z }, max = { x: b.maximum.x, z: b.maximum.z };
    const move = (m: globalThis.PointerEvent) => {
      const now = l.aim(m), to = now && onLevel(now.ray, b.minimum.y);
      if (!to) return;
      if (angle) {
        // The far corner of a turned box: its size in the box's own frame.
        const dx = to[0] - b.minimum.x, dz = to[1] - b.minimum.z;
        max = { x: b.minimum.x + dx * c - dz * n, z: b.minimum.z + dx * n + dz * c };
      } else {
        min = { x: corner.at[0] ? b.minimum.x : to[0], z: corner.at[1] ? b.minimum.z : to[1] };
        max = { x: corner.at[0] ? to[0] : b.maximum.x, z: corner.at[1] ? to[1] : b.maximum.z };
      }
      setDragged([{ x: angle ? to[0] : corner.at[0] ? max.x : min.x, y: b.minimum.y, z: angle ? to[1] : corner.at[1] ? max.z : min.z }]);
    };
    const done = () => {
      setDragged(null);
      const op = resizedBox(s.layer, s.row, b, min, max);
      if (op) void l.client.edit((d) => ({ ...d, base: d.base ?? l.client.read, ops: [...d.ops, op] }), "The box was not resized: ");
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
      if (op) void l.client.edit((d) => ({ ...d, base: d.base ?? l.client.read, ops: [...d.ops, op] }), "The sound's radius was not set: ");
    };
    follow(x, move, done, () => setDragged(null));
  };

  return { onPointerDownCapture, rect, by, box, corners, took: () => took.current };
}
