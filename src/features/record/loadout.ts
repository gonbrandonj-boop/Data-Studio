// "Try a loadout" (Direction D v31's dock under Properties' head): a test character set against what an item asks of
// who uses it, as its form holds it (item.ts: required level, faction, lowest mode, the six classes), for the row as it
// was last saved and as it is now. It answers one question while editing: can a character who could use the item
// before still use it. Pure: no React.
//
// The comparisons are the form's own reading of those four values (a level and a mode the character must reach, a
// faction that names its races, a class that is switched on). The game's own check was not read from the client for
// this: the verdict is what the row's values say, and the dock says so.

import type { ColumnView, RowView } from "../../lib/api";
import { numberOf, pagesOf } from "../lineup/rules.ts";
import type { Field } from "./form.ts";
import { CLASSES, FACTIONS, MODES } from "./item.ts";

export const RACES = ["Human", "Elf", "Deatheater", "Vail"] as const;
/** The races an item's faction value names (item.ts `FACTIONS`: 0 Human … 6 Everyone). */
const ADMITS: Readonly<Record<number, readonly number[]>> = { 0: [0], 1: [1], 2: [0, 1], 3: [2], 4: [3], 5: [2, 3], 6: [0, 1, 2, 3] };

/** What an item asks of who uses it. */
export interface Needs { level: number; faction: number; mode: number; classes: boolean[] }
/** The test character. `race`: an index of `RACES`; `job`: of `CLASSES`; `mode`: of `MODES`. */
export interface Tester { level: number; race: number; job: number; mode: number }
/** The form's field a reason is about: where the dock sends the keyboard. */
export type Part = "Required level" | "Faction" | "Lowest mode" | "Classes";
export interface Reason { part: Part; says: string }

const whole = (text: string | undefined): number | null => (text !== undefined && /^\d+$/.test(text) ? Number(text) : null);

/** What the row asks, read through `read` (the row as it is, or as it was saved); null where the form has no level, no
 *  faction or not its six classes (a gem's form says what it fits instead). A row with no mode asks for none. */
export function needsOf(fields: readonly Field[], read: (f: Field) => string | undefined): Needs | null {
  const of = (label: string): number | null => {
    const f = fields.find((x) => x.label === label && x.control !== "flag");
    return f ? whole(read(f)) : null;
  };
  const level = of("Required level"), faction = of("Faction");
  const flags = CLASSES.map((label) => fields.find((f) => f.label === label && f.control === "flag"));
  if (level === null || faction === null || flags.some((f) => !f || read(f) === undefined)) return null;
  return { level, faction, mode: of("Lowest mode") ?? 0, classes: flags.map((f) => (read(f!) ?? "0") !== "0") };
}

/** A class as the character's side calls it: "Fighter" of the Light, "Warrior" of the Fury. */
export const jobName = (job: number, race: number): string => (CLASSES[job] ?? "").split(" / ")[race >= 2 ? 1 : 0] ?? "";
const named = (options: readonly (readonly [number, string])[], n: number): string => options.find(([v]) => v === n)?.[1] ?? String(n);

/** Why the character cannot use an item that asks `needs`: empty when it can. A faction number the form has no name
 *  for keeps nobody out here: what it means is not known. */
export function blocks(needs: Needs, t: Tester): Reason[] {
  const out: Reason[] = [];
  if (t.level < needs.level) out.push({ part: "Required level", says: `Needs level ${needs.level}` });
  if (!needs.classes[t.job]) out.push({ part: "Classes", says: `Not for ${jobName(t.job, t.race)}` });
  const races = ADMITS[needs.faction];
  if (races && !races.includes(t.race)) out.push({ part: "Faction", says: `${named(FACTIONS, needs.faction)} only` });
  if (t.mode < needs.mode) out.push({ part: "Lowest mode", says: `Needs ${named(MODES, needs.mode)} mode` });
  return out;
}

