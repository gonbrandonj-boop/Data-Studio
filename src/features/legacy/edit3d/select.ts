// What is selected in the editing view, by the ids of the document's source mesh: ids stay the same through every
// step, so a selection is still the same points after a move, an undo or another view's step. No React, no three.js.

import type { SourceMesh } from "./wire.ts";

export type Mode = "point" | "edge" | "face";
/** Replace what is selected, add to it (Shift), or switch each picked one (Ctrl). */
export type How = "replace" | "add" | "toggle";

export interface Selection {
  /** Point ids. */
  points: number[];
  /** Edges, each as its two point ids, the lower first. */
  edges: [number, number][];
  /** Face ids. */
  faces: number[];
}

export const NOTHING: Selection = { points: [], edges: [], faces: [] };

const edgeKey = (e: readonly [number, number]) => `${e[0]}:${e[1]}`;
const ordered = (a: number, b: number): [number, number] => (a < b ? [a, b] : [b, a]);

function merged<T>(was: T[], picked: T[], how: How, key: (v: T) => string | number): T[] {
  if (how === "replace") return picked;
  const out = new Map(was.map((v) => [key(v), v] as const));
  for (const v of picked) {
    const k = key(v);
    if (how === "toggle" && out.has(k)) out.delete(k);
    else out.set(k, v);
  }
  return [...out.values()];
}

/** The selection after `picked` (ids of the mode's kind; an edge as its two point ids) was picked. */
export function pick(was: Selection, mode: Mode, picked: number[] | [number, number][], how: How): Selection {
  const base = how === "replace" ? NOTHING : was;
  if (mode === "point") return { ...base, points: merged(base.points, picked as number[], how, (v) => v) };
  if (mode === "face") return { ...base, faces: merged(base.faces, picked as number[], how, (v) => v) };
  const edges = (picked as [number, number][]).map((e) => ordered(e[0], e[1]));
  return { ...base, edges: merged(base.edges, edges, how, edgeKey) };
}

/** `was` with every id the mesh no longer has left out (a step undone, a face deleted). */
export function kept(was: Selection, m: SourceMesh): Selection {
  const point = (id: number) => m.pointIndex.has(id);
  const points = was.points.filter(point);
  const edges = was.edges.filter((e) => point(e[0]) && point(e[1]));
  const faces = was.faces.filter((id) => m.faceIndex.has(id));
  if (points.length === was.points.length && edges.length === was.edges.length && faces.length === was.faces.length) return was;
  return { points, edges, faces };
}

export const count = (s: Selection, mode: Mode): number => (mode === "point" ? s.points.length : mode === "edge" ? s.edges.length : s.faces.length);

/** The ids of the points of face `face` (an index), in its corners' order. */
export function facePoints(m: SourceMesh, face: number): number[] {
  const out: number[] = [];
  for (let k = 0; k < m.faceCount[face]!; k++) out.push(m.pointIds[m.cornerPoint[m.faceFirst[face]! + k]!]!);
  return out;
}

/** The points a move, turn or scale takes in `mode`: the selected points, or those of the selected edges or faces.
 *  Each once, in ascending order. */
export function pointsOf(s: Selection, mode: Mode, m: SourceMesh): number[] {
  const out = new Set<number>();
  if (mode === "point") s.points.forEach((p) => out.add(p));
  else if (mode === "edge") s.edges.forEach((e) => (out.add(e[0]), out.add(e[1])));
  else
    for (const id of s.faces) {
      const face = m.faceIndex.get(id);
      if (face !== undefined) facePoints(m, face).forEach((p) => out.add(p));
    }
  return [...out].filter((p) => m.pointIndex.has(p)).sort((a, b) => a - b);
}

/** The faces a face tool takes in `mode`: the selected faces, or (points, edges) every face all of whose points are
 *  selected. */
export function facesOf(s: Selection, mode: Mode, m: SourceMesh): number[] {
  if (mode === "face") return s.faces.filter((id) => m.faceIndex.has(id));
  const points = new Set(pointsOf(s, mode, m));
  const out: number[] = [];
  for (let f = 0; f < m.faceIds.length; f++) if (facePoints(m, f).every((p) => points.has(p))) out.push(m.faceIds[f]!);
  return out;
}

