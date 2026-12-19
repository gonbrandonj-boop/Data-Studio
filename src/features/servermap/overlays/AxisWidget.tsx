// The axis widget in the top right corner of the edited view: where the game's X (east), Y (up) and Z (north) point in
// the picture right now, read after every picture. Each end is a button that jumps to the view seen from it. Drawn on
// the page, over the canvas, not into it.

import { useEffect, useState, type RefObject, type SyntheticEvent } from "react";
import * as THREE from "three";
import type { StageHandle } from "../MapStage";
import { AXIS_ENDS, axisEnds, endName, endStrength, endTitle, NOT_IN_GAME, type AxisName } from "./axis.ts";

/** In CSS pixels: the widget's side, how far it stays from the view's edges, an end's width, and how far from the
 *  middle an end is. */
const SIZE = 72, MARGIN = 8, END = 18, ARM = 26;
/** Red, green and blue for X, Y and Z, as the move handles (three.js's TransformControls) colour them, lighter to read on
 *  the map; the letters are dark on them. */
const COLOURS: Record<AxisName, string> = { x: "#ff6b6b", y: "#8fd14f", z: "#5aa9ff" };
const INK = "#101014";
/** The ends are stacked by how near they point, in this many layers. */
const LAYERS = 10;

/** What the widget shows of the stage: the camera's turn, where the edited view's right edge is, and whether the
 *  game's own picture shows. */
interface Seen { turn: THREE.Quaternion; right: number; game: boolean }

const stop = (x: SyntheticEvent) => x.stopPropagation();

/** `on`: the switch is on and the stage has its map (as useLens's). `top`: how far under the view's top edge it is, in
 *  CSS pixels, for a page that has something else in that corner. Lay it in the box the stage's canvas fills. */
export default function AxisWidget({ handle, on, top = MARGIN }: { handle: RefObject<StageHandle | null>; on: boolean; top?: number }) {
  const [seen, setSeen] = useState<Seen | null>(null);
  useEffect(() => {
    const stage = handle.current;
    if (!on || !stage) return setSeen(null);
    const read = () => {
      const turn = stage.eye.quaternion, right = stage.mainView.x + stage.mainView.z, game = stage.mode === "game";
      setSeen((was) => (was && was.turn.equals(turn) && was.right === right && was.game === game ? was : { turn: turn.clone(), right, game }));
    };
    read();
    return stage.watch(read);
  }, [handle, on]);
  if (!seen) return null;

  const ends = axisEnds(seen.turn), middle = SIZE / 2, why = seen.game ? NOT_IN_GAME : null;
  const at = (i: number) => ({ x: middle + ends[i]!.x * ARM, y: middle + ends[i]!.y * ARM });
  // The arms of the plus ends, the furthest first: a nearer one is drawn over it.
  const arms = AXIS_ENDS.map((_, i) => i).filter((i) => AXIS_ENDS[i]!.plus).sort((a, b) => ends[a]!.toward - ends[b]!.toward);
  return (
    <div
      role="group" aria-label="The axes of the view"
      // The edited view begins at the top of the canvas in every split (splitViews.ts), so only its right edge is read.
      // `isolate`: the ends' layers stay among themselves.
      className={`absolute isolate rounded-full bg-bg-0/50 select-none ${why ? "opacity-60" : ""}`}
      style={{ left: seen.right - SIZE - MARGIN, top, width: SIZE, height: SIZE }}
      // The page under it picks and drags on the map; a click here is no click on the map.
      onPointerDown={stop} onClick={stop}
      // A click leaves the keys with the map, so the fly keys go on; Tab still reaches the ends.
      onMouseDown={(x) => x.preventDefault()}
      // Enter and Space press the end that has the focus; the page's own keys are not asked about them.
      onKeyDown={(x) => (x.key === "Enter" || x.key === " ") && x.stopPropagation()}
    >
      <svg aria-hidden="true" viewBox={`0 0 ${SIZE} ${SIZE}`} className="pointer-events-none absolute inset-0 size-full">
        {arms.map((i) => <line key={i} x1={middle} y1={middle} x2={at(i).x} y2={at(i).y} stroke={COLOURS[AXIS_ENDS[i]!.axis]} strokeWidth={2} strokeLinecap="round" opacity={endStrength(ends[i]!.toward)} />)}
      </svg>
      {AXIS_ENDS.map((end, i) => {
        const { x, y } = at(i), colour = COLOURS[end.axis], toward = ends[i]!.toward;
        return (
          <button
            key={i} type="button" aria-label={endName(end)} title={why ?? endTitle(end)} aria-disabled={why ? true : undefined}
            className="absolute flex items-center justify-center rounded-full border-2 text-xs leading-none font-bold"
            // A plus end is filled and has its letter; a minus end is a ring. The nearer end lies over the further one.
            style={{ left: x - END / 2, top: y - END / 2, width: END, height: END, zIndex: 1 + Math.round((toward + 1) * LAYERS), opacity: endStrength(toward), borderColor: colour, background: end.plus ? colour : "var(--color-bg-0)", color: INK }}
            onClick={() => handle.current?.setView(end.view)}
          >
            {end.plus && end.axis.toUpperCase()}
          </button>
        );
      })}
    </div>
  );
}
