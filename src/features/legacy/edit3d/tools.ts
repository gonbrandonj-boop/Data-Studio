// The editing view's mesh tools as a table: what each is called, which boxes it has, what must be selected, and the
// edit it asks for (ops.ts `MeshOp`). One panel draws them all from it. The studio is the authority on what can be
// made (studio-art edit/ops_fill.rs, ops_cut.rs, ops_soft.rs); here only what is surely refused is not asked for.
// No React, no three.js.

import { typed, type Asked, type Falloff, type KnifeAt, type MeshOp } from "./ops.ts";
import { bounds, edgesOf, facePoints, facesOf, pointsOf, type Mode, type Selection } from "./select.ts";
import type { SourceMesh } from "./wire.ts";

export type ToolId = "inset" | "bevel" | "bridge" | "fill" | "face" | "dissolve" | "split" | "subdivide" | "mirror" | "loopCut" | "slide" | "hard" | "softEdge";
/** What a box holds: its text, or whether it is ticked. */
export type Value = string | boolean;

export interface Field {
  key: string;
  label: string;
  kind: "number" | "whole" | "check" | "choice";
  /** What the box holds at first. A number box left empty means this too. */
  start: Value;
  choices?: { value: string; label: string }[];
  title?: string;
}

export interface ToolSpec {
  id: ToolId;
  label: string;
  group: "Add" | "Cut" | "Remove" | "Edges";
  /** One sentence: what the user gets. */
  title: string;
  /** What to select, so that "Select ... first." is a sentence. */
  needs: string;
  fields: Field[];
  /** The mode in which what the edit made is selected afterwards; null: the selection stays. */
  shows: Mode | null;
}

/** The most cuts or segments one edit makes (edit/ops_cut.rs `MOST_PARTS`). */
export const MOST_PARTS = 64;

const cuts: Field = { key: "cuts", label: "Cuts", kind: "whole", start: "1", title: `A whole number from 1 to ${MOST_PARTS}.` };