/** The edges a cut takes in `mode`: the selected edges, or (faces) every edge of the selected faces, or (points)
 *  every edge of the mesh both of whose ends are selected. */
export function edgesOf(s: Selection, mode: Mode, m: SourceMesh): [number, number][] {
  if (mode === "edge") return s.edges.filter((e) => m.pointIndex.has(e[0]) && m.pointIndex.has(e[1]));
  const out = new Map<string, [number, number]>();
  const points = new Set(s.points);
  const faces = mode === "face" ? new Set(s.faces) : null;
  for (let f = 0; f < m.faceIds.length; f++) {
    if (faces && !faces.has(m.faceIds[f]!)) continue;
    const ring = facePoints(m, f);
    ring.forEach((a, k) => {
      const b = ring[(k + 1) % ring.length]!;
      if (a !== b && (faces || (points.has(a) && points.has(b)))) out.set(edgeKey(ordered(a, b)), ordered(a, b));
    });
  }
  return [...out.values()];
}

/** Everything of the mode's kind. */
export function everything(mode: Mode, m: SourceMesh): Selection {
  if (mode === "point") return { ...NOTHING, points: [...m.pointIds] };
  if (mode === "face") return { ...NOTHING, faces: [...m.faceIds] };
  return { ...NOTHING, edges: edgesOf({ ...NOTHING, faces: [...m.faceIds] }, "face", m) };
}

/** The middle of the points `ids` (the mean of their places), in the file's axes; null for none. */
export function middle(m: SourceMesh, ids: number[]): [number, number, number] | null {
  let n = 0;
  const sum = [0, 0, 0];
  for (const id of ids) {
    const i = m.pointIndex.get(id);
    if (i === undefined) continue;
    for (let k = 0; k < 3; k++) sum[k]! += m.positions[i * 3 + k]!;
    n++;
  }
  return n ? [sum[0]! / n, sum[1]! / n, sum[2]! / n] : null;
}

/** Every face as the ids of its points. */
const rings = (m: SourceMesh): number[][] => Array.from(m.faceIds, (_, f) => facePoints(m, f));

/** Everything of the mode's kind that lies on the points `points`: a point itself, an edge or face all of whose
 *  points are among them (`any`: one of whose points is). */
function onPoints(points: Set<number>, mode: Mode, m: SourceMesh, any: boolean): Selection {
  if (mode === "point") return { ...NOTHING, points: [...points].sort((a, b) => a - b) };
  const has = (ids: number[]) => (any ? ids.some((p) => points.has(p)) : ids.every((p) => points.has(p)));
  if (mode === "face") return { ...NOTHING, faces: [...m.faceIds].filter((_, f) => has(facePoints(m, f))) };
  return { ...NOTHING, edges: everything("edge", m).edges.filter((e) => has(e)) };
}

/** One ring more: what touches the selection is selected too. */
export function grown(s: Selection, mode: Mode, m: SourceMesh): Selection {
  const points = new Set(pointsOf(s, mode, m));
  if (mode !== "point") return onPoints(points, mode, m, true);
  // Asked of the selection as it was: a point this pass adds takes no face of its own along.
  const more = new Set(points);
  for (const ring of rings(m)) if (ring.some((p) => points.has(p))) ring.forEach((p) => more.add(p));
  return onPoints(more, mode, m, false);
}

/** One ring less: what touches something not selected goes. */
export function shrunk(s: Selection, mode: Mode, m: SourceMesh): Selection {
  const all = everything(mode, m);
  const out = new Set<number>();
  if (mode === "point") {
    const points = new Set(s.points);
    for (const ring of rings(m)) if (ring.some((p) => !points.has(p))) ring.forEach((p) => out.add(p));
    return { ...NOTHING, points: s.points.filter((p) => m.pointIndex.has(p) && !out.has(p)) };
  }
  if (mode === "face") {
    const faces = new Set(s.faces);
    rings(m).forEach((ring, f) => !faces.has(m.faceIds[f]!) && ring.forEach((p) => out.add(p)));
    return { ...NOTHING, faces: s.faces.filter((id) => { const f = m.faceIndex.get(id); return f !== undefined && !facePoints(m, f).some((p) => out.has(p)); }) };
  }
  const edges = new Set(s.edges.map(edgeKey));
  all.edges.forEach((e) => !edges.has(edgeKey(e)) && (out.add(e[0]), out.add(e[1])));
  return { ...NOTHING, edges: s.edges.filter((e) => m.pointIndex.has(e[0]) && m.pointIndex.has(e[1]) && !out.has(e[0]) && !out.has(e[1])) };
}

