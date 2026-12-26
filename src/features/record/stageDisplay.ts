// How the record view's stage draws its model (StageTools.tsx's Display list): each choice off as the stage opens,
// and only the view changes with them.
import type { ViewOptions } from "../../components/ModelViewport";

export interface StageDisplay { plain: boolean; wireframe: boolean; grid: boolean; both: boolean }

export const AS_DRAWN: StageDisplay = { plain: false, wireframe: false, grid: false, both: false };

/** The viewport's options for a display. `cull`: the model's file hides its back faces; a file that does not is drawn
 *  from both sides whatever is chosen, as the stage always drew it. */
export const optionsOf = (d: StageDisplay, cull: boolean): ViewOptions => ({ wireframe: d.wireframe, grid: d.grid, textured: !d.plain, doubleSided: !cull || d.both });

/** How near the stage's camera steps, in percent of where a fit puts it. */
export const ZOOMS = [25, 33, 50, 67, 80, 90, 100, 110, 125, 150, 200, 300, 400] as const;

/** The next step nearer (`by` 1) or further (`by` -1) from a zoom the wheel may have left anywhere; the ends stay. */
export function zoomStep(percent: number, by: 1 | -1): number {
  if (!Number.isFinite(percent)) return 100;
  if (by > 0) return ZOOMS.find((z) => z > percent) ?? ZOOMS[ZOOMS.length - 1]!;
  return [...ZOOMS].reverse().find((z) => z < percent) ?? ZOOMS[0];
}

/** What a single key does while the stage itself has the keyboard (Direction D v31's stage keys): 1 to 5 the side
 *  the model is seen from, in the order of the list, F the camera's fit, + and - a step nearer and further, 0 back to
 *  100 %, G the ground grid. Nothing with Ctrl, Alt or the Windows key, which are the studio's own. */
export type StageKey = { kind: "side"; at: number } | { kind: "fit" } | { kind: "zoom"; by: 1 | -1 } | { kind: "whole" } | { kind: "grid" };
export function stageKey(key: string, sides: number): StageKey | null {
  if (/^[1-9]$/.test(key)) return Number(key) <= sides ? { kind: "side", at: Number(key) - 1 } : null;
  switch (key.toLowerCase()) {
    case "f": return { kind: "fit" };
    case "+": case "=": return { kind: "zoom", by: 1 };
    case "-": case "_": return { kind: "zoom", by: -1 };
    case "0": return { kind: "whole" };
    case "g": return { kind: "grid" };
    default: return null;
  }
}

/** How many choices differ from what the game draws: the number beside "Display". */
export const changedOf = (d: StageDisplay): number => (Object.keys(AS_DRAWN) as (keyof StageDisplay)[]).filter((k) => d[k]).length;
