// The load overlay: where many monsters, placed models or effects stand together, in cells of the map. No engine limit
// is assumed: a cell is marked when it is among the busiest 5% of the map's cells that hold any. Pure.
import type { WorldDoc } from "../../world/mapModel.ts";
import { ramp, type HeatArea } from "./heat.ts";

export type LoadKind = "monsters" | "models" | "effects";
export const LOAD_NAMES: Record<LoadKind, string> = { monsters: "Monsters", models: "Placed models", effects: "Effects" };
/** A cell's side, in steps. */
export const LOAD_STEP = 32;
/** The share of busy cells marked. */
export const BUSIEST = 0.05;

export interface Load { cells: number; step: number; counts: Float64Array; limit: number; busiest: { x: number; z: number; count: number }[] }

type Point = { x: number; z: number };

/** Where the client's placed models and its effects stand. */
export function clientPoints(doc: WorldDoc | null, kind: "models" | "effects"): Point[] {
  if (!doc) return [];
  if (kind === "effects") return doc.effects.map((e) => ({ x: e.position.x, z: e.position.z }));
  return [
    ...doc.placements.flatMap((l) => l.rows.map((r) => r.placement.position)),
    ...doc.objects.map((o) => o.placement.position),
    ...doc.maniRows.map((m) => m.placement.position),
  ].map((p) => ({ x: p.x, z: p.z }));
}

/** The counts of each cell of a map `size` wide, `step` steps a side: points one each, an area's monsters spread over
 *  its box. The limit is the least count of the busiest [`BUSIEST`] of the cells holding any. */
export function loadOf(size: number, points: readonly Point[], areas: readonly HeatArea[] = [], step = LOAD_STEP, most = 12): Load {
  const cells = Math.max(1, Math.round(size / step)), side = size / cells, counts = new Float64Array(cells * cells);
  const cell = (v: number) => Math.min(cells - 1, Math.max(0, Math.floor(v / side)));
  for (const p of points) if (Number.isFinite(p.x) && Number.isFinite(p.z) && p.x >= 0 && p.z >= 0 && p.x < size && p.z < size) counts[cell(p.z) * cells + cell(p.x)]! += 1;
  for (const { box, monsters } of areas) {
    const { x0, z0, x1, z1 } = box;
    if (x0 === null || z0 === null || x1 === null || z1 === null) continue;
    const lx = Math.min(x0, x1), hx = Math.max(x0, x1), lz = Math.min(z0, z1), hz = Math.max(z0, z1);
    const count = monsters.reduce((n, [c]) => n + c, 0), room = (hx - lx) * (hz - lz);
    if (!count) continue;
    if (room <= 0) {
      counts[cell(lz) * cells + cell(lx)]! += count;
      continue;
    }
    for (let r = cell(lz); r <= cell(hz); r++)
      for (let c = cell(lx); c <= cell(hx); c++) {
        const over = (Math.min(hx, (c + 1) * side) - Math.max(lx, c * side)) * (Math.min(hz, (r + 1) * side) - Math.max(lz, r * side));
        if (over > 0) counts[r * cells + c]! += (count * over) / room;
      }
  }
  const held = [...counts].filter((n) => n > 0).sort((a, b) => b - a);
  const limit = held.length ? held[Math.max(0, Math.ceil(held.length * BUSIEST) - 1)]! : Infinity;
  const busiest: Load["busiest"] = [];
  counts.forEach((n, i) => n >= limit && busiest.push({ x: ((i % cells) + 0.5) * side, z: (Math.floor(i / cells) + 0.5) * side, count: n }));
  busiest.sort((a, b) => b.count - a.count);
  return { cells, step: side, counts, limit, busiest: busiest.slice(0, most) };
}

/** The load as RGBA texels: cells at or past the limit red, the others faint by how full they are, empty ones clear. */
export function loadPixels(load: Load): Uint8Array {
  const out = new Uint8Array(load.cells * load.cells * 4), high = Math.max(...load.counts, 0);
  load.counts.forEach((n, i) => {
    if (n <= 0) return;
    if (n >= load.limit) out.set([235, 40, 40, 190], i * 4);
    else out.set([...ramp((n / (load.limit || high || 1)) * 0.66), 90], i * 4);
  });
  return out;
}
