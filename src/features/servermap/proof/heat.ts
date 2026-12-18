// Heat maps of a server map's monster areas, cell by cell over the ground: how many monsters stand in a place, their
// level, and the exp and drops an hour the area gives at most. Every number comes from the map and the tables the
// studio reads (wallsApi `values`); an area whose monsters a table does not give the value of is unknown, never
// guessed. Pure.
import type { MonsterValues, RowValues } from "../walls/wallsApi.ts";

export type HeatKind = "density" | "level" | "exp" | "drops";
/** An area as the map view has it: its box and its monsters (how many, the mob id). */
export interface HeatArea { box: { x0: number | null; z0: number | null; x1: number | null; z1: number | null }; monsters: readonly (readonly [count: number, id: number])[] }
/** Only the monsters of `level` give or take `within` levels count; null: every monster. */
export type Band = { level: number; within: number } | null;

/** The most texels along a side. */
export const MOST_CELLS = 256;
const HOUR_MS = 3_600_000;

export const HEAT_WORDS: Record<HeatKind, { name: string; unit: string; how: string }> = {
  density: { name: "Monsters", unit: "monsters in 10 x 10 steps", how: "An area's monsters spread over its box; areas that overlap add up." },
  level: { name: "Level", unit: "the monsters' level", how: "The level of an area's monsters, by how many there are of each; where areas overlap, the highest." },
  exp: { name: "Exp an hour", unit: "exp an hour at most", how: "Each monster's exp each time it comes back: the most an hour gives if every one is killed as it comes back. The server's rule for a player's level against the monster's is not in the tables, so it is not counted." },
  drops: { name: "Drops an hour", unit: "drop places rolled an hour at most", how: "Each kill rolls each drop place the monster has; a place's rate is the server's own number, whose scale is not in the tables, so places are counted, not items." },
};

/** Kills an hour of one monster, by its respawn time; null when no table gives it, 0 when it never comes back. */
function killsAnHour(v: MonsterValues | undefined): number | null {
  if (v?.respawnMs == null) return null;
  return v.respawnMs > 0 ? HOUR_MS / v.respawnMs : 0;
}

const inBand = (band: Band, level: number | null | undefined) => band === null || (level != null && Math.abs(level - band.level) <= band.within);

/** One area's value of `kind`; null when unknown (a table does not give a value it needs, or the box has none). */
export function areaHeat(kind: HeatKind, area: HeatArea, values: RowValues | null, band: Band = null): number | null {
  const { x0, z0, x1, z1 } = area.box;
  if (x0 === null || z0 === null || x1 === null || z1 === null) return null;
  const of = (id: number) => values?.monsters[String(id)];
  if (kind === "density") {
    const room = Math.abs(x1 - x0) * Math.abs(z1 - z0), count = area.monsters.reduce((n, [c]) => n + c, 0);
    return room > 0 ? (count / room) * 100 : null;
  }
  if (kind === "level") {
    let sum = 0, count = 0;
    for (const [c, id] of area.monsters) {
      const level = of(id)?.level;
      if (level == null) return null;
      (sum += level * c), (count += c);
    }
    return count ? sum / count : null;
  }
  let total = 0;
  for (const [c, id] of area.monsters) {
    const v = of(id);
    if (band !== null && v?.level == null) return null;
    if (!inBand(band, v?.level)) continue;
    const kills = killsAnHour(v), each = kind === "exp" ? v?.exp : v ? v.drops.length : null;
    if (kills === null || each == null) return null;
    total += c * kills * each;
  }
  return total;
}

/** The colour of `t` (0 to 1) on the heat ramp: blue, green, yellow, red. */
export function ramp(t: number): [number, number, number] {
  const stops: [number, number, number][] = [[40, 90, 255], [40, 200, 120], [250, 220, 60], [240, 50, 40]];
  const at = Math.max(0, Math.min(1, Number.isFinite(t) ? t : 0)) * (stops.length - 1), i = Math.min(stops.length - 2, Math.floor(at)), f = at - i;
  const a = stops[i]!, b = stops[i + 1]!;
  return [Math.round(a[0] + (b[0] - a[0]) * f), Math.round(a[1] + (b[1] - a[1]) * f), Math.round(a[2] + (b[2] - a[2]) * f)];
}

export const UNKNOWN_RGBA: readonly [number, number, number, number] = [150, 150, 150, 130];
const ALPHA = 150;

export interface Heat { cells: number; pixels: Uint8Array; low: number; high: number; unknown: number; areas: number }

/** The heat of every area of a map `size` wide as RGBA texels, `cells` along a side; where areas overlap, the sum (the
 *  highest, for levels), and unknown where any of them is. */
export function heatPixels(kind: HeatKind, size: number, areas: readonly HeatArea[], values: RowValues | null, band: Band = null): Heat {
  const cells = Math.max(1, Math.min(MOST_CELLS, Math.floor(size))), step = size / cells;
  const value = new Float64Array(cells * cells), seen = new Uint8Array(cells * cells); // 1 known, 2 unknown
  let unknown = 0;
  for (const area of areas) {
    const v = areaHeat(kind, area, values, band), { x0, z0, x1, z1 } = area.box;
    if (v === null) unknown++;
    if (x0 === null || z0 === null || x1 === null || z1 === null) continue;
    const c0 = Math.max(0, Math.floor(Math.min(x0, x1) / step)), c1 = Math.min(cells - 1, Math.ceil(Math.max(x0, x1) / step) - 1);
    const r0 = Math.max(0, Math.floor(Math.min(z0, z1) / step)), r1 = Math.min(cells - 1, Math.ceil(Math.max(z0, z1) / step) - 1);
    for (let r = r0; r <= r1; r++)
      for (let c = c0; c <= c1; c++) {
        const i = r * cells + c;
        if (v === null) seen[i] = 2;
        else {
          value[i] = kind === "level" ? Math.max(value[i]!, v) : value[i]! + v;
          seen[i] ||= 1;
        }
      }
  }
  let low = Infinity, high = -Infinity;
  for (let i = 0; i < seen.length; i++) if (seen[i] === 1) (low = Math.min(low, value[i]!)), (high = Math.max(high, value[i]!));
  if (low === Infinity) low = high = 0;
  const pixels = new Uint8Array(cells * cells * 4);
  for (let i = 0; i < seen.length; i++) {
    if (seen[i] === 2) pixels.set(UNKNOWN_RGBA, i * 4);
    else if (seen[i] === 1) pixels.set([...ramp(high > low ? (value[i]! - low) / (high - low) : 1), ALPHA], i * 4);
  }
  return { cells, pixels, low, high, unknown, areas: areas.length };
}

/** A legend number: whole past 100, else to two places. */
export function heatNumber(n: number): string {
  return Math.abs(n) >= 100 ? Math.round(n).toLocaleString("en-US") : String(Math.round(n * 100) / 100);
}
