// The edits of points and faces a model document takes (studio-art edit/ops.rs `Op`), as the page asks for them, and
// what the editing view's buttons build them from. No React, no three.js.

import { moveBy, scaleAbout, turnAbout, type M34 } from "./gizmo.ts";
import type { V3 } from "./pick.ts";
import { edgesOf, facesOf, middle, pointsOf, type Mode, type Selection } from "./select.ts";
import { asPairs, cornerIndex, cornersOf, uvMiddle, uvMove, uvScaleAbout, uvSet, uvTurnAbout, withMates, type M23 } from "./uv.ts";
import type { SourceMesh } from "./wire.ts";

export type MeshOp =
  | { op: "transform"; points: number[]; m: M34; how: "move" | "turn" | "scale" }
  | { op: "extrude"; faces: number[]; by: V3 }
  | { op: "cut"; edges: [number, number][]; at: number }
  | { op: "delete"; faces: number[] }
  | { op: "weld"; points: number[]; centre: boolean }
  | { op: "flip"; faces: number[] }
  | { op: "normals"; faces: number[]; smooth: boolean }
  | { op: "uv"; corners: [number, number][]; m: M23 }
  | { op: "weights"; points: number[]; bones: V3; weights: V3 }
  | { op: "normalize"; points: number[] }
  | { op: "soft"; points: number[]; m: M34; how: "move" | "turn" | "scale"; radius: number; falloff: Falloff; joined: boolean }
  | { op: "inset"; faces: number[]; by: number; depth: number; each: boolean }
  | { op: "fill"; edges: [number, number][] }
  | { op: "face"; points: number[] }
  | { op: "bridge"; edges: [number, number][]; twist: number }
  | { op: "dissolvePoints"; points: number[] }
  | { op: "dissolveEdges"; edges: [number, number][] }
  | { op: "dissolveFaces"; faces: number[] }
  | { op: "split"; faces: number[] }
  | { op: "subdivide"; faces: number[]; cuts: number }
  | { op: "mirror"; faces: number[]; axis: 0 | 1 | 2; at: number; copy: boolean; weld: number }
  | { op: "loopCut"; edge: [number, number]; cuts: number; at: number }
  | { op: "knife"; path: KnifeAt[] }
  | { op: "slide"; rails: [number, number][]; at: number }
  | { op: "bevel"; edges: [number, number][]; width: number; segments: number }
  | { op: "edges"; edges: [number, number][]; hard: boolean };

/** How much a point at a share of the radius moves in a soft edit (edit/ops.rs `Falloff`). */
export type Falloff = "smooth" | "linear" | "sharp" | "round" | "even";
/** A place a knife cut passes: a point, or a spot `t` of the way along an edge from its first point to its second. */
export type KnifeAt = { on: "point"; point: number } | { on: "edge"; edge: [number, number]; t: number };

/** The game's item and character meshes name a vertex in 16 bits (mesh.rs). */
export const MOST_VERTICES = 65_536;
export const MOST_TRIANGLES = 200_000;

