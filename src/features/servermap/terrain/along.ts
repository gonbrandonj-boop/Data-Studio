// Models along a line (the Road tool's "Models along the line"): fence and wall pieces, a bridge's deck, rows of
// decorations. A line through the clicked points, straight or curved, is walked in equal steps; at each step stands a
// place of the rule's model (or of one of its group), beside the line or on it, turned along it, across it or at
// random, on the ground or on a deck that runs straight from the line's first height to its last. The places are a
// rule's (`GroundSpot`), so the save writes them as rows as it does a foliage rule's (map_edit_ground.rs `rule`). The
// same points, settings and seed give the same places. Pure.

import type { GroundSpot } from "../../../lib/legacy/groundApi";
import { MOST_PLACES, owed, randomOf } from "./scatter.ts";
import { splinePath } from "./sculpt.ts";

/** Which side of the line the places stand on, seen along it from its first point. */
export type Side = "middle" | "left" | "right" | "both";
/** How a place is turned: its forward along the line, across it (to the left; a place on the right side is turned
 *  half way round, so both sides face away from the line), or at random. */
export type Facing = "along" | "across" | "random";

export interface AlongRule {
  points: readonly (readonly [number, number])[];
  /** The line is the curve through the points, not the straight stretches between them. */
  curved: boolean;
  /** Units from one place to the next, along the line. */
  step: number;
  side: Side;
  /** Units from the line to a place beside it. */
  offset: number;
  facing: Facing;
  /** Degrees more, for a model whose length is not along its own forward. */
  turnBy: number;
  /** The places stand on a deck straight from the height of the line's first point to its last (a bridge). */
  level: boolean;
  /** Units above the ground, or above the deck. */
  lift: number;
  /** Units a place is moved at random, any way (a row of decorations that is not ruler straight). */
  jitter: number;
  /** A place at the line's very end too, when the last step falls short of it. */
  ends: boolean;
  seed: number;
  /** One for each model of a group; none or one: every place is of the rule's own model. */
  weights?: readonly number[];
  /** The group's models one after the other along the line (post, panel, post, panel) instead of by their weights;
   *  on both sides, the two places of a step are of the same model. */
  inTurn?: boolean;
}

/** The fewest units between two places: a smaller step is taken as this. */
export const LEAST_STEP = 0.25;
/** A curve is walked in steps this fine. */
const FINE = 0.5;

/** The line as straight stretches: the points themselves, or the curve through them walked finely. */
export function pathOf(points: readonly (readonly [number, number])[], curved: boolean): [number, number][] {
  const own = points.map(([x, z]): [number, number] => [x, z]);
  return curved && own.length > 2 ? splinePath(own, FINE).map(([x, z]): [number, number] => [x, z]) : own;
}

/** How long `path` is. */
export const lengthOf = (path: readonly (readonly [number, number])[]) => path.slice(1).reduce((sum, q, i) => sum + Math.hypot(q[0] - path[i]![0], q[1] - path[i]![1]), 0);

/** The points of a curve through `points` that a line keeps: the curve walked so that it has at most `most` points,
 *  the clicked ones among them. Two points, or none: as they are. */
export function curvedPoints(points: readonly (readonly [number, number])[], most: number): [number, number][] {
  if (points.length < 3) return points.map(([x, z]): [number, number] => [x, z]);
  const long = lengthOf(pathOf(points, true)), between = Math.max(0, Math.floor((most - points.length) / (points.length - 1)));
  // Each stretch is cut in the same number of parts, as many as fit and as the curve's length asks for (one every 4 units).
  const parts = Math.max(1, Math.min(between + 1, Math.ceil(long / (points.length - 1) / 4)));
  const fine = splinePath(points.map(([x, z]): [number, number] => [x, z]), FINE), out: [number, number][] = [];
  for (let i = 0; i < points.length - 1; i++) {
    out.push([Math.fround(points[i]![0]), Math.fround(points[i]![1])]);
    for (let k = 1; k < parts; k++) {
      // The step of the fine walk nearest this far along the stretch.
      const want = i + k / parts;
      let best = fine[0]!;
      for (const f of fine) if (Math.abs(f[2] - want) < Math.abs(best[2] - want)) best = f;
      out.push([Math.fround(best[0]), Math.fround(best[1])]);
    }
  }
  const last = points[points.length - 1]!;
  out.push([Math.fround(last[0]), Math.fround(last[1])]);
  return out;
}

/** One step of a walk: where it is, the way the line runs there (radians, 0 towards +z, as a place's turn), and how far
 *  along the line it is. */
export interface Step { x: number; z: number; way: number; at: number }

/** `path` walked from its first point in steps of `step` units by its length; `ends`: its last point too, when the last
 *  step falls more than a tenth of a step short of it. */
