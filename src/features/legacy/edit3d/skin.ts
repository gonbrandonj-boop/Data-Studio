// A character mesh's bones and weights on the page: what the selected points follow, the edit that sets it
// (ops.rs `Op::Weights`), and how strongly each point follows one bone, as a colour. No React, no three.js.
//
// A point of a .3DC follows up to three bones, each by a weight; the three weights add up to 1 and the client does
// not make them so itself (ops.rs `weigh`). A layout 333 file stores one weight and works out the others.

import type { V3 } from "./pick.ts";
import { pointsOf, type Mode, type Selection } from "./select.ts";
import type { SourceMesh } from "./wire.ts";
import { typed, type Asked } from "./ops.ts";

/** How far from 1 the three weights may add up (ops.rs `WEIGHT_SLACK`). */
export const WEIGHT_SLACK = 1e-3;

export interface SkinSeen { bones: V3; weights: V3; /** Every selected point follows the same bones by the same weights. */ same: boolean; points: number }

/** What the points `ids` follow: the first one's bones and weights, and whether the others have the same. */
export function skinOf(m: SourceMesh, ids: number[]): SkinSeen | null {
  if (!m.skinBones || !m.skinWeights) return null;
  let first: number | null = null;
  let [same, points] = [true, 0];
  for (const id of ids) {
    const i = m.pointIndex.get(id);
    if (i === undefined) continue;
    points++;
    if (first === null) {
      first = i;
      continue;
    }
    for (let k = 0; k < 3; k++) same &&= m.skinBones[i * 3 + k] === m.skinBones[first * 3 + k] && m.skinWeights[i * 3 + k] === m.skinWeights[first * 3 + k];
  }
  if (first === null) return null;
  const at = (a: ArrayLike<number>): V3 => [a[first! * 3]!, a[first! * 3 + 1]!, a[first! * 3 + 2]!];
  return { bones: at(m.skinBones), weights: at(m.skinWeights), same, points };
}

/** The weights of the selected points set to what is typed: three bones, three weights. An empty weight is 0, and
 *  a bone with weight 0 is not followed. `even`: the weights are scaled to add up to 1 first. */
export function weightsAsked(s: Selection, mode: Mode, m: SourceMesh, boneTexts: string[], weightTexts: string[], even: boolean): Asked {
  if (m.kind !== "character") return { why: "Only a character mesh has bones and weights." };
  const points = pointsOf(s, mode, m);
  if (!points.length) return { why: "Select the points to weight first." };
  const weights = [0, 1, 2].map((k) => typed(weightTexts[k] ?? "", 0));
  if (weights.some((w) => w === null || w < 0)) return { why: "A weight is a number from 0 to 1." };
  let w = weights as V3;
  const sum = w[0] + w[1] + w[2];
  if (sum <= 0) return { why: "Give at least one bone a weight above 0." };
  if (even) w = [w[0] / sum, w[1] / sum, 1 - w[0] / sum - w[1] / sum].map((x) => Math.max(0, x)) as V3;
  else if (Math.abs(sum - 1) > WEIGHT_SLACK) return { why: `The three weights add up to ${Number(sum.toFixed(4))}: they must add up to 1. "Make them add up to 1" scales them.` };
  const bones: number[] = [];
  for (let k = 0; k < 3; k++) {
    const text = (boneTexts[k] ?? "").trim();
    const bone = text === "" ? 0 : Number(text);
    if (w[k] === 0 && k > 0) {
      bones.push(0);
      continue;
    }
    if (!Number.isInteger(bone) || bone < 0) return { why: `Bone ${k + 1} is no bone's number.` };
    if (bone >= m.bones) return { why: `Bone ${bone} is not in this mesh: it has ${m.bones} bones, numbered from 0.` };
    bones.push(bone);
  }
  return { op: { op: "weights", points, bones: bones as V3, weights: w.map((x) => Math.fround(x)) as V3 } };
}

/** What the weights the points `ids` have add up to: how many are off 1 and by how much, and how many have no
 *  ratio to keep (weights/normalize in the crate refuses those). */
export interface SumsSeen { points: number; off: number; least: number; most: number; none: number; bad: number }

/** A sum is off 1 by more than single precision leaves of three weights that were divided to add up to 1. */
const OFF_ONE = 1e-6;

export function sumsOf(m: SourceMesh, ids: number[]): SumsSeen | null {
  if (!m.skinBones || !m.skinWeights) return null;
  const seen: SumsSeen = { points: 0, off: 0, least: Infinity, most: -Infinity, none: 0, bad: 0 };
  for (const id of ids) {
    const i = m.pointIndex.get(id);
    if (i === undefined) continue;
    seen.points++;
    const w = [m.skinWeights[i * 3]!, m.skinWeights[i * 3 + 1]!, m.skinWeights[i * 3 + 2]!];
    if (w.some((x) => !Number.isFinite(x) || x < 0)) {
      seen.bad++;
      continue;
    }
    const sum = w[0]! + w[1]! + w[2]!;
    if (sum === 0) {
      seen.none++;
      continue;
    }
    [seen.least, seen.most] = [Math.min(seen.least, sum), Math.max(seen.most, sum)];
    if (Math.abs(sum - 1) > OFF_ONE) seen.off++;
  }
  return seen.points ? seen : null;
}

