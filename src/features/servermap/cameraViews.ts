// The edited view's camera, what can be said of it without a picture: its six views from an axis, how large an
// orthographic picture is, where an orbit leaves the camera, and the words the page says of it.

import * as THREE from "three";

export type Projection = "perspective" | "orthographic";
export type ViewName = "top" | "bottom" | "front" | "back" | "left" | "right";

/** How the edited view is seen and moved in. `view`: the axis an orthographic picture looks along, null when it was
 *  turned off it. `half`: half the height of the orthographic picture, in steps. `speed`: the fly keys', 1 as first. */
export interface Lens { projection: Projection; view: ViewName | null; half: number; walk: boolean; speed: number }

/** Each view's turn, in radians: how far down it looks and how far round to the left. North (the game's +z) is up in
 *  Top; Front is seen from the south, as a map is first shown; Right from the east (the game's +x), Left from the west. */
export const VIEW_TURNS: Record<ViewName, { down: number; round: number }> = {
  top: { down: Math.PI / 2, round: 0 },
  bottom: { down: -Math.PI / 2, round: 0 },
  front: { down: 0, round: 0 },
  back: { down: 0, round: Math.PI },
  right: { down: 0, round: Math.PI / 2 },
  left: { down: 0, round: -Math.PI / 2 },
};
export const VIEW_NAMES: readonly ViewName[] = ["top", "bottom", "front", "back", "left", "right"];
export const VIEW_WORDS: Record<ViewName, string> = { top: "Top", bottom: "Bottom", front: "Front", back: "Back", left: "Left", right: "Right" };

/** As near as a turn has to be to a view's to be that view. */
const SAME_TURN = 1e-3;
const turnApart = (a: number, b: number) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
/** The view a camera turned so looks along; null for any other turn. */
export function viewOf(down: number, round: number): ViewName | null {
  return VIEW_NAMES.find((v) => turnApart(down, VIEW_TURNS[v].down) < SAME_TURN && turnApart(round, VIEW_TURNS[v].round) < SAME_TURN) ?? null;
}

const tanHalf = (fov: number) => Math.tan(THREE.MathUtils.degToRad(fov / 2));
/** Half the height of the orthographic picture that shows what a perspective one of `fov` degrees shows `away` ahead. */
export const halfAt = (away: number, fov: number) => away * tanHalf(fov);
/** How far ahead a perspective picture of `fov` degrees shows as much as an orthographic one this high. */
export const awayAt = (half: number, fov: number) => half / tanHalf(fov);

/** Where a camera at `position` stands once it turned from `was` to `now` about `pivot`: as far from it, and looking at
 *  it from the new side. */
export function orbited(position: THREE.Vector3, pivot: THREE.Vector3, was: THREE.Quaternion, now: THREE.Quaternion): THREE.Vector3 {
  const turn = now.clone().multiply(was.clone().invert());
  return position.clone().sub(pivot).applyQuaternion(turn).add(pivot);
}

/** The fly keys' speed: its least and most, and what one step of "faster" multiplies it by. */
export const SPEED = { least: 0.05, most: 20, step: 1.25 } as const;
export const speedWithin = (speed: number) => THREE.MathUtils.clamp(Number.isFinite(speed) ? speed : 1, SPEED.least, SPEED.most);
/** "1×", "0.64×", "2.4×". */
export const speedWords = (speed: number) => `${Number(speed.toPrecision(2))}×`;

/** What the status bar says of the view. */
export function lensWords(l: Pick<Lens, "projection" | "view" | "walk">): string {
  if (l.walk) return "Walking";
  if (l.projection === "perspective") return "Perspective";
  return l.view ? `${VIEW_WORDS[l.view]} (orthographic)` : "Orthographic";
}
