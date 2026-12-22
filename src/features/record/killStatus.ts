// A faction's blessing levels in its record editor (BlessingLadder.tsx): the levels as a ladder, what each adds over the
// one before, and what is wrong with their order. The file is `Character\KillStatus.SData` (sdata/kill_status.rs): two
// factions, each a list of levels with the blessing a level needs and 27 bonuses (forms.ts `BLESSINGS`, sysmsg 5127 to
// 5153). A level's place is its slot; the first is the level without a blessing; the blessing needed goes up. Whether a
// bonus may go down from one level to the next is not the file's rule: it is said as something to look at. Pure.

import type { Step } from "../../lib/api";
import type { Get } from "./form.ts";

export const LEVELS: Step[] = ["levels"];
/** A level as the draft has it: `bonuses[k]` is the bonus of type k + 1. */
export type Level = { step: Step; bless: number; slot: number; bonuses: number[] };

/** The levels at `path`, rows `steps`, with `count` bonuses each. */
export const levelsOf = (path: Step[], steps: Step[], get: Get, count: number): Level[] =>
  steps.map((step) => {
    const n = (...at: Step[]) => Number(get([...path, step, ...at]) ?? 0);
    return { step, bless: n("bless_value"), slot: n("slot"), bonuses: Array.from({ length: count }, (_, k) => n("bonuses", k + 1)) };
  });

/** What level `at` gives more (or less) than the level before, by the bonus's place; the first level beside nothing. */
export function added(levels: Level[], at: number): { bonus: number; by: number }[] {
  const now = levels[at], before = levels[at - 1];
  if (!now) return [];
  return now.bonuses.flatMap((n, bonus) => {
    const by = n - (before?.bonuses[bonus] ?? 0);
    return by === 0 ? [] : [{ bonus, by }];
  });
}

/** "+5 SP recovery at rest, -2 STR". */
export const addedWords = (parts: { bonus: number; by: number }[], names: readonly string[]): string =>
  parts.map((p) => `${p.by > 0 ? "+" : "-"}${Math.abs(p.by)} ${names[p.bonus] ?? `bonus ${p.bonus + 1}`}`).join(", ");

/** What is wrong with level `at`, most serious first. */
export function levelNotes(levels: Level[], at: number, names: readonly string[]): string[] {
  const now = levels[at]!, before = levels[at - 1];
  const notes: string[] = [];
  if (now.slot !== at) notes.push(`Its slot says ${now.slot}: a level's place is its slot, and this is place ${at}`);
  if (!before) {
    if (now.bless !== 0) notes.push(`The first level is the one without a blessing: it needs ${now.bless}`);
    return notes;
  }
  if (now.bless < before.bless) notes.push(`Needs less blessing (${now.bless}) than the level before (${before.bless}): the blessing needed goes up`);
  else if (now.bless === before.bless) notes.push(`Needs the same blessing as the level before (${now.bless}): a gap of nothing`);
  const down = added(levels, at).filter((p) => p.by < 0);
  if (down.length > 0) notes.push(`Lower than the level before: ${addedWords(down, names)}`);
  return notes;
}

/** The levels in one line. */
export function ladderSummary(levels: Level[], names: readonly string[]): string {
  const wrong = levels.filter((_, i) => levelNotes(levels, i, names).length > 0).length;
  const top = levels.at(-1)?.bless ?? 0;
  return `${levels.length} ${levels.length === 1 ? "level" : "levels"}, up to a blessing of ${top}${wrong === 0 ? "; in order" : `; ${wrong} ${wrong === 1 ? "level has" : "levels have"} something to look at`}`;
}

/** How much more blessing level `at` needs than the level before; 0 for the first. */
export const stepOf = (levels: Level[], at: number): number => (at === 0 ? 0 : levels[at]!.bless - levels[at - 1]!.bless);
