// The rules of the database editors: which of a monster's columns are edited, what a
// monster's changes are, and which grades a Set Grade leaves to save. Pure: no React, no Tauri.
import type { Change, Compared, DbColumn, Droppers, Edit, Monster, Plan, Saved, Skill } from "../../lib/legacy/dbApi.ts";
import { pickKey } from "./dbPairs.ts";

/** Where a save's scripts are, in words (src-tauri legacy/db/save.rs `Saved`): the save's own, and the one beside it
 *  that takes the save back, which is read and run by hand. */
export function keptWords(saved: Pick<Saved, "script" | "scriptProblem" | "undo">): string {
  if (!saved.script) return `Its script was not kept: ${saved.scriptProblem}`;
  return saved.undo ? `The script is in ${saved.script}; the script that takes it back is ${saved.undo}` : `The script is in ${saved.script}; no script to take it back was kept`;
}

/** A monster's column its editor changes: not its key, not one the database numbers itself. */
export const editable = (c: DbColumn): boolean => !c.identity && c.name.toLowerCase() !== "mobid";

/** A drop place as typed, or cleared. */
export type TypedDrop = { grade: string; rate: string } | "clear";

/** The changes typed into monster `m`: each value that differs from the one read (empty stays NULL), then each drop
 *  place cleared or changed (an empty rate is 0). */
export function monsterEdits(m: Monster, typed: Record<string, string>, drops: Record<number, TypedDrop>): Edit[] {
  const values: Edit[] = m.columns.flatMap((c, i): Edit[] => {
    const now = typed[c.name];
    const was = m.values[i] ?? "";
    return now === undefined || now === was || !editable(c) ? [] : [{ kind: "value" as const, column: c.name, value: now }];
  });
  const places: Edit[] = m.drops.flatMap((d): Edit[] => {
    const t = drops[d.place];
    if (t === undefined) return [];
    if (t === "clear") return [{ kind: "clear" as const, place: d.place }];
    const [grade, rate] = [t.grade.trim(), t.rate.trim() || "0"];
    if (!grade || (grade === d.grade && rate === d.rate)) return [];
    return [{ kind: "drop" as const, place: d.place, grade, rate }];
  });
  return [...values, ...places];
}

/** The SkillID and SkillLevel typed, once both are whole numbers. */
export function skillKey(skill: string, level: string): { skill: number; level: number } | null {
  const whole = (text: string) => /^\d+$/.test(text.trim());
  return whole(skill) && whole(level) ? { skill: Number(skill), level: Number(level) } : null;
}

/** The values typed into skill level `s` that differ from those read (empty stays NULL). */
export const skillChanges = (s: Skill, typed: Record<string, string>): Change[] =>
  s.columns.flatMap((c, i) => {
    const value = typed[c.name]?.trim();
    return value === undefined || value === (s.values[i] ?? "") ? [] : [{ column: c.name, value }];
  });

/** The picks of the items `keys` whose grade now differs from the database's and can be written, after a Set Grade. */
export const gradePicks = (c: Compared, keys: readonly string[]): Set<string> => {
  const wanted = new Set(keys);
  return new Set(c.differences.filter((d) => d.column.toLowerCase() === "grade" && wanted.has(d.key) && !d.noWrite).map(pickKey));
};

/** The words after a Set Grade on `graded` items, `picked` of whose grades were picked to save: never more than were. */
export function gradedText(graded: number, picked: number): string {
  const items = `${graded} item${graded === 1 ? "" : "s"} graded in the table, one Undo step.`;
  const grades = picked ? `${picked} grade${picked === 1 ? "" : "s"} picked to save` : "No grade picked to save";
  const left = graded - picked;
  return `${items} ${grades}${left > 0 ? `; ${left} not picked: the database already holds that grade, or has no single row for the item` : ""}.`;
}

/** The words over the drop places that name `grade`: a monster counts once, however many of its places do. */
export function droppersText(grade: number, { places, more, named }: Droppers): string {
  const mobs = new Set(places.map((p) => p.mob)).size;
  if (!mobs) return `No monster drops grade ${grade}.`;
  const shown = places.length.toLocaleString("en-US");
  const who = more
    ? `More than ${shown} drop places have grade ${grade}: only the first ${shown} are shown.`
    : `${mobs} monster${mobs === 1 ? " drops" : "s drop"} grade ${grade}${places.length > mobs ? `, from ${places.length} drop places` : ""}.`;
  return `${who} Rates are as the database keeps them.${named ? "" : " Mobs has no MobName column, so monsters are shown by MobID alone."}`;
}

/** The words of the one ask before a monster's or a skill level's save. */
export const monsterConfirm = (plan: Plan): string =>
  `Save ${plan.values} change${plan.values === 1 ? "" : "s"} as ${plan.rows} statement${plan.rows === 1 ? "" : "s"} into ${plan.database}? One transaction runs and every row is read back. Any difference rolls it all back, and your values stay here.`;
