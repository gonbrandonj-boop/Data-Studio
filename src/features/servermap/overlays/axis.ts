// The axis widget without a picture: the six ends of the game's axes, where a camera's turn puts each in the picture,
// and the view a click on one jumps to.

import * as THREE from "three";
import { VIEW_WORDS, type ViewName } from "../cameraViews.ts";

export type AxisName = "x" | "y" | "z";
/** One end of an axis. `way`: where it points in three.js's space. `view`: the view seen from it. `from`: where that is. */
export interface AxisEnd { axis: AxisName; plus: boolean; way: readonly [number, number, number]; view: ViewName; from: string }

/** The game's axes: X east, Y up, Z north, which is three.js's -z. A click on an end looks at the map from that end:
 *  from above is Top; from the east (+X) Right; Front is seen from the south (-Z), so the north end gives Back
 *  (cameraViews.ts `VIEW_TURNS`; the test holds the two together). The plus ends first: the keyboard reaches them first. */
export const AXIS_ENDS: readonly AxisEnd[] = [
  { axis: "x", plus: true, way: [1, 0, 0], view: "right", from: "the east" },
  { axis: "y", plus: true, way: [0, 1, 0], view: "top", from: "above" },
  { axis: "z", plus: true, way: [0, 0, -1], view: "back", from: "the north" },
  { axis: "x", plus: false, way: [-1, 0, 0], view: "left", from: "the west" },
  { axis: "y", plus: false, way: [0, -1, 0], view: "bottom", from: "below" },
  { axis: "z", plus: false, way: [0, 0, 1], view: "front", from: "the south" },
];

/** An end in the picture: `x` to the right and `y` down, as a page counts, each -1 to 1 from the widget's middle.
 *  `toward`: 1 when it points straight at the viewer, -1 straight away. */
export interface DrawnEnd { x: number; y: number; toward: number }

/** Where a camera turned by `turn` sees each of `AXIS_ENDS`, in their order. Only the turn counts, so the same holds in
 *  a perspective and in an orthographic picture. */
export function axisEnds(turn: THREE.Quaternion): DrawnEnd[] {
  const back = turn.clone().invert(), v = new THREE.Vector3();
  return AXIS_ENDS.map(({ way }) => {
    v.set(...way).applyQuaternion(back); // in the camera's own space: x right, y up, z at the viewer
    return { x: v.x, y: 0 - v.y, toward: v.z };
  });
}

/** How strongly an end that points away is drawn at the least. */
const DIM = 0.45;
/** How strongly an end is drawn: in full while it points at the viewer, dimmer the further it points away. */
export const endStrength = (toward: number): number => 1 + Math.min(0, Math.max(-1, toward)) * (1 - DIM);

/** An end's name, as the View menu names its view: "Top view". */
export const endName = (end: AxisEnd): string => `${VIEW_WORDS[end.view]} view`;
/** Its tooltip: "Top view: from above (+Y)". */
export const endTitle = (end: AxisEnd): string => `${endName(end)}: from ${end.from} (${end.plus ? "+" : "-"}${end.axis.toUpperCase()})`;

/** Why an end does nothing while the game's own picture shows (MapStage's `setView` takes no view then). */
export const NOT_IN_GAME = "The game's own picture is a perspective one: choose the studio's picture for this view";