export const TOOLS: readonly ToolSpec[] = [
  {
    id: "inset", label: "Inset", group: "Add", shows: "face",
    title: "Draws the selected faces in from their border, with a ring of new faces around them.",
    needs: "the faces to inset",
    fields: [
      { key: "by", label: "Inset by", kind: "number", start: "0.1", title: "How far the border is drawn in: a number above 0." },
      { key: "depth", label: "Lift by", kind: "number", start: "0", title: "How far the faces are lifted the way they look; below 0 they are pressed in." },
      { key: "each", label: "Each face by itself", kind: "check", start: false, title: "Off, faces side by side are drawn in as one." },
    ],
  },
  {
    id: "bridge", label: "Bridge", group: "Add", shows: "face",
    title: "Joins two runs of open edges with a band of new faces.",
    needs: "two runs of open edges",
    fields: [{ key: "twist", label: "Twist", kind: "whole", start: "0", title: "Moves which point meets which, for two closed runs: a whole number, below 0 the other way round." }],
  },
  {
    id: "fill", label: "Fill", group: "Add", shows: "face",
    title: "Closes each hole whose open edges are selected with one face.",
    needs: "all the open edges around a hole",
    fields: [],
  },
  {
    id: "face", label: "Make face", group: "Add", shows: "face",
    title: "Makes one face through the selected points, in the order they were picked.",
    needs: "three points or more in the order they go round the new face",
    fields: [],
  },
  {
    id: "mirror", label: "Mirror", group: "Add", shows: "face",
    title: "Mirrors the selected faces across a plane, as an added copy or in their place.",
    needs: "the faces to mirror",
    fields: [
      { key: "axis", label: "Across", kind: "choice", start: "X", choices: ["X", "Y", "Z"].map((value) => ({ value, label: value })), title: "The file's axis the mirror's plane stands across." },
      { key: "at", label: "Plane at", kind: "number", start: "0", title: "Where on that axis the plane lies." },
      { key: "copy", label: "Keep the original (add the mirror image)", kind: "check", start: true },
      { key: "weld", label: "Join points nearer the plane than", kind: "number", start: "0.001", title: "With the original kept, points this near the plane are put on it and shared by both halves: a number of 0 or more." },
    ],
  },
  {
    id: "subdivide", label: "Subdivide", group: "Cut", shows: "face",
    title: "Cuts the selected faces evenly into smaller ones.",
    needs: "the faces to subdivide",
    fields: [cuts],
  },
  {
    id: "loopCut", label: "Loop cut", group: "Cut", shows: "point",
    title: "Cuts the strip of four-cornered faces across the selected edge, all the way round or as far as it goes.",
    needs: "one edge across a strip of four-cornered faces",
    fields: [cuts, { key: "at", label: "Where (0 to 1, one cut only)", kind: "number", start: "0.5", title: "How far along the selected edge one cut lies, from the end with the lower id; several cuts are spread evenly." }],
  },
  {
    id: "split", label: "Split faces", group: "Cut", shows: "face",
    title: "Parts the selected faces from the others within this mesh: each side gets points of its own where they met.",
    needs: "the faces to split off",
    fields: [],
  },
  {
    id: "dissolve", label: "Dissolve", group: "Remove", shows: "face",
    title: "Takes the selected points or edges away, or the edges between the selected faces, and makes the faces there one.",
    needs: "what to dissolve",
    fields: [],
  },
  {
    id: "bevel", label: "Bevel", group: "Edges", shows: "face",
    title: "Turns each selected edge into a band of faces, rounded when it has more than one segment.",
    needs: "the edges to bevel",
    fields: [
      { key: "width", label: "Width", kind: "number", start: "0.1", title: "How wide the band is on either side of the edge: a number above 0." },
      { key: "segments", label: "Segments", kind: "whole", start: "1", title: `How many faces lie across the band: a whole number from 1 to ${MOST_PARTS}.` },
    ],
  },
  {
    id: "slide", label: "Slide", group: "Edges", shows: null,
    title: "Slides the selected edges along the faces beside them, or the first of two points towards the second.",
    needs: "the edges to slide or two points that share an edge",
    fields: [
      { key: "at", label: "How far (0 to 1)", kind: "number", start: "0.5", title: "The share of the way to the next edge or point: a number above 0 and below 1." },
      { key: "other", label: "Other side", kind: "check", start: false, title: "Selected edges slide to their other side. Two points slide the way they were picked." },
    ],
  },
  {
    id: "hard", label: "Make hard", group: "Edges", shows: null,
    title: "Makes the light break at the selected edges.",
    needs: "the edges to make hard",
    fields: [],
  },
  {
    id: "softEdge", label: "Make soft", group: "Edges", shows: null,
    title: "Makes the light run on smoothly across the selected edges.",
    needs: "the edges to make soft",
    fields: [],
  },
];

export const toolOf = (id: ToolId): ToolSpec => TOOLS.find((t) => t.id === id)!;

export const startOf = (spec: ToolSpec): Record<string, Value> => Object.fromEntries(spec.fields.map((f) => [f.key, f.start]));

/** A number as the studio will hold it (32 bits), to judge it by: 1e-60 is 0 there, and 0.99999999999 is 1. */
const held = (n: number) => Math.fround(n);

/** What the box `key` holds; what it starts with where `values` has nothing of its kind. */
function box(spec: ToolSpec, values: Record<string, Value>, key: string): Value {
  const start = spec.fields.find((f) => f.key === key)!.start;
  const now = values[key];
  return typeof now === typeof start ? now! : start;
}

/** The number in the box `key`: its start for an empty one, null for what is no number the studio can hold. */
function numberIn(spec: ToolSpec, values: Record<string, Value>, key: string): number | null {
  const start = spec.fields.find((f) => f.key === key)!.start;
  const n = typed(box(spec, values, key) as string, Number(start));
  return n === null || !Number.isFinite(held(n)) ? null : n;
}

/** The count in the box `key`, from 1 to `MOST_PARTS`; null for anything else. */
function countIn(spec: ToolSpec, values: Record<string, Value>, key: string): number | null {
  const n = numberIn(spec, values, key);
  return n !== null && Number.isInteger(n) && n >= 1 && n <= MOST_PARTS ? n : null;
}

