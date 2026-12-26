// Where a click of the knife lands on the mesh, and where the places of a cut being drawn lie. A place is a point
// of the mesh or a spot along one of its edges (ops.ts `KnifeAt`); the studio cuts from each to the next
// (studio-art edit/ops_cut.rs). No React, no three.js.

import { alongAxis } from "./gizmo.ts";
import type { KnifeAt } from "./ops.ts";
import { add, length, offLine, pickEdge, pickPoint, pointAt, rayAt, sub, times, toScreen, unit, type V3, type View } from "./pick.ts";
import type { Drawn, SourceMesh } from "./wire.ts";

/** A place this near an end of an edge, as a share of the edge, is the point at that end: a cut that near a point
 *  would leave a sliver of a face. */
export const AT_END = 0.02;

/** The place of the mesh under the pixel (`x`, `y`): the point drawn within `reach` pixels, else the spot on the
 *  edge drawn within them. Null: nothing of the mesh is there. `seen`: only what no face hides. `middle`: a spot on
 *  an edge is the edge's middle. */
export function knifePlace(view: View, m: SourceMesh, d: Drawn, x: number, y: number, reach: number, seen: boolean, middle = false): KnifeAt | null {
  const p = pickPoint(view, m, d, x, y, reach, seen);
  if (p !== null) return { on: "point", point: m.pointIds[p]! };
  const e = pickEdge(view, m, d, x, y, reach, seen);
  if (e === null) return null;
  const [i, j] = [d.edges[e * 2]!, d.edges[e * 2 + 1]!];
  const edge: [number, number] = [m.pointIds[i]!, m.pointIds[j]!];
  if (middle) return { on: "edge", edge, t: 0.5 };
  const [from, to] = [pointAt(m, i), pointAt(m, j)];
  const [a, b] = [toScreen(view, from), toScreen(view, to)];
  if (!a || !b) return null;
  // The spot on the edge itself that is drawn under the pointer: halfway on the screen is not halfway along it.
  const { along } = offLine(a, b, x, y);
  const way = sub(to, from), long = length(way);
  const far = long > 0 ? alongAxis(from, unit(way), rayAt(view, a[0] + (b[0] - a[0]) * along, a[1] + (b[1] - a[1]) * along)) : null;
  const t = far === null ? along : Math.min(1, Math.max(0, far / long));
  if (t <= AT_END) return { on: "point", point: edge[0] };
  if (t >= 1 - AT_END) return { on: "point", point: edge[1] };
  return { on: "edge", edge, t: Number(t.toFixed(4)) };
}

/** Where a place lies in the mesh; null when its point, or an end of its edge, is not in the mesh (any more). */
export function placeAt(m: SourceMesh, place: KnifeAt): V3 | null {
  const of = (id: number): V3 | null => {
    const i = m.pointIndex.get(id);
    return i === undefined ? null : pointAt(m, i);
  };
  if (place.on === "point") return of(place.point);
  const [a, b] = [of(place.edge[0]), of(place.edge[1])];
  return a && b ? add(a, times(sub(b, a), place.t)) : null;
}

/** The places of a cut being drawn as numbers to draw a line through, three a place. Null: one of them is not in
 *  the mesh. */
export function pathPlaces(m: SourceMesh, path: readonly KnifeAt[]): Float32Array | null {
  const out = new Float32Array(path.length * 3);
  for (let k = 0; k < path.length; k++) {
    const at = placeAt(m, path[k]!);
    if (!at) return null;
    out.set(at, k * 3);
  }
  return out;
}

/** A place in words. */
export const placeWords = (place: KnifeAt): string =>
  place.on === "point" ? `point ${place.point}` : `${Math.round(place.t * 100)}% along the edge ${place.edge[0]}-${place.edge[1]}`;

/** The cut being drawn in words: how many places it has, and what is asked next. */
export function knifeWords(path: readonly KnifeAt[]): string {
  if (!path.length) return "Click a point or an edge where the cut begins.";
  const last = placeWords(path.at(-1)!);
  return path.length === 1 ? `The cut begins at ${last}. Click the next place, across one face.` : `${path.length} places, the last at ${last}. Enter cuts, Backspace takes the last place back, Esc drops the cut.`;
}