/** Everything joined to the selection through faces: the whole of each piece it touches. */
export function linked(s: Selection, mode: Mode, m: SourceMesh): Selection {
  const points = new Set(pointsOf(s, mode, m));
  const all = rings(m);
  // Each face is looked at once for each of its points: the faces a point is on, then outward from the selection.
  const on = new Map<number, number[]>();
  all.forEach((ring, f) => ring.forEach((p) => on.set(p, [...(on.get(p) ?? []), f])));
  const next = [...points];
  for (let p = next.pop(); p !== undefined; p = next.pop())
    for (const f of on.get(p) ?? [])
      for (const q of all[f]!) {
        if (points.has(q)) continue;
        points.add(q);
        next.push(q);
      }
  return onPoints(points, mode, m, false);
}

/** How the mesh hangs together, for walks along its edges: every face beside each edge (three or more where the mesh
 *  forks) and every edge at each point. Points, faces and edges are indices here. */
interface Joins { ends: [number, number][]; beside: number[][]; at: Map<number, number[]>; find: (a: number, b: number) => number | undefined }

function joinsOf(m: SourceMesh): Joins {
  const ends: [number, number][] = [], beside: number[][] = [], at = new Map<number, number[]>(), byKey = new Map<number, number>();
  const key = (a: number, b: number) => Math.min(a, b) * m.pointIds.length + Math.max(a, b);
  for (let f = 0; f < m.faceIds.length; f++) {
    const [first, n] = [m.faceFirst[f]!, m.faceCount[f]!];
    for (let k = 0; k < n; k++) {
      const [a, b] = [m.cornerPoint[first + k]!, m.cornerPoint[first + ((k + 1) % n)]!];
      if (a === b) continue;
      let e = byKey.get(key(a, b));
      if (e === undefined) {
        e = ends.length;
        byKey.set(key(a, b), e);
        ends.push([a, b]);
        beside.push([]);
        for (const p of [a, b]) {
          const there = at.get(p);
          if (there) there.push(e);
          else at.set(p, [e]);
        }
      }
      if (beside[e]!.at(-1) !== f) beside[e]!.push(f);
    }
  }
  return { ends, beside, at, find: (a, b) => byKey.get(key(a, b)) };
}

/** The edge a loop goes on to from the edge `e` through its end `p`; null where it stops. Along a border it is the
 *  other border edge there, and none where two borders touch. Elsewhere it is the one straight across a point of
 *  four edges, which shares no face with `e`; a point with triangles only has nothing straight across. */
function onward(j: Joins, m: SourceMesh, e: number, p: number, border: boolean): number | null {
  const there = j.at.get(p)!;
  const others = border
    ? there.filter((o) => o !== e && j.beside[o]!.length === 1)
    : there.length === 4 && there.some((o) => j.beside[o]!.some((f) => m.faceCount[f]! > 3))
      ? there.filter((o) => o !== e && !j.beside[o]!.some((f) => j.beside[e]!.includes(f)))
      : [];
  return others.length === 1 ? others[0]! : null;
}

/** The edges of the loop through the edge `start`, each once. It ends where no edge goes on, or where it closes. */
function loopFrom(j: Joins, m: SourceMesh, start: number, border: boolean): Set<number> {
  const out = new Set([start]);
  for (const end of j.ends[start]!) {
    let p = end;
    for (let e = onward(j, m, start, p, border); e !== null && !out.has(e); e = onward(j, m, e, p, border)) {
      out.add(e);
      const [a, b] = j.ends[e]!;
      p = a === p ? b : a;
    }
  }
  return out;
}

