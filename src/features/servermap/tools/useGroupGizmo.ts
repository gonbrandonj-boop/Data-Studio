// The handles of many things chosen on a server map's 3D page, or of a pivot set by hand: the same arrows, squares and
// rings as one place has (legacy/gizmo3d.ts), standing at the pivot along the world's directions. A drag is shown while
// it runs (`preview`) and is one change of everything chosen when the button goes up (`apply`); Escape, a lost pointer
// or a lost focus end it with nothing written.

import { useCallback, useEffect, useMemo, useRef, type PointerEvent, type RefObject } from "react";
import type { V3 } from "../../world/mapModel";
import type { Change } from "../../legacy/move3d";
import { dragOf, gripAt, type Grip, type Shown } from "../../legacy/gizmo3d";
import { drawHandles } from "../../legacy/gizmoDraw";
import { WORLD } from "../../legacy/turn3d";
import { viewOf } from "../../legacy/useMove3D";
import { handleSize } from "../../legacy/viewFrom";
import { still } from "../../gameview/gameView";
import type { StageHandle } from "../MapStage";

interface GroupGizmoArgs {
  stage: RefObject<StageHandle | null>;
  /** Where the handles stand; null: there are none. */
  pivot: V3 | null;
  /** The handles shown: the Move tool's, or the Rotate tool's. */
  tool: "move" | "turn" | null;
  /** `c` as Ctrl or the Snap switch ends it: on the grid and the angle step. */
  snapped: (c: Change, ctrl: boolean) => Change;
  /** What the drag would do, while it runs; null once it ends. */
  preview: (c: Change | null) => void;
  /** The drag let go: `copies` when it began with Alt on a handle that moves. */
  apply: (c: Change, copies: boolean) => void;
}

export function useGroupGizmo({ stage, pivot, tool, snapped, preview, apply }: GroupGizmoArgs) {
  const shown = useMemo<Shown>(() => ({ move: tool === "move", turn: tool === "turn" }), [tool]);
  const size = useRef(0), drawn = useRef<ReturnType<typeof drawHandles> | null>(null), took = useRef(false), dragging = useRef(false);
  const calls = useRef({ snapped, preview, apply });
  calls.current = { snapped, preview, apply };
  const at = pivot && tool ? pivot : null, x = at?.x, y = at?.y, z = at?.z;

  useEffect(() => {
    const s = stage.current;
    if (!s || x === undefined || y === undefined || z === undefined) return;
    const h = drawHandles({ x, y, z }, WORLD, shown);
    h.at.scale.setScalar(size.current || 1);
    s.scene.add(h.root);
    drawn.current = h;
    s.draw();
    return () => {
      s.scene.remove(h.root);
      h.dispose();
      if (drawn.current === h) drawn.current = null;
      s.draw();
    };
  }, [stage, x, y, z, shown]);

  /** After each picture: the handles keep their size on the screen (as a place's own do, useMove3D `follow`). */
  const follow = useCallback(
    (camera: V3, far?: number | null) => {
      const h = drawn.current;
      if (!h) return;
      const next = handleSize(camera, h.at.position, far);
      if (Math.abs(next - size.current) <= 0.005 * next) return;
      size.current = next;
      h.at.scale.setScalar(next);
      stage.current?.draw();
    },
    [stage],
  );

  const gripUnder = (e: { clientX: number; clientY: number; target: EventTarget | null }): { grip: Grip; v: NonNullable<ReturnType<typeof viewOf>> } | null => {
    const v = at && e.target instanceof HTMLCanvasElement ? viewOf(stage, e.target) : null;
    const grip = v && at ? gripAt({ x: e.clientX, y: e.clientY }, at, size.current || 1, WORLD, shown, v.screen) : null;
    return v && grip ? { grip, v } : null;
  };

  /** A press on a handle: the drag is this hook's (true), and no other gesture or pick takes it. */
  const onPointerDownCapture = (e: PointerEvent<HTMLDivElement>): boolean => {
    took.current = false;
    const under = e.button === 0 ? gripUnder(e) : null;
    if (!under || !at) return false;
    const { grip, v } = under, box = e.currentTarget, from = v.ray(e.clientX, e.clientY), down = { x: e.clientX, y: e.clientY }, pivotAt = at;
    const copies = e.altKey && !grip.startsWith("r");
    e.stopPropagation();
    e.preventDefault();
    box.focus({ preventScroll: true });
    box.setPointerCapture(e.pointerId);
    took.current = dragging.current = true;
    let change: Change | null = null;
    const off = new AbortController(), on = { signal: off.signal };
    const end = (keep: boolean) => {
      off.abort();
      dragging.current = false;
      if (box.hasPointerCapture(e.pointerId)) box.releasePointerCapture(e.pointerId);
      calls.current.preview(null);
      if (keep && change) calls.current.apply(change, copies);
    };
    box.addEventListener("pointermove", (m: globalThis.PointerEvent) => {
      if (!change && still(down, m)) return;
      const d = dragOf(grip, { from, to: v.ray(m.clientX, m.clientY), down, now: { x: m.clientX, y: m.clientY } }, pivotAt, WORLD, v.view, v.screen, size.current || 1);
      change = d ? calls.current.snapped(d, m.ctrlKey) : change;
      calls.current.preview(change);
    }, on);
    box.addEventListener("pointerup", () => end(true), on);
    box.addEventListener("lostpointercapture", () => end(false), on);
    window.addEventListener("keydown", (k) => k.key === "Escape" && (k.preventDefault(), k.stopImmediatePropagation(), end(false)), { signal: off.signal, capture: true });
    window.addEventListener("blur", () => end(false), on);
    return true;
  };

  return {
    onPointerDownCapture,
    follow,
    /** Whether a handle is under the pointer: a press there is the handle's, with Alt too. */
    holds: (e: { clientX: number; clientY: number; target: EventTarget | null }) => gripUnder(e) !== null,
    /** The last press was on a handle: the click after it is no pick. */
    took: () => took.current,
    dragging: () => dragging.current,
  };
}