const between = (n: number | null): n is number => n !== null && held(n) > 0 && held(n) < 1;

/** The edit the tool asks for with these boxes and this selection, or why it cannot be asked. */
export function toolAsked(id: ToolId, values: Record<string, Value>, s: Selection, mode: Mode, m: SourceMesh): Asked {
  const spec = toolOf(id);
  const first: Asked = { why: `Select ${spec.needs} first.` };
  switch (id) {
    case "inset": {
      const faces = facesOf(s, mode, m);
      if (!faces.length) return first;
      const [by, depth] = [numberIn(spec, values, "by"), numberIn(spec, values, "depth")];
      if (by === null || held(by) <= 0) return { why: "How far to inset is a number above 0." };
      if (depth === null) return { why: "How far to lift is no number." };
      return { op: { op: "inset", faces, by, depth, each: box(spec, values, "each") === true } };
    }
    case "bridge": {
      const edges = edgesOf(s, mode, m);
      if (edges.length < 2) return first;
      const twist = numberIn(spec, values, "twist");
      // The studio holds it in 32 bits with a sign.
      if (twist === null || twist !== (twist | 0)) return { why: "The twist is a whole number: 0 for none, below 0 for the other way round." };
      return { op: { op: "bridge", edges, twist: twist | 0 } };
    }
    case "fill": {
      const edges = edgesOf(s, mode, m);
      return edges.length < 3 ? first : { op: { op: "fill", edges } };
    }
    case "face": {
      // Only points are picked in an order that says how the face goes round.
      const points = mode === "point" ? s.points.filter((p) => m.pointIndex.has(p)) : [];
      return points.length < 3 ? first : { op: { op: "face", points } };
    }
    case "dissolve": {
      if (mode === "point") {
        const points = pointsOf(s, mode, m);
        return points.length ? { op: { op: "dissolvePoints", points } } : first;
      }
      if (mode === "edge") {
        const edges = edgesOf(s, mode, m);
        return edges.length ? { op: { op: "dissolveEdges", edges } } : first;
      }
      const faces = facesOf(s, mode, m);
      if (!faces.length) return first;
      return faces.length < 2 ? { why: "Select two faces or more that lie side by side: they become one." } : { op: { op: "dissolveFaces", faces } };
    }
    case "split": {
      const faces = facesOf(s, mode, m);
      return faces.length ? { op: { op: "split", faces } } : first;
    }
    case "subdivide": {
      const faces = facesOf(s, mode, m);
      if (!faces.length) return first;
      const n = countIn(spec, values, "cuts");
      return n === null ? { why: `The number of cuts is a whole number from 1 to ${MOST_PARTS}.` } : { op: { op: "subdivide", faces, cuts: n } };
    }
    case "mirror": {
      const faces = mode === "face" ? facesOf(s, mode, m) : [];
      if (!faces.length) return first;
      const axis = ["X", "Y", "Z"].indexOf(box(spec, values, "axis") as string);
      if (axis < 0) return { why: "Choose X, Y or Z to mirror across." };
      const [at, weld] = [numberIn(spec, values, "at"), numberIn(spec, values, "weld")];
      if (at === null) return { why: "Where the plane lies is no number." };
      if (weld === null || weld < 0) return { why: "How near the plane points are joined is a number of 0 or more." };
      return { op: { op: "mirror", faces, axis: axis as 0 | 1 | 2, at, copy: box(spec, values, "copy") === true, weld } };
    }
    case "loopCut": {
      const edges = edgesOf(s, mode, m);
      if (edges.length !== 1) return first;
      const [n, at] = [countIn(spec, values, "cuts"), numberIn(spec, values, "at")];
      if (n === null) return { why: `The number of cuts is a whole number from 1 to ${MOST_PARTS}.` };
      if (!between(at)) return { why: "Where the cut lies is a number above 0 and below 1: 0.5 is the middle." };
      return { op: { op: "loopCut", edge: edges[0]!, cuts: n, at } };
    }
    case "bevel": {
      const edges = edgesOf(s, mode, m);
      if (!edges.length) return first;
      const [width, segments] = [numberIn(spec, values, "width"), countIn(spec, values, "segments")];
      if (width === null || held(width) <= 0) return { why: "The width is a number above 0." };
      if (segments === null) return { why: `The number of segments is a whole number from 1 to ${MOST_PARTS}.` };
      return { op: { op: "bevel", edges, width, segments } };
    }
    case "slide": {
      const found = railsOf(s, mode, m, box(spec, values, "other") === true);
      if ("why" in found) return found;
      const at = numberIn(spec, values, "at");
      if (!between(at)) return { why: "How far to slide is a number above 0 and below 1: 0.5 is half way." };
      return { op: { op: "slide", rails: found.rails, at } };
    }
    case "hard":
    case "softEdge": {
      const edges = edgesOf(s, mode, m);
      return edges.length ? { op: { op: "edges", edges, hard: id === "hard" } } : first;
    }
  }
}

