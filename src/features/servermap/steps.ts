// How the mouse's and the keyboard's gestures on a server map's 3D page become numbers of its rows. Pure, but for the
// step keys in force (lib/keyBindings.ts).

import { matches, type CommandId } from "../../lib/keyBindings.ts";

export type V3 = [number, number, number];
/** Ctrl turns by whole steps of this: 15 degrees. */
export const TURN_STEP = Math.PI / 12;
/** End looks for a floor from this far over the thing's place, in steps: one standing on it finds it. */
const REACH = 1;
/** Shift's arrow step. */
const FAR = 10;

const ARROWS: [CommandId, right: number, forward: number][] = [["stepForward", 0, 1], ["stepBack", 0, -1], ["stepRight", 1, 0], ["stepLeft", -1, 0]];
/** A step key's way, right and forward (the arrows, unless the user changed them; `code`: the key's place). undefined for
 *  another key. */
export function arrowWay(code: string): [right: number, forward: number] | undefined {
  const way = ARROWS.find(([id]) => matches({ code }, id));
  return way && [way[1], way[2]];
}
const QUARTER = Math.PI / 2;
/** A step key's step in the game's x and z, along the camera's nearest quarter (`yaw`, its rotation about y): one step,
 *  with Shift ten. null for another key. */
export function arrowStep(code: string, shift: boolean, yaw: number): [x: number, z: number] | null {
  const way = arrowWay(code);
  if (!way) return null;
  const turn = Math.round(yaw / QUARTER) * QUARTER, sin = Math.round(Math.sin(turn)), cos = Math.round(Math.cos(turn)), by = shift ? FAR : 1;
  return [by * (way[0] * cos - way[1] * sin) + 0, by * (way[0] * sin + way[1] * cos) + 0];
}

/** An NPC's angle after a turn of `turn` about three.js's +y, in whole TURN_STEPs with `snap`: it faces (sin a, cos a) the
 *  other way round, so the angle goes down by the turn. */
export const npcTurned = (angle: number, turn: number, snap: boolean) => angle - (snap ? Math.round(turn / TURN_STEP) * TURN_STEP : turn);

/** The floor under a mark, for End: looked for from REACH over it. */
export const floorAt = (at: V3, floor: (x: number, z: number, below: number) => number | null) => floor(at[0], at[2], at[1] + REACH);
