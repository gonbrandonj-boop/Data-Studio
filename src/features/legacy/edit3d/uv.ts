// The UV view's arithmetic: where a UV lies on the drawing, which face's UVs and which single corner lie under the
// pointer, the corners that move together, and the changes of UVs the document takes (ops.rs `Op::Uv`). No React,
// no canvas.
//
// A UV is drawn as the client samples it: u to the right, v down, (0, 0) the picture's top left corner.

import type { SourceMesh } from "./wire.ts";

/** Where UVs are drawn: a UV of (u, v) is at pixel (u * scale + x, v * scale + y). */
export interface UvFrame { scale: number; x: number; y: number }
export type UV = [number, number];
/** A change of UVs: u' = m[0][0] u + m[0][1] v + m[0][2], and v' by the second row. */
export type M23 = [[number, number, number], [number, number, number]];

/** The least and most pixels a UV unit is drawn across. */
const LEAST_SCALE = 16;
const MOST_SCALE = 65_536;

export const toPixel = (f: UvFrame, uv: UV): UV => [uv[0] * f.scale + f.x, uv[1] * f.scale + f.y];
export const toUv = (f: UvFrame, x: number, y: number): UV => [(x - f.x) / f.scale, (y - f.y) / f.scale];

/** The frame that shows the picture's square (0..1) whole, in the middle of a drawing `width` by `height`. */
export function fitted(width: number, height: number, pad = 28): UvFrame {
  const scale = Math.max(Math.min(width, height) - pad * 2, LEAST_SCALE);
  return { scale, x: (width - scale) / 2, y: (height - scale) / 2 };
}

/** The frame a UV view shows once its drawing is `width` by `height`. A view its user has not placed (`own`: by the
 *  wheel or a pan) stays fitted, so the picture stands in the middle whatever size the view was told first: a toolbar
 *  that settles after the view opened once left the picture 18 pixels from where a fitted one stands, and a click
 *  aimed by the view's box chose another corner. A placed view is kept as it was put, and so is any view while a
 *  press is `held`, whose drag counts from where it began (the view is fitted when the press ends). */
export function resized(f: UvFrame | null, own: boolean, held: boolean, width: number, height: number): UvFrame | null {
  if (!(width > 0 && height > 0)) return f;
  if (f && (own || held)) return f;
  const fit = fitted(width, height);
  return f && f.scale === fit.scale && f.x === fit.x && f.y === fit.y ? f : fit;
}

/** `f` drawn `factor` times as large, the UV under pixel (x, y) staying there. */
export function zoomed(f: UvFrame, x: number, y: number, factor: number): UvFrame {
  const scale = Math.min(Math.max(f.scale * factor, LEAST_SCALE), MOST_SCALE);
  const [u, v] = toUv(f, x, y);
  return { scale, x: x - u * scale, y: y - v * scale };
}

export const uvMove = (du: number, dv: number): M23 => [[1, 0, du], [0, 1, dv]];
/** A scale by (su, sv) that leaves `c` where it is; -1 flips. */
export const uvScaleAbout = (c: UV, su: number, sv: number): M23 => [[su, 0, c[0] - su * c[0]], [0, sv, c[1] - sv * c[1]]];
/** A turn by `radians`, clockwise as drawn, that leaves `c` where it is. */
export function uvTurnAbout(c: UV, radians: number): M23 {
  const [cos, sin] = [Math.cos(radians), Math.sin(radians)];
  return [[cos, -sin, c[0] - cos * c[0] + sin * c[1]], [sin, cos, c[1] - sin * c[0] - cos * c[1]]];
}
export const uvThrough = (m: M23, uv: UV): UV => [m[0][0] * uv[0] + m[0][1] * uv[1] + m[0][2], m[1][0] * uv[0] + m[1][1] * uv[1] + m[1][2]];
export const uvIsIdentity = (m: M23): boolean => m[0][0] === 1 && m[0][1] === 0 && m[0][2] === 0 && m[1][0] === 0 && m[1][1] === 1 && m[1][2] === 0;

/** The corners (indices) of the faces `faces` (ids). `sticky`: with every other corner that is the same point at the
 *  same UV, so a face moved stays joined to the faces around it. */
export function cornersOf(m: SourceMesh, faces: number[], sticky: boolean): number[] {
  const own = new Set<number>();
  for (const id of faces) {
    const f = m.faceIndex.get(id);
    if (f === undefined) continue;
    for (let k = 0; k < m.faceCount[f]!; k++) own.add(m.faceFirst[f]! + k);
  }
  if (!sticky || !own.size) return [...own];
  const key = (c: number) => `${m.cornerPoint[c]}:${m.cornerUv[c * 2]}:${m.cornerUv[c * 2 + 1]}`;
  const held = new Set([...own].map(key));
  const out: number[] = [];
  for (let c = 0; c < m.cornerPoint.length; c++) if (own.has(c) || held.has(key(c))) out.push(c);
  return out;
}

/** Corners as the document names them: `[face id, place in the face]`. */
export function asPairs(m: SourceMesh, corners: number[]): [number, number][] {
  const wanted = new Set(corners);
  const out: [number, number][] = [];
  for (let f = 0; f < m.faceIds.length; f++) for (let k = 0; k < m.faceCount[f]!; k++) if (wanted.has(m.faceFirst[f]! + k)) out.push([m.faceIds[f]!, k]);
  return out;
}

/** A corner as the document names it, `[face id, place in the face]`, for the corner (index) `corner`; null for none. */
export function cornerPair(m: SourceMesh, corner: number): [number, number] | null {
  for (let f = 0; f < m.faceIds.length; f++) {
    const k = corner - m.faceFirst[f]!;
    if (k >= 0 && k < m.faceCount[f]!) return [m.faceIds[f]!, k];
  }
  return null;
}