/** The rails a slide of what is selected goes along: each a point that moves and the point it moves towards.
 *
 *  Points: exactly two that share an edge. The one picked first slides towards the other; `other` changes nothing.
 *
 *  Edges: every end of every selected edge gets one rail, along an edge that is not selected.
 *  - A run is all the selected edges joined to each other at their points. It starts from its lowest edge (by the
 *    lower id, then the higher). The side taken there is that of the first face beside it in the mesh's own order,
 *    with `other` that of the second.
 *  - In the face taken beside an edge, the rail of each end is the face's other edge at that end. The face must have
 *    four corners, and that other edge must not be selected.
 *  - From a point that has its rail, the run goes on over every other selected edge there, by the face beside that
 *    edge that has the rail as a side too. This is what keeps a whole run on one side. Where no face has both (the
 *    run turns away from that side, forks into it or passes a border), and where a run that closes comes back to a
 *    point by another rail than the point has, it is refused.
 *  Each run picks its side by itself. The rails are in the order of the ids of the points that move.
 *
 *  Faces do not slide. */
export function railsOf(s: Selection, mode: Mode, m: SourceMesh, other: boolean): { rails: [number, number][] } | { why: string } {
  if (mode === "face") return { why: `Select ${toolOf("slide").needs} first.` };
  if (mode === "point") {
    const [a, b, more] = s.points.filter((p) => m.pointIndex.has(p));
    if (a === undefined || b === undefined || more !== undefined) return { why: "Select two points that share an edge first: the one picked first slides towards the other." };
    return edgesOf(s, mode, m).length ? { rails: [[a, b]] } : { why: `Points ${a} and ${b} share no edge to slide along.` };
  }
  const chosen = edgesOf(s, mode, m).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (!chosen.length) return { why: `Select ${toolOf("slide").needs} first.` };

  const key = (a: number, b: number) => (a < b ? `${a}:${b}` : `${b}:${a}`);
  // The faces beside each selected edge, as the ids of their points, and the selected edges at each point.
  const beside = new Map<string, number[][]>(chosen.map((e) => [key(...e), []]));
  for (let f = 0; f < m.faceIds.length; f++) {
    const ring = facePoints(m, f);
    ring.forEach((a, k) => {
      const there = beside.get(key(a, ring[(k + 1) % ring.length]!));
      if (there && there.at(-1) !== ring) there.push(ring);
    });
  }
  const at = new Map<number, number[]>();
  for (const [a, b] of chosen) (at.set(a, [...(at.get(a) ?? []), b]), at.set(b, [...(at.get(b) ?? []), a]));

  /** The point beside `p` in the face `ring` that is not `next`, the other end of a side at `p`. */
  const past = (ring: number[], p: number, next: number) => {
    const [k, n] = [ring.indexOf(p), ring.length];
    return ring[(k + 1) % n] === next ? ring[(k + n - 1) % n]! : ring[(k + 1) % n]!;
  };
  const rails = new Map<number, number>(), done = new Set<string>();
  /** The end `p` of the edge to `next` takes its rail in the face `ring`; answers why it cannot. */
  const take = (ring: number[] | undefined, p: number, next: number): string | null => {
    const no = `Point ${p} has no edge to slide along`;
    if (!ring) return `${no}: the mesh ends on that side of the selected edge.`;
    if (ring.length !== 4 || new Set(ring).size !== 4) return `${no}: the face on that side of the selected edge does not have four corners.`;
    const to = past(ring, p, next);
    if (beside.has(key(p, to))) return `${no}: the edge beside it on that side is selected too.`;
    if (rails.has(p) && rails.get(p) !== to) return `Point ${p} would slide along two edges at once: the selected edges do not keep to one side.`;
    rails.set(p, to);
    return null;
  };

  for (const [a, b] of chosen) {
    if (done.has(key(a, b))) continue;
    const sides = beside.get(key(a, b))!;
    if (!sides.length) return { why: `Points ${a} and ${b} share no edge to slide.` };
    const ring = sides[other ? 1 : 0];
    const why = take(ring, a, b) ?? take(ring, b, a);
    if (why) return { why };
    done.add(key(a, b));
    const open = [a, b];
    for (let p = open.shift(); p !== undefined; p = open.shift())
      for (const next of at.get(p)!) {
        if (done.has(key(p, next))) continue;
        const on = beside.get(key(p, next))!.find((r) => past(r, p, next) === rails.get(p));
        if (!on) return { why: `The selected edges do not go on along one side at point ${p}: slide them in parts.` };
        const stop = take(on, next, p);
        if (stop) return { why: stop };
        done.add(key(p, next));
        open.push(next);
      }
  }
  return { rails: [...rails].sort((a, b) => a[0] - b[0]) };
}