const within = (n: number, most: number): number => Math.max(0, Math.min(most, n));
/** A character that can use an item asking `needs`: its level and mode, the first race of its faction, the first of
 *  its classes. One that asks for no class gets the first there is, and stays kept out by it. */
export function fitting(needs: Needs): Tester {
  const job = needs.classes.indexOf(true);
  return { level: Math.max(1, needs.level), race: ADMITS[needs.faction]?.[0] ?? 0, job: job < 0 ? 0 : job, mode: within(needs.mode, MODES.length - 1) };
}

/** The dock's one line: a level that changed is said first, then whether the character can use the row as it is now.
 *  `risk`: it could use the saved row and cannot use this one. */
export function verdict(saved: Needs, now: Needs, t: Tester): { text: string; risk: boolean; reasons: Reason[] } {
  const reasons = blocks(now, t);
  const text = saved.level !== now.level ? `Lv ${saved.level} → ${now.level}` : reasons.length === 0 ? "Eligible" : "Restricted";
  return { text, risk: blocks(saved, t).length === 0 && reasons.length > 0, reasons };
}

/** The numbers set side by side under the character, where the row has them. */
export const MEASURED = ["Required level", "Min attack", "Max attack", "Lapis slots", "Purchasing price", "Selling price"];
export interface Measure { label: string; saved: string; now: string; change: string }
/** Each of `MEASURED` the row has: what it was saved as, what it is, and by how much it moved ("" when it did not). */
export function measures(fields: readonly Field[], now: (f: Field) => string | undefined, saved: (f: Field) => string | undefined): Measure[] {
  return MEASURED.flatMap((label): Measure[] => {
    const f = fields.find((x) => x.label === label);
    const a = f && saved(f), b = f && now(f);
    if (!f || a === undefined || b === undefined) return [];
    const by = whole(a) !== null && whole(b) !== null ? Number(b) - Number(a) : 0;
    return [{ label, saved: a, now: b, change: by === 0 ? "" : `${by > 0 ? "+" : "−"}${Math.abs(by).toLocaleString("en-US")}` }];
  });
}

/** The Lineup's number each measured field is (lineup/rules.ts): what the rows of the row's kind are read by. */
const PEER: Record<string, string> = { "Required level": "required_level", "Min attack": "attack", "Max attack": "attack_most", "Lapis slots": "slots", "Purchasing price": "record4c", "Selling price": "record50" };
/** The highest each measured number reaches among `rows`, by the field's label. A row the client has no name for
 *  ("???") is no record to stand against (as in Balance); a number none of them has is left out. */
export function peerTops(schemaId: string, rows: readonly RowView[], columns: ColumnView[]): Map<string, number> {
  const stats = pagesOf(schemaId).flatMap((p) => p.stats);
  const out = new Map<string, number>();
  for (const label of MEASURED) {
    const stat = stats.find((s) => s.id === PEER[label]);
    if (!stat) continue;
    let top: number | null = null;
    for (const r of rows) {
      if (r.namePlaceholder) continue;
      const v = stat.of((key) => numberOf(r, columns, key));
      if (v !== null && (top === null || v > top)) top = v;
    }
    if (top !== null) out.set(label, top);
  }
  return out;
}
/** How long a number's bar is, in percent of `top` (the highest among the row's kind, and never under the row's own
 *  two numbers); 0 for text that is no whole number, or where nothing is above 0. */
export function meterOf(value: string, top: number): number {
  const n = whole(value);
  return n === null || top <= 0 ? 0 : Math.min(100, Math.round((n / top) * 100));
}

/** How far the dock's level slider reaches at least; it grows to any level the row asks or the character has. A
 *  length for the slider only: no server's highest level is read from it. */
export const LEVEL_SCALE = 80;
export const levelMost = (saved: Needs, now: Needs, t: Tester): number => Math.max(LEVEL_SCALE, saved.level, now.level, t.level);