/** The edges of the ring through the edge `start`, each once, and the four-cornered faces it crosses. It ends at a
 *  face of another number of corners, at an open edge, at an edge of three faces or more, or where it closes. */
function ringFrom(j: Joins, m: SourceMesh, start: number): { edges: Set<number>; faces: Set<number> } {
  const edges = new Set([start]), faces = new Set<number>();
  if (j.beside[start]!.length > 2) return { edges, faces };
  for (const side of j.beside[start]!) {
    let [e, f]: [number, number | undefined] = [start, side];
    while (f !== undefined && m.faceCount[f] === 4) {
      const ring = Array.from({ length: 4 }, (_, k) => m.cornerPoint[m.faceFirst[f!]! + k]!);
      const k = ring.findIndex((a, i) => j.find(a, ring[(i + 1) % 4]!) === e);
      const [a, b] = [ring[(k + 2) % 4]!, ring[(k + 3) % 4]!];
      const across = a === b ? undefined : j.find(a, b);
      if (across === undefined) break;
      faces.add(f);
      if (edges.has(across)) break;
      edges.add(across);
      const beside: number[] = j.beside[across]!;
      const from: number = f;
      [e, f] = [across, beside.length === 2 ? beside.find((o) => o !== from) : undefined];
    }
  }
  return { edges, faces };
}

/** The edges a loop or ring is walked from in `mode`: those selected; (points) those both of whose ends are; (faces)
 *  those between two selected faces. */
export function walkedFrom(s: Selection, mode: Mode, m: SourceMesh): [number, number][] {
  if (mode !== "face") return edgesOf(s, mode, m);
  const [j, faces] = [joinsOf(m), new Set(s.faces)];
  return j.ends.filter((_, e) => j.beside[e]!.filter((f) => faces.has(m.faceIds[f]!)).length > 1).map(([a, b]) => ordered(m.pointIds[a]!, m.pointIds[b]!));
}

/** The loops or rings through the edges `from`, together, as `mode` selects them: their edges, or their points. For
 *  faces it is the strip of four-cornered faces a ring crosses, whichever is asked. */
export function walked(from: [number, number][], what: "loop" | "ring", mode: Mode, m: SourceMesh): Selection {
  const j = joinsOf(m);
  const edges = new Set<number>(), faces = new Set<number>();
  // An edge a walk of its own kind has been through already is on that same loop or ring: it is not walked again.
  const done = { border: new Set<number>(), inner: new Set<number>() };
  for (const [a, b] of from) {
    const [i, k] = [m.pointIndex.get(a), m.pointIndex.get(b)];
    const start = i === undefined || k === undefined ? undefined : j.find(i, k);
    if (start === undefined) continue;
    const border = what === "loop" && mode !== "face" && j.beside[start]!.length === 1;
    const before = border ? done.border : done.inner;
    if (before.has(start)) continue;
    const ring = what === "ring" || mode === "face" ? ringFrom(j, m, start) : null;
    for (const e of ring?.edges ?? loopFrom(j, m, start, border)) (edges.add(e), before.add(e));
    ring?.faces.forEach((f) => faces.add(f));
  }
  if (mode === "face") return { ...NOTHING, faces: [...faces].sort((a, b) => a - b).map((f) => m.faceIds[f]!) };
  const pairs = [...edges].map((e) => ordered(m.pointIds[j.ends[e]![0]]!, m.pointIds[j.ends[e]![1]]!));
  if (mode === "edge") return { ...NOTHING, edges: pairs };
  return { ...NOTHING, points: [...new Set(pairs.flat())].sort((a, b) => a - b) };
}

/** What of a selection is of the mode's kind, as `pick` takes it. */
export const pickedOf = (s: Selection, mode: Mode): number[] | [number, number][] => (mode === "point" ? s.points : mode === "face" ? s.faces : s.edges);

/** The place a snapped move brings to its target: the first selected point, or the middle of the selected edges or
 *  faces. Null with nothing selected. */
export function snappedPlace(s: Selection, mode: Mode, m: SourceMesh): [number, number, number] | null {
  const first = mode === "point" ? s.points.find((id) => m.pointIndex.has(id)) : undefined;
  return middle(m, first === undefined ? pointsOf(s, mode, m) : [first]);
}

