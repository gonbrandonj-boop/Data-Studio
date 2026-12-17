// The words of the windows on an old server's monsters (MonsterScript.tsx, MonsterCompare.tsx). Pure: no React, no Tauri.
import type { Compared, Differs, Script, ScriptForm, Unfit } from "../../lib/legacy/monsterExApi.ts";

const count = (n: number, one: string): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : `${one}s`}`;

/** What the script does, before it is written. */
export function scriptText(form: ScriptForm, { counts: c }: Script): string {
  if (form !== "changes") return `It empties Mobs and MobItems first, every row of them, and then writes ${count(c.added, "monster")} and ${count(c.places, "drop place")}. Monsters that are only in the database are gone after it.`;
  if (isNothing({ counts: c })) return "Nothing differs: there is no script to save.";
  const parts = [c.changed && `changes ${count(c.changed, "monster")}`, c.places && `changes ${count(c.places, "drop place")}`, c.added && `adds ${count(c.added, "monster")}`, c.removed.length && `removes ${count(c.removed.length, "monster")}`].filter(Boolean);
  return `It ${parts.join(", ")}. Every other row stays as the server has it.`;
}

export const isNothing = ({ counts: c }: Pick<Script, "counts">): boolean => !c.added && !c.changed && !c.places && !c.removed.length;

export const removedText = (removed: [number, string][]): string => removed.map(([id, name]) => `${id} ${name}`.trim()).join(", ");

/** The numbers of the database a new file has no room for. */
export function unfitText(unfit: Unfit[]): string {
  const below = unfit.some((u) => u.server.startsWith("-"));
  const are = unfit.length === 1 ? "is" : "are";
  return `${count(unfit.length, "value")} ${are} too large ${below ? "or too small " : ""}for this file.`;
}

/** Why a number does not fit, when one is above what two bytes hold. */
export const twoBytesText = (unfit: Unfit[]): string | null =>
  unfit.some((u) => u.file === 65535) ? "The file gives these values two bytes, at most 65,535. shStudio writes such numbers cut off without saying so: 90,000 becomes 24,464." : null;

export const differsKey = (d: Pick<Differs, "row" | "column">): string => `${d.row}\n${d.column}`;

export function comparedWords(c: Compared): string {
  const shown = c.differences.length;
  const all = c.total === 0 ? "nothing differs" : `${count(c.total, "value")} ${c.total === 1 ? "differs" : "differ"}${shown < c.total ? `, the first ${shown.toLocaleString("en-US")} shown` : ""}`;
  return `${count(c.both, "monster")} in both: ${all}.`;
}

/** What a script since the table was opened leaves out, and how to get it in. */
export const CATCH_UP = "Changes you saved before you opened it are not in it. To get those too, choose the file as the server has it under “Another file…”. What the database has otherwise is shown by “Compare with the client or the database…” in the ... menu.";

/** The monsters one side lacks: the first of them named. */
export function onlyWords(names: string[], total: number, where: string): string | null {
  if (!total) return null;
  const more = total - names.length;
  return `Only in ${where} (${total.toLocaleString("en-US")}): ${names.join(", ")}${more > 0 ? ` and ${more.toLocaleString("en-US")} more` : ""}`;
}
