// "Scale several columns" on the monsters' table, the server's half: EXP, gold and drop rates are only in the old
// server's database, so their scaled values are kept as Quick edit keeps typed ones (review/serverDrafts.ts) and wait
// for Review changes. Nothing is sent from here. The arithmetic is exact, in whole numbers, and rounds as the client's
// half does (session/scale.rs `times`). Pure.
import type { Monster } from "../../lib/legacy/dbApi.ts";
import { editable, type TypedDrop } from "../legacy/dbEdits.ts";
import type { ServerDraft } from "../review/serverDrafts.ts";
import type { Rounding } from "./scale.ts";

/** So many monsters are read and scaled at once: each is read from the database on its own. */
export const MOST_MONSTERS = 300;
/** What the dialog ticks for a monster's drop rates. */
export const RATES = "drop rates";

/** `columns`: columns of Mobs; `rates`: the rate of every drop place in use. */
export interface ServerScale { columns: string[]; rates: boolean; percent: string; rounding: Rounding }

/** One value as it changes: what the database (or a value typed before) holds, and what it becomes. */
export interface ServerChange { mob: number; name: string; what: string; was: string; now: string }

const WHOLE = /^-?\d{1,18}$/;

/** A percent as a fraction of whole numbers ("112.5" is 1125 / 1000); null: not a percent above 0 (scale.ts `percentOf`). */
export function fractionOf(percent: string): [bigint, bigint] | null {
  const m = /^(\d{1,6})(?:\.(\d{1,4}))?$/.exec(percent.trim());
  if (!m) return null;
  const part = m[2] ?? "";
  const num = BigInt(`${m[1]}${part}`);
  return num === 0n ? null : [num, 100n * 10n ** BigInt(part.length)];
}

/** `value` times the fraction as a whole number, and whether it had to be rounded. */
export function times(value: bigint, [num, den]: [bigint, bigint], rounding: Rounding): { value: bigint; rounded: boolean } {
  const exact = value * num;
  const rest = exact % den;
  if (rest === 0n) return { value: exact / den, rounded: false };
  const toward0 = exact / den;
  const away = toward0 + (exact > 0n ? 1n : -1n);
  const larger = exact > 0n ? away : toward0;
  const smaller = exact > 0n ? toward0 : away;
  const half = (rest < 0n ? -rest : rest) * 2n >= den;
  return { value: rounding === "down" ? smaller : rounding === "up" ? larger : half ? away : toward0, rounded: true };
}

/** The columns of Mobs a scale may change: whole numbers the client's table has no column for (`paired` names the
 *  others), in the database's order. */
export function serverNumbers(m: Monster, paired: readonly string[]): string[] {
  const taken = new Set(paired.map((c) => c.toLowerCase()));
  return m.columns.flatMap((c, i) => (editable(c) && !taken.has(c.name.toLowerCase()) && WHOLE.test(m.values[i] ?? "") ? [c.name] : []));
}

/** A drop place in use: it has a row and names a grade. */
const used = (grade: string | null): grade is string => grade !== null && grade.trim() !== "" && grade.trim() !== "0";

/** `d` with the scale over it, and what that changes. A value typed before is what is scaled; a value that is no whole
 *  number, a place not in use and a place cleared before are left, and `left` counts the first of these. */
export function scaled(d: ServerDraft, scale: ServerScale): { draft: ServerDraft; changes: ServerChange[]; rounded: number; left: number } {
  const fraction = fractionOf(scale.percent);
  if (!fraction) throw new Error(`"${scale.percent}" is not a percent`);
  const [typed, drops] = [{ ...d.typed }, { ...d.drops }];
  const changes: ServerChange[] = [];
  let [rounded, left] = [0, 0];
  const next = (was: string): string | null => {
    if (!WHOLE.test(was.trim())) return (left += 1), null;
    const r = times(BigInt(was.trim()), fraction, scale.rounding);
    const now = r.value.toString();
    if (now === was.trim()) return null;
    rounded += Number(r.rounded);
    return now;
  };
  for (const column of scale.columns) {
    const at = d.monster.columns.findIndex((c) => c.name.toLowerCase() === column.toLowerCase());
    if (at < 0 || !editable(d.monster.columns[at]!)) {
      left += 1;
      continue;
    }
    const name = d.monster.columns[at]!.name;
    const was = typed[name] ?? d.monster.values[at] ?? "";
    const now = next(was);
    if (now === null) continue;
    typed[name] = now;
    changes.push({ mob: d.mob, name: d.name, what: name, was, now });
  }
  for (const place of scale.rates ? d.monster.drops : []) {
    const before: TypedDrop | undefined = drops[place.place];
    if (before === "clear") continue;
    const grade = before?.grade ?? place.grade;
    if (!used(grade)) continue;
    const was = before?.rate ?? place.rate ?? "0";
    const now = next(was);
    if (now === null) continue;
    drops[place.place] = { grade, rate: now };
    changes.push({ mob: d.mob, name: d.name, what: `Drop place ${place.place} (grade ${grade})`, was, now });
  }
  return { draft: { ...d, typed, drops }, changes, rounded, left };
}

const count = (n: number, one: string, many: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** One line for what a scale changes on the server. */
export function serverLine(monsters: number, changes: number, rounded: number, left: number): string {
  const of = count(monsters, "monster", "monsters");
  const not = left ? ` ${count(left, "value is", "values are")} not a whole number and stay.` : "";
  if (changes === 0) return `${of} read from the database: no value would change.${not}`;
  return `${of} read from the database: ${count(changes, "value changes", "values change")}${rounded ? `, ${rounded.toLocaleString("en-US")} of them rounded` : ""}.${not} Kept, they wait in Review changes; nothing is sent from here.`;
}

/** Why the server's half cannot be asked for; null: it can. */
export function serverWhy(rows: number, connected: boolean, ticked: number): string | null {
  if (!connected) return "Connect the server's database first (Databases, in the client's list).";
  if (ticked === 0) return "Tick EXP, another of the server's columns, or the drop rates.";
  if (rows === 0) return "No row is in the range.";
  if (rows > MOST_MONSTERS) return `${rows.toLocaleString("en-US")} monsters are in the range: at most ${MOST_MONSTERS} are scaled on the server at once. Narrow the range or the selection.`;
  return null;
}
