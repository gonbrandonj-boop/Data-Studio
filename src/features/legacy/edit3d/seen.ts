// What the studio answers about a mesh without changing it: an edit that is only looked at (mesh_doc_edit.rs
// `would_edit`, scene_doc.rs `would_edit`), and what a mesh is checked for (studio-art edit/check.rs). Read here into
// what the editing view draws and selects. No React, no three.js.

import { NOTHING, type Mode, type Selection } from "./select.ts";
import { readMesh, type SourceMesh } from "./wire.ts";

/** What is said of an edit, made or only looked at. */
export interface Said {
  /** The points and faces it makes or leaves selected. */
  points: number[];
  faces: number[];
  /** What the edit says of its own result and what writing the file says, a line each. */
  notes: string[];
  /** What it does to the joins, the seams, the weights and the vertex frames, a line each. */
  review: string[];
}

/** An edit that was only looked at: what is said of it, and the mesh as the step would leave it. */
export interface Looked { said: Said; mesh: SourceMesh }

const lines = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
const ids = (v: unknown): number[] => (Array.isArray(v) ? v.filter((x): x is number => Number.isInteger(x) && x >= 0) : []);

/** Reads what an edit that is only looked at answers: how many bytes of text (one word), the text (JSON), then the
 *  mesh after the edit as `mesh_doc_mesh` packs one, without the revision and the ids number before it. `revision`
 *  and `ids`: those of the mesh the edit was asked of. Throws, in words, on bytes that are not that. */
export function readLooked(buf: ArrayBuffer, revision: number, idsNumber: number): Looked {
  if (buf.byteLength < 4) throw new Error("The studio's answer about the edit is cut off.");
  const long = new DataView(buf).getUint32(0, true);
  if (4 + long > buf.byteLength) throw new Error("The studio's answer about the edit is cut off.");
  let said: Record<string, unknown>;
  try {
    said = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(buf, 4, long))) as Record<string, unknown>;
  } catch {
    throw new Error("The studio's answer about the edit does not read.");
  }
  // The mesh is read as any other: behind the two numbers a mesh is sent with, laid out anew so that its numbers
  // start where numbers of their width must.
  const packed = new Uint8Array(buf, 4 + long);
  const whole = new Uint8Array(16 + packed.byteLength);
  const head = new DataView(whole.buffer);
  head.setBigUint64(0, BigInt(revision), true);
  head.setBigUint64(8, BigInt(idsNumber), true);
  whole.set(packed, 16);
  return { said: { points: ids(said.points), faces: ids(said.faces), notes: lines(said.notes), review: lines(said.review) }, mesh: readMesh(whole.buffer) };
}

export type FindingKind =
  | "brokenFaces" | "frameMismatch" | "missingBones" | "noSkin" | "noTriangles" | "tooManyTriangles" | "tooManyVertices"
  | "pointNumbers" | "cornerNumbers" | "foldedFaces" | "woundAgainst" | "normalsAgainst" | "openEdges" | "forkedEdges"
  | "unusedPoints" | "noArea" | "repeatedPoints" | "uvSeams" | "normalSeams" | "weightSums";

/** One thing a check found (edit/check.rs `Finding`). `level`: "stop" keeps the mesh from being written as a game
 *  file; "note" is worth knowing. `count` is all of them; the lists name at most a thousand each. */
export interface Finding {
  kind: FindingKind;
  level: "stop" | "note";
  count: number;
  points: number[];
  faces: number[];
  edges: [number, number][];
  borders: number | null;
  extra: number | null;
  words: string;
}

export interface Held { count: number; most: number }

/** What a mesh is checked for (edit/check.rs `Report`): stops first. */
export interface Report {
  points: number;
  faces: number;
  triangles: Held;
  vertices: Held;
  findings: Finding[];
}

/** What selecting a finding selects, and in which mode: its edges, else its faces, else its points. Null for a
 *  finding about the mesh as a whole (a count over the limit). Only what is still in `mesh` is selected. */
export function findingPicks(f: Finding, mesh: SourceMesh): { mode: Mode; selection: Selection } | null {
  const point = (id: number) => mesh.pointIndex.has(id);
  const edges = f.edges.filter((e) => point(e[0]) && point(e[1])).map((e): [number, number] => (e[0] < e[1] ? [e[0], e[1]] : [e[1], e[0]]));
  if (edges.length) return { mode: "edge", selection: { ...NOTHING, edges } };
  const faces = f.faces.filter((id) => mesh.faceIndex.has(id));
  if (faces.length) return { mode: "face", selection: { ...NOTHING, faces } };
  const points = f.points.filter(point);
  if (points.length) return { mode: "point", selection: { ...NOTHING, points } };
  return null;
}

/** How many of a finding selecting it shows, in words, when its lists do not name them all. */
export function findingShown(f: Finding): string | null {
  const named = Math.max(f.edges.length, f.faces.length, f.points.length);
  return named > 0 && named < f.count ? `Selecting shows the first ${named.toLocaleString("en-US")} of ${f.count.toLocaleString("en-US")}.` : null;
}

/** The check in one line: what stops the game's file, else how many notes, else that nothing was found. */
export function reportWords(r: Report): { words: string; stops: boolean } {
  const stops = r.findings.filter((f) => f.level === "stop").length;
  const notes = r.findings.length - stops;
  const some = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  if (stops) return { words: `${some(stops, "thing stops", "things stop")} the game's file from being written${notes ? `, and there ${notes === 1 ? "is 1 note" : `are ${notes} notes`}` : ""}.`, stops: true };
  if (notes) return { words: `Nothing stops the game's file. ${some(notes, "note", "notes")} worth a look.`, stops: false };
  return { words: "Nothing found: every edge has two faces, every face looks one way, and the file takes it.", stops: false };
}

/** The edges of `after` that `before` does not have, as pairs of points for lines: what an edit would add or move,
 *  drawn over the mesh as it is. An edge is the same when both its ends are points of the same id in the same
 *  place. Three numbers a point, two points an edge. */
export function newEdges(before: SourceMesh, after: SourceMesh): Float32Array {
  const same = (id: number, at: number): boolean => {
    const was = before.pointIndex.get(id);
    if (was === undefined) return false;
    for (let k = 0; k < 3; k++) if (before.positions[was * 3 + k] !== after.positions[at * 3 + k]) return false;
    return true;
  };
  const had = new Set<string>();
  const key = (a: number, b: number) => (a < b ? `${a}:${b}` : `${b}:${a}`);
  for (let f = 0; f < before.faceIds.length; f++) {
    const [first, n] = [before.faceFirst[f]!, before.faceCount[f]!];
    for (let k = 0; k < n; k++) had.add(key(before.pointIds[before.cornerPoint[first + k]!]!, before.pointIds[before.cornerPoint[first + ((k + 1) % n)]!]!));
  }
  const out: number[] = [];
  const drawn = new Set<string>();
  for (let f = 0; f < after.faceIds.length; f++) {
    const [first, n] = [after.faceFirst[f]!, after.faceCount[f]!];
    for (let k = 0; k < n; k++) {
      const [a, b] = [after.cornerPoint[first + k]!, after.cornerPoint[first + ((k + 1) % n)]!];
      const [ia, ib] = [after.pointIds[a]!, after.pointIds[b]!];
      const name = key(ia, ib);
      if (drawn.has(name) || (had.has(name) && same(ia, a) && same(ib, b))) continue;
      drawn.add(name);
      for (const p of [a, b]) out.push(after.positions[p * 3]!, after.positions[p * 3 + 1]!, after.positions[p * 3 + 2]!);
    }
  }
  return new Float32Array(out);
}