/** The UV islands the selection's faces are on: every face joined to one of them over an edge whose two ends have the
 *  same UVs on both faces. An edge the picture is cut along (a seam) joins nothing. */
export function islands(s: Selection, mode: Mode, m: SourceMesh): Selection {
  const corner = (c: number) => `${m.cornerPoint[c]}:${m.cornerUv[c * 2]}:${m.cornerUv[c * 2 + 1]}`;
  const over = new Map<string, number[]>();
  const sides = (f: number): string[] => {
    const [first, n] = [m.faceFirst[f]!, m.faceCount[f]!];
    return Array.from({ length: n }, (_, k) => {
      const [a, b] = [corner(first + k), corner(first + ((k + 1) % n))];
      return a < b ? `${a}|${b}` : `${b}|${a}`;
    });
  };
  for (let f = 0; f < m.faceIds.length; f++) for (const side of sides(f)) over.set(side, [...(over.get(side) ?? []), f]);
  const taken = new Set(facesOf(s, mode, m).flatMap((id) => m.faceIndex.get(id) ?? []));
  const next = [...taken];
  for (let f = next.pop(); f !== undefined; f = next.pop())
    for (const side of sides(f))
      for (const other of over.get(side) ?? []) {
        if (taken.has(other)) continue;
        taken.add(other);
        next.push(other);
      }
  return { ...NOTHING, faces: [...taken].sort((a, b) => a - b).map((f) => m.faceIds[f]!) };
}

/** What one selected point or one selected face is, in the file's own numbers; null for anything else. */
export function oneWords(s: Selection, mode: Mode, m: SourceMesh): string | null {
  const n = (v: number) => Number(v.toFixed(4)).toString();
  if (mode === "point" && s.points.length === 1) {
    const i = m.pointIndex.get(s.points[0]!);
    if (i === undefined) return null;
    return `The point is at X ${n(m.positions[i * 3]!)}, Y ${n(m.positions[i * 3 + 1]!)}, Z ${n(m.positions[i * 3 + 2]!)}.`;
  }
  if (mode === "face" && s.faces.length === 1) {
    const f = m.faceIndex.get(s.faces[0]!);
    if (f === undefined) return null;
    const uvs = Array.from({ length: m.faceCount[f]! }, (_, k) => {
      const c = m.faceFirst[f]! + k;
      return `(${n(m.cornerUv[c * 2]!)}, ${n(m.cornerUv[c * 2 + 1]!)})`;
    });
    return `The face has ${uvs.length} corners, at the UVs ${uvs.join(", ")}.`;
  }
  return null;
}

/** The box around the points `ids`, or around the whole mesh for none, in the file's axes; null for an empty mesh. */
export function bounds(m: SourceMesh, ids: number[]): { min: [number, number, number]; max: [number, number, number] } | null {
  const at = ids.length ? ids.flatMap((id) => m.pointIndex.get(id) ?? []) : Array.from(m.pointIds, (_, i) => i);
  if (!at.length) return null;
  const min: [number, number, number] = [Infinity, Infinity, Infinity], max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (const i of at)
    for (let k = 0; k < 3; k++) {
      const v = m.positions[i * 3 + k]!;
      if (v < min[k]!) min[k] = v;
      if (v > max[k]!) max[k] = v;
    }
  return { min, max };
}

/** The size of the box around the points `ids` (the whole mesh for none), in words and in the file's axes. */
export function sizeWords(m: SourceMesh, ids: number[]): string {
  const box = bounds(m, ids);
  if (!box) return "The mesh has no points.";
  const n = (k: number) => Number((box.max[k]! - box.min[k]!).toFixed(4)).toString();
  return `${ids.length ? "What is selected" : "The whole mesh"} is ${n(0)} wide (X), ${n(1)} high (Y) and ${n(2)} deep (Z).`;
}

/** In words: "3 points", "1 face", "nothing". */
export function words(s: Selection, mode: Mode): string {
  const n = count(s, mode);
  if (!n) return `No ${mode} selected`;
  return `${n.toLocaleString("en-US")} ${mode}${n === 1 ? "" : "s"} selected`;
}