/** How the points around what is moved go along with it. */
export interface Soft { radius: string; falloff: Falloff; joined: boolean }

/** The radius a soft move starts with: a quarter of the mesh from corner to corner, in three digits; 1 for a mesh
 *  of no size. */
export function startRadius(m: SourceMesh): string {
  const box = bounds(m, Array.from(m.pointIds));
  const across = box ? Math.hypot(box.max[0] - box.min[0], box.max[1] - box.min[1], box.max[2] - box.min[2]) : 0;
  return across > 0 && Number.isFinite(across) ? String(Number((across / 4).toPrecision(3))) : "1";
}

/** A move, turn or scale made soft, or left as it is when `soft` is null. */
export function softened(op: Extract<MeshOp, { op: "transform" }>, soft: Soft | null): Asked {
  if (!soft) return { op };
  // An empty box is no radius: this layer knows none to take in its place.
  const radius = soft.radius.trim() ? typed(soft.radius, 0) : null;
  if (radius === null || !Number.isFinite(held(radius)) || radius < 0) return { why: "The radius is a number of 0 or more." };
  return { op: { ...op, op: "soft", radius, falloff: soft.falloff, joined: soft.joined } };
}

/** A knife cut through the places clicked, or why it is none yet. A place at the very end of an edge is that point. */
export function knifeAsked(path: KnifeAt[]): Asked {
  if (path.length < 2) return { why: "Click two places or more: the knife cuts from each to the next." };
  const places: KnifeAt[] = [];
  const crossed = new Set<string>();
  for (const place of path) {
    let now = place;
    if (place.on === "edge") {
      const t = held(place.t);
      if (!(t >= 0 && t <= 1)) return { why: "A place of the knife on an edge lies between the edge's two ends." };
      if (t === 0 || t === 1) now = { on: "point", point: place.edge[t] };
    }
    const last = places.at(-1);
    if (last && samePlace(last, now)) return { why: "Two places in a row are the same: click another one." };
    if (now.on === "edge") {
      const edge = [...now.edge].sort((a, b) => a - b).join(":");
      if (crossed.has(edge)) return { why: "The knife crosses one edge twice: cut it once at a time." };
      crossed.add(edge);
    }
    places.push(now);
  }
  return { op: { op: "knife", path: places } };
}

function samePlace(a: KnifeAt, b: KnifeAt): boolean {
  if (a.on === "point" || b.on === "point") return a.on === "point" && b.on === "point" && a.point === b.point;
  if (a.edge[0] === b.edge[0] && a.edge[1] === b.edge[1]) return held(a.t) === held(b.t);
  return a.edge[0] === b.edge[1] && a.edge[1] === b.edge[0] && held(a.t) === held(1 - b.t);
}