/** A number typed into a box; `none` for an empty one; null for what is no number. */
export function typed(text: string, none: number): number | null {
  const t = text.trim().replace(",", ".");
  if (!t) return none;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

/** The way the selected faces look, as one direction of length 1 in the file's axes: their corners' normals, summed.
 *  Null where they cancel out (a closed shape selected whole) or none is selected. */
export function outOf(m: SourceMesh, faces: number[]): V3 | null {
  const n = [0, 0, 0];
  for (const id of faces) {
    const f = m.faceIndex.get(id);
    if (f === undefined) continue;
    for (let k = 0; k < m.faceCount[f]!; k++) for (let a = 0; a < 3; a++) n[a]! += m.cornerNormal[(m.faceFirst[f]! + k) * 3 + a]!;
  }
  const len = Math.hypot(n[0]!, n[1]!, n[2]!);
  return len > 1e-9 ? [n[0]! / len, n[1]! / len, n[2]! / len] : null;
}

export type Asked = { op: MeshOp } | { why: string };

const none = (what: string): Asked => ({ why: `Select ${what} first.` });

/** The move, turn or scale typed into the boxes, of what is selected. Turns and scales go about its middle. */
/** `origin`: a turn and a scale go about the file's origin and not about the middle of what is selected. */
export function typedTransform(s: Selection, mode: Mode, m: SourceMesh, how: "move" | "turn" | "scale", texts: string[], axis: 0 | 1 | 2, origin = false): Asked {
  const points = pointsOf(s, mode, m);
  const mid = middle(m, points);
  if (!mid) return none("what to change");
  const about: V3 = origin ? [0, 0, 0] : mid;
  if (how === "turn") {
    const degrees = typed(texts[0] ?? "", 0);
    if (degrees === null) return { why: "The angle is no number." };
    if (degrees === 0) return { why: "A turn by 0 degrees changes nothing." };
    return { op: { op: "transform", points, m: turnAbout(about, axis, (degrees * Math.PI) / 180), how } };
  }
  const nothing = how === "move" ? 0 : 1;
  const v = [0, 1, 2].map((k) => typed(texts[k] ?? "", nothing));
  if (v.some((n) => n === null)) return { why: "A box holds what is no number." };
  const three = v as V3;
  if (three.every((n) => n === nothing)) return { why: how === "move" ? "A move by 0 changes nothing." : "A scale by 1 changes nothing." };
  if (how === "scale" && three.some((n) => n <= 0)) return { why: "A scale is above 0: a mesh is not mirrored or made flat here." };
  return { op: { op: "transform", points, m: how === "move" ? moveBy(three) : scaleAbout(about, three), how } };
}

/** The selected faces lifted by `amount` the way they look, with sides under them. */
export function extrude(s: Selection, mode: Mode, m: SourceMesh, amount: string): Asked {
  const faces = facesOf(s, mode, m);
  if (!faces.length) return none("the faces to extrude");
  const far = typed(amount, 0);
  if (far === null) return { why: "The distance is no number." };
  const out = outOf(m, faces);
  if (!out && far !== 0) return { why: "These faces look every way at once: extrude by 0, then move what was made." };
  return { op: { op: "extrude", faces, by: out ? [out[0] * far, out[1] * far, out[2] * far] : [0, 0, 0] } };
}

/** The selected edges cut in two at `at` of their length (from the end with the lower id). */
export function cut(s: Selection, mode: Mode, m: SourceMesh, at: string): Asked {
  const edges = edgesOf(s, mode, m);
  if (!edges.length) return none("the edges to cut");
  const where = typed(at, 0.5);
  if (where === null || where <= 0 || where >= 1) return { why: "Where an edge is cut is a number above 0 and below 1: 0.5 is its middle." };
  return { op: { op: "cut", edges, at: where } };
}

export function faceOp(s: Selection, mode: Mode, m: SourceMesh, what: "delete" | "flip" | "smooth" | "flat"): Asked {
  const faces = facesOf(s, mode, m);
  if (!faces.length) return none("faces");
  if (what === "delete") return { op: { op: "delete", faces } };
  if (what === "flip") return { op: { op: "flip", faces } };
  return { op: { op: "normals", faces, smooth: what === "smooth" } };
}

export function weld(s: Selection, mode: Mode, m: SourceMesh, centre: boolean): Asked {
  const points = pointsOf(s, mode, m);
  if (points.length < 2) return none("two points or more");
  return { op: { op: "weld", points, centre } };
}

/** How near the mesh is to what the game's file holds, in words; `over`: it is past it. */
export function budget(vertices: number, triangles: number): { words: string; over: boolean } {
  const n = (v: number) => v.toLocaleString("en-US");
  const over = vertices > MOST_VERTICES || triangles > MOST_TRIANGLES;
  return { words: `${n(vertices)} of ${n(MOST_VERTICES)} vertices, ${n(triangles)} of ${n(MOST_TRIANGLES)} triangles the game's file holds`, over };
}

export type UvHow = "move" | "scale" | "turn" | "flipU" | "flipV";

/** A change of the selected faces' UVs. `sticky`: corners of other faces at the same point and UV go with them.
 *  A scale, a turn and a flip go about the middle of the box around those UVs. */
export function uvAsked(s: Selection, mode: Mode, m: SourceMesh, how: UvHow, texts: string[], sticky: boolean): Asked {
  const corners = cornersOf(m, facesOf(s, mode, m), sticky);
  const about = uvMiddle(m, corners);
  if (!corners.length || !about) return none("the faces whose UVs to change");
  const pairs = asPairs(m, corners);
  if (how === "flipU") return { op: { op: "uv", corners: pairs, m: uvScaleAbout(about, -1, 1) } };
  if (how === "flipV") return { op: { op: "uv", corners: pairs, m: uvScaleAbout(about, 1, -1) } };
  if (how === "turn") {
    const degrees = typed(texts[0] ?? "", 0);
    if (degrees === null) return { why: "The angle is no number." };
    if (degrees === 0) return { why: "A turn by 0 degrees changes nothing." };
    return { op: { op: "uv", corners: pairs, m: uvTurnAbout(about, (degrees * Math.PI) / 180) } };
  }
  const nothing = how === "move" ? 0 : 1;
  const [a, b] = [typed(texts[0] ?? "", nothing), typed(texts[1] ?? "", nothing)];
  if (a === null || b === null) return { why: "A box holds what is no number." };
  if (a === nothing && b === nothing) return { why: how === "move" ? "A move by 0 changes nothing." : "A scale by 1 changes nothing." };
  if (how === "scale" && (a === 0 || b === 0)) return { why: "A scale by 0 would put every UV on one line." };
  return { op: { op: "uv", corners: pairs, m: how === "move" ? uvMove(a, b) : uvScaleAbout(about, a, b) } };
}

/** One corner's UV set to the numbers typed; an empty box keeps that number to the bit. `sticky`: the corners of
 *  other faces at the same point and UV take the same UV, so the picture stays whole there; not sticky, the corner
 *  moves alone and the picture is cut there. */
export function uvCornerAsked(m: SourceMesh, pair: [number, number], texts: string[], sticky: boolean): Asked {
  const corner = cornerIndex(m, pair);
  if (corner === null) return { why: "That corner is no longer in the model: click it again." };
  const blank = (text: string | undefined) => !(text ?? "").trim();
  const [u, v] = [blank(texts[0]) ? null : typed(texts[0]!, 0), blank(texts[1]) ? null : typed(texts[1]!, 0)];
  if ((u === null && !blank(texts[0])) || (v === null && !blank(texts[1]))) return { why: "A box holds what is no number." };
  const same = (typedNow: number | null, now: number) => typedNow === null || Math.fround(typedNow) === now;
  if (same(u, m.cornerUv[corner * 2]!) && same(v, m.cornerUv[corner * 2 + 1]!)) return { why: u === null && v === null ? "Type the U or the V the corner shall have." : "The corner has that UV already." };
  return { op: { op: "uv", corners: asPairs(m, withMates(m, corner, sticky)), m: uvSet(u, v) } };
}