const count = (n: number, one: string, many: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** What "Make the weights add up to 1" would do with the selected points, in a sentence. */
export function sumsWords(s: SumsSeen): string {
  const short = (n: number) => String(Number(n.toFixed(4)));
  if (s.bad) return `${count(s.bad, "point has", "points have")} a weight that is no number from 0 up: set those by hand first.`;
  if (s.none) return `${count(s.none, "point follows", "points follow")} no bone at all (weights that add up to 0): there is no ratio to keep, so set those by hand first.`;
  if (!s.off) return `The weights of ${count(s.points, "selected point", "selected points")} add up to 1 already.`;
  const range = s.least === s.most ? short(s.least) : `${short(s.least)} to ${short(s.most)}`;
  return `${count(s.off, "of the selected points adds", "of the selected points add")} up to something else (${range}).`;
}

/** The weights the selected points have, made to add up to 1: each point keeps its bones and the ratio between its
 *  weights. What has no ratio to keep is said and nothing is asked. */
export function normalizeAsked(s: Selection, mode: Mode, m: SourceMesh): Asked {
  if (m.kind !== "character") return { why: "Only a character mesh has bones and weights." };
  const points = pointsOf(s, mode, m);
  const seen = sumsOf(m, points);
  if (!points.length || !seen) return { why: "Select the points whose weights to make add up to 1 first." };
  if (seen.bad || seen.none || !seen.off) return { why: sumsWords(seen) };
  // Only the points that are off are asked for: one that adds up to 1 already keeps its weights bit for bit (the
  // step would write its last weight anew as what is left of 1), and the step names how many it changed.
  const off = points.filter((id) => {
    const i = m.pointIndex.get(id);
    return i !== undefined && Math.abs(m.skinWeights![i * 3]! + m.skinWeights![i * 3 + 1]! + m.skinWeights![i * 3 + 2]! - 1) > OFF_ONE;
  });
  return { op: { op: "normalize", points: off } };
}

/** How strongly each point follows `bone`, 0 to 1. */
export function heatOf(m: SourceMesh, bone: number): Float32Array {
  const out = new Float32Array(m.pointIds.length);
  if (!m.skinBones || !m.skinWeights) return out;
  for (let i = 0; i < out.length; i++) for (let k = 0; k < 3; k++) if (m.skinBones[i * 3 + k] === bone) out[i]! += m.skinWeights[i * 3 + k]!;
  return out;
}

/** A weight as a colour, each part 0 to 1: dark blue for none, through green and yellow, to red for all. */
export function heatColour(w: number): V3 {
  const t = Math.min(Math.max(w, 0), 1);
  const stops: [number, V3][] = [[0, [0.09, 0.13, 0.36]], [0.25, [0.1, 0.55, 0.75]], [0.5, [0.25, 0.75, 0.3]], [0.75, [0.95, 0.85, 0.2]], [1, [0.9, 0.2, 0.15]]];
  for (let i = 1; i < stops.length; i++) {
    const [[t0, a], [t1, b]] = [stops[i - 1]!, stops[i]!];
    if (t === t1) return b;
    if (t < t1) return [0, 1, 2].map((k) => a[k]! + ((b[k]! - a[k]!) * (t - t0)) / (t1 - t0)) as V3;
  }
  return stops[stops.length - 1]![1];
}

/** The bones offered to be shown as colours: those used, and the one shown now, also when no point follows it any more. */
export const bonesOffered = (used: { bone: number; points: number }[], shown: number | null): { bone: number; points: number }[] =>
  shown === null || used.some((b) => b.bone === shown) ? used : [...used, { bone: shown, points: 0 }].sort((a, b) => a.bone - b.bone);

/** The bones any point follows, with how many points follow each, by number. */
export function bonesUsed(m: SourceMesh): { bone: number; points: number }[] {
  const count = new Map<number, number>();
  if (!m.skinBones || !m.skinWeights) return [];
  for (let i = 0; i < m.pointIds.length; i++) {
    const seen = new Set<number>();
    for (let k = 0; k < 3; k++) if (m.skinWeights[i * 3 + k]! > 0) seen.add(m.skinBones[i * 3 + k]!);
    seen.forEach((b) => count.set(b, (count.get(b) ?? 0) + 1));
  }
  return [...count].map(([bone, points]) => ({ bone, points })).sort((a, b) => a.bone - b.bone);
}