/** The corner (index) the document names `[face id, place]`; null when the mesh has none such any more. */
export function cornerIndex(m: SourceMesh, pair: [number, number]): number | null {
  const f = m.faceIndex.get(pair[0]);
  return f === undefined || pair[1] < 0 || pair[1] >= m.faceCount[f]! ? null : m.faceFirst[f]! + pair[1];
}

/** The corners (indices) that are the same point at the same UV as `corner`, itself not among them: where the
 *  picture is not cut, they are one place of it. */
export function matesOf(m: SourceMesh, corner: number): number[] {
  const [point, u, v] = [m.cornerPoint[corner], m.cornerUv[corner * 2], m.cornerUv[corner * 2 + 1]];
  const out: number[] = [];
  for (let c = 0; c < m.cornerPoint.length; c++) if (c !== corner && m.cornerPoint[c] === point && m.cornerUv[c * 2] === u && m.cornerUv[c * 2 + 1] === v) out.push(c);
  return out;
}

/** What moves when `corner` does: itself and, when `sticky`, its mates ([`matesOf`]). Not sticky, it moves alone,
 *  also away from a corner at the very same place: the picture is cut there from then on. */
export const withMates = (m: SourceMesh, corner: number, sticky: boolean): number[] => (sticky ? [corner, ...matesOf(m, corner)].sort((a, b) => a - b) : [corner]);

/** The corner (index) of the faces `faces` (indices) whose UV lies nearest `uv`, no farther than `reach` UV units;
 *  null for none. Of corners at one UV, the one of the face drawn on top (the last in the file). */
export function cornerAtUv(m: SourceMesh, faces: Iterable<number>, uv: UV, reach: number): number | null {
  let [best, least] = [null as number | null, reach];
  for (const f of faces) {
    for (let k = 0; k < m.faceCount[f]!; k++) {
      const c = m.faceFirst[f]! + k;
      const far = Math.hypot(m.cornerUv[c * 2]! - uv[0], m.cornerUv[c * 2 + 1]! - uv[1]);
      if (far < least || (far === least && best !== null && c > best)) [best, least] = [c, far];
    }
  }
  return best;
}

/** A UV set to exactly (u, v); null keeps that number as it is, to the bit. */
export const uvSet = (u: number | null, v: number | null): M23 => [u === null ? [1, 0, 0] : [0, 0, u], v === null ? [0, 1, 0] : [0, 0, v]];

/** The middle of the box around the UVs of `corners`; null for none, or where a UV is no number. */
export function uvMiddle(m: SourceMesh, corners: number[]): UV | null {
  let [u0, v0, u1, v1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const c of corners) {
    const [u, v] = [m.cornerUv[c * 2]!, m.cornerUv[c * 2 + 1]!];
    if (!Number.isFinite(u) || !Number.isFinite(v)) continue;
    [u0, v0, u1, v1] = [Math.min(u0, u), Math.min(v0, v), Math.max(u1, u), Math.max(v1, v)];
  }
  return u0 <= u1 ? [(u0 + u1) / 2, (v0 + v1) / 2] : null;
}

const side = (a: UV, b: UV, p: UV) => (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
const uvAt = (m: SourceMesh, c: number): UV => [m.cornerUv[c * 2]!, m.cornerUv[c * 2 + 1]!];

/** The face (index) whose UVs hold `uv`: the last one in the file, which is the one drawn on top; null for none. */
export function faceAtUv(m: SourceMesh, uv: UV): number | null {
  for (let f = m.faceIds.length - 1; f >= 0; f--) {
    const first = m.faceFirst[f]!;
    for (let k = 1; k + 1 < m.faceCount[f]!; k++) {
      const [a, b, c] = [uvAt(m, first), uvAt(m, first + k), uvAt(m, first + k + 1)];
      const [s0, s1, s2] = [side(a, b, uv), side(b, c, uv), side(c, a, uv)];
      if ((s0 >= 0 && s1 >= 0 && s2 >= 0 && s0 + s1 + s2 > 0) || (s0 <= 0 && s1 <= 0 && s2 <= 0 && s0 + s1 + s2 < 0)) return f;
    }
  }
  return null;
}

/** The faces (indices) whose UVs all lie in the box between two UVs. */
export function facesInUvBox(m: SourceMesh, a: UV, b: UV): number[] {
  const [u0, u1, v0, v1] = [Math.min(a[0], b[0]), Math.max(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[1], b[1])];
  const out: number[] = [];
  for (let f = 0; f < m.faceIds.length; f++) {
    let inside = m.faceCount[f]! > 0;
    for (let k = 0; inside && k < m.faceCount[f]!; k++) {
      const [u, v] = uvAt(m, m.faceFirst[f]! + k);
      inside = u >= u0 && u <= u1 && v >= v0 && v <= v1;
    }
    if (inside) out.push(f);
  }
  return out;
}

/** How much of the picture's square the UVs of all faces lie outside of, in words; null when none does. */
export function outside(m: SourceMesh): string | null {
  let out = 0;
  for (let c = 0; c < m.cornerPoint.length; c++) {
    const [u, v] = uvAt(m, c);
    if (u < 0 || u > 1 || v < 0 || v > 1) out++;
  }
  return out ? `${out.toLocaleString("en-US")} of ${m.cornerPoint.length.toLocaleString("en-US")} corners have UVs outside the picture's square: the client repeats the picture there.` : null;
}
