// The guides of a mesh's view (LegacyModel.tsx): the ground grid under the mesh, where the camera stands for a
// named look, and what the mesh counts. Pure: no three.js here.

/** The ground grid's cells: this many across. */
export const GRID_CELLS = 20;

/** A cell's side for a mesh `size` long: 1, 2 or 5 times a power of ten, the smallest that makes the grid at least
 *  twice the mesh, so a cell is a round number of the file's units whatever the mesh's size. */
export function gridCell(size: number): number {
  const want = (Math.max(size, Number.MIN_VALUE) * 2) / GRID_CELLS;
  const ten = 10 ** Math.floor(Math.log10(want));
  return ([1, 2, 5, 10].find((m) => m * ten >= want * (1 - 1e-9)) ?? 10) * ten;
}

/** A place the camera is put: the whole mesh from a corner, or along one of the file's own axes. They are named by
 *  axis and not "front" or "side": which way an item faces in the game is not read from its file. */
export type Look = "fit" | "x" | "y" | "z";
export const LOOKS: { id: Look; label: string; title: string }[] = [
  { id: "fit", label: "Fit", title: "The whole mesh, from a corner" },
  { id: "x", label: "X", title: "Along the file's X axis (red)" },
  { id: "y", label: "Y", title: "Along the file's Y axis (green), from above" },
  { id: "z", label: "Z", title: "Along the file's Z axis (blue)" },
];

/** How far the camera stands from the box's centre, in mesh lengths: the corner look's own distance. */
const LOOK_DISTANCE = 1.6;
/** From above, the camera leans this much of its distance off the axis: an orbit has no bearing straight down. */
const TOP_LEAN = 0.001;

/** Where the camera stands, from the centre of a mesh `size` long. */
export function lookFrom(look: Look, size: number): [number, number, number] {
  const far = size * LOOK_DISTANCE;
  if (look === "x") return [far, 0, 0];
  if (look === "y") return [0, far, far * TOP_LEAN];
  if (look === "z") return [0, 0, far];
  return [size * 0.9, size * 0.6, size * 1.2];
}

/** What the drawn mesh counts, over its parts. */
export function countsOf(parts: { positions: { length: number }; indices: { length: number } }[]): { vertices: number; triangles: number } {
  return {
    vertices: parts.reduce((n, p) => n + p.positions.length / 3, 0),
    triangles: parts.reduce((n, p) => n + p.indices.length / 3, 0),
  };
}

/** A box's three sides in the file's units, for a line under the view; null without a box. */
export function sidesOf(bounds: [number[], number[]] | null): string | null {
  if (!bounds) return null;
  return [0, 1, 2].map((i) => +(bounds[1][i]! - bounds[0][i]!).toFixed(2)).join(" × ");
}