export function walk(path: readonly (readonly [number, number])[], step: number, ends: boolean): Step[] {
  const out: Step[] = [], each = Math.max(LEAST_STEP, step), long = lengthOf(path);
  if (path.length < 2 || !(long > 0)) return out;
  let done = 0, next = 0, way = 0;
  for (let i = 0; i < path.length - 1 && out.length <= MOST_PLACES; i++) {
    const [ax, az] = path[i]!, [bx, bz] = path[i + 1]!, len = Math.hypot(bx - ax, bz - az);
    if (!(len > 0)) continue;
    way = Math.atan2(bx - ax, bz - az);
    for (; next <= done + len + 1e-6 && out.length <= MOST_PLACES; next += each) {
      const t = Math.min(1, Math.max(0, (next - done) / len));
      out.push({ x: ax + (bx - ax) * t, z: az + (bz - az) * t, way, at: next });
    }
    done += len;
  }
  const end = path[path.length - 1]!, last = out[out.length - 1];
  if (ends && last && long - last.at > each / 10) out.push({ x: end[0], z: end[1], way, at: long });
  return out;
}

/** The places `rule` makes along its line, on the ground `floor` gives (null: off the field, and no place there). */
export function alongLine(rule: AlongRule, floor: (x: number, z: number) => number | null): GroundSpot[] {
  const path = pathOf(rule.points, rule.curved), steps = walk(path, rule.step, rule.ends), out: GroundSpot[] = [];
  if (!steps.length) return out;
  const random = randomOf(rule.seed), group = (rule.weights?.length ?? 0) > 1 ? rule.weights! : null;
  const taking = group ? group.map((w, k) => (Math.max(0, w || 0) > 0 ? k : -1)).filter((k) => k >= 0) : [];
  const shares = new Array<number>(group?.length ?? 1).fill(0);
  const long = lengthOf(path), first = path[0]!, end = path[path.length - 1]!;
  const from = floor(first[0], first[1]), to = floor(end[0], end[1]);
  const sides: number[] = rule.side === "middle" ? [0] : rule.side === "left" ? [1] : rule.side === "right" ? [-1] : [1, -1];
  const more = (rule.turnBy * Math.PI) / 180;
  for (const [n, s] of steps.entries()) {
    for (const side of sides) {
      // Numbers are drawn for every place, used or not, so that a setting changed moves no other place.
      const [r1, r2, r3, r4] = [random(), random(), random(), random()];
      if (out.length >= MOST_PLACES) return out;
      // To the left of the way the line runs, seen from above with +z up and +x to the right (a line running to +z
      // has -x on its left).
      const lx = -Math.cos(s.way), lz = Math.sin(s.way), by = side * Math.max(0, rule.offset);
      const j = Math.max(0, rule.jitter), ja = r1 * Math.PI * 2, jr = j * Math.sqrt(r2);
      const x = s.x + lx * by + Math.sin(ja) * jr, z = s.z + lz * by + Math.cos(ja) * jr;
      const ground = floor(x, z);
      if (ground === null) continue;
      const facing = rule.facing === "random" ? r3 * Math.PI * 2 : s.way - (rule.facing === "across" ? Math.PI / 2 : 0) + (side < 0 ? Math.PI : 0);
      const deck = rule.level && from !== null && to !== null ? from + (to - from) * (long > 0 ? s.at / long : 0) - ground : 0;
      const of = !group ? 0 : rule.inTurn && taking.length ? taking[n % taking.length]! : owed(group, shares, r4);
      shares[of]!++;
      const turn = Math.atan2(Math.sin(facing + more), Math.cos(facing + more));
      out.push({ x: Math.fround(x), z: Math.fround(z), lift: Math.fround(deck + rule.lift), turn: Math.fround(turn), hand: false, ...(of > 0 ? { of } : {}) });
    }
  }
  return out;
}

/** What a kind of line is laid with when its button is pressed: how wide, and how far below the ground (above: under 0). */
export const LINE_KINDS = {
  road: { label: "Road", width: 12, depth: 0.5 },
  path: { label: "Path", width: 4, depth: 0.2 },
  river: { label: "River", width: 16, depth: 4 },
} as const;
export type LineKind = keyof typeof LINE_KINDS;

/** What a kind of models along a line begins with: the settings its button sets (each can be changed after). */
export const ALONG_KINDS = {
  fence: { label: "Fence", step: 4, side: "middle", offset: 0, facing: "along", level: false, jitter: 0, ends: true },
  wall: { label: "Wall", step: 8, side: "middle", offset: 0, facing: "along", level: false, jitter: 0, ends: true },
  bridge: { label: "Bridge", step: 8, side: "middle", offset: 0, facing: "along", level: true, jitter: 0, ends: true },
  row: { label: "Row of decorations", step: 12, side: "both", offset: 8, facing: "across", level: false, jitter: 0, ends: false },
} as const satisfies Record<string, { label: string; step: number; side: Side; offset: number; facing: Facing; level: boolean; jitter: number; ends: boolean }>;
export type AlongKind = keyof typeof ALONG_KINDS;
