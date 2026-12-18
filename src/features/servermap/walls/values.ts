// The words and circles of a map's row values: an area's monsters with their levels, chase range, respawn time and
// drops, a portal's levels and where it leads. Every number is what the studio's tables gave (wallsApi `values`). Pure.
import { respawnWords } from "./cells.ts";
import type { MonsterValues, PortalValues, RowValues } from "./wallsApi.ts";

/** An area's monsters as the map view has them: how many, and the mob id. */
type Monsters = readonly (readonly [count: number, id: number])[];

const valuesOf = (values: RowValues, id: number): MonsterValues | undefined => values.monsters[String(id)];

/** One monster in words: "monster 12 x3, level 20, 1 min, chase 15". */
function monsterWords(values: RowValues, count: number, id: number): string {
  const v = valuesOf(values, id), parts = [`monster ${id} x${count}`];
  if (v?.level != null) parts.push(`level ${v.level}`);
  if (v?.exp != null) parts.push(`${v.exp} exp`);
  if (v?.respawnMs != null) parts.push(`back in ${respawnWords(v.respawnMs)}`);
  if (v?.chase != null) parts.push(`chases ${v.chase} steps`);
  return parts.join(", ");
}

/** What the pointer on an area says: its monsters' levels and values, then their drops. */
export function areaWords(values: RowValues, monsters: Monsters): string {
  const lines = monsters.map(([count, id]) => monsterWords(values, count, id));
  const drops = monsters.flatMap(([, id]) => (valuesOf(values, id)?.drops ?? []).map(([grade, rate]) => `grade ${grade} at ${rate}`));
  if (drops.length) lines.push(`drops: ${[...new Set(drops)].join(", ")}`);
  return lines.join("; ");
}

/** The levels an area's monsters span, "20" or "20-24"; null without one. */
export function levelSpan(values: RowValues, monsters: Monsters): string | null {
  const levels = monsters.flatMap(([, id]) => {
    const level = valuesOf(values, id)?.level;
    return level == null ? [] : [level];
  });
  if (!levels.length) return null;
  const low = Math.min(...levels), high = Math.max(...levels);
  return low === high ? `${low}` : `${low}-${high}`;
}

/** The widest chase range of an area's monsters, in steps; null when no table gives one. */
export function chaseOf(values: RowValues, monsters: Monsters): number | null {
  const ranges = monsters.flatMap(([, id]) => {
    const chase = valuesOf(values, id)?.chase;
    return chase == null || chase <= 0 ? [] : [chase];
  });
  return ranges.length ? Math.max(...ranges) : null;
}


/** A portal in words: its levels as the server reads them, its country, and where it leads. */
export function portalWords(p: PortalValues): string {
  const max = p.maxLevel === p.storedMax ? `${p.maxLevel}` : `${p.maxLevel} (stored ${p.storedMax})`;
  // Above 1000 the value is also the portal's id; its country is what is left.
  const kind = p.faction > 1000 ? p.faction % 1000 : p.faction, country = kind === 0 ? "any country" : `country ${kind}`;
  return `levels ${p.minLevel}-${max}, ${country}, to map ${p.map} at ${Math.trunc(p.to[0])}, ${Math.trunc(p.to[2])}`;
}

/** What the pointer on a row says past its own text: an area's monsters and drops, a portal's levels and way. */
export function hoverWords(values: RowValues | null, areas: readonly { monsters: Monsters }[], list: string, row: number): string {
  if (!values) return "";
  if (list === "monster_areas") {
    const area = areas[row];
    return area && area.monsters.length ? ` (${areaWords(values, area.monsters)})` : "";
  }
  const portal = list === "portals" ? values.portals[row] : undefined;
  return portal ? ` (${portalWords(portal)})` : "";
}
