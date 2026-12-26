// "Balance by level" (Direction D v31's `Balance6`, opened by "Adjust" on the Balance tab): one number of many rows
// changed by a percent that follows their level. Five points stand over the levels of the rows, each from 50 % less
// to 50 % more; between two points the percent goes in a straight line, and each row's new value is its own times
// that, rounded. Here: the curve, what each row would get and why a row is left as it is, and the parts written
// as one change of the table (`table_edit_rows`, session/rows_edit.rs). Pure.

import type { ColumnView, FieldEdit, RowView, Step } from "../../lib/api.ts";
import { numberOf, type Stat } from "../lineup/rules.ts";
import { rangeOf } from "../table/numbers.ts";
import { levelKeyOf, metricsOf } from "./balanceRules.ts";

/** The points of the curve, first level to last: percent, whole, -50 to 50. */
export type Points = readonly [number, number, number, number, number];
export const FLAT: Points = [0, 0, 0, 0, 0];
export const MOST = 50;
/** The reference's four shapes (balance6.jsx `presets`). */
export const PRESETS: readonly (readonly [string, Points])[] = [
  ["Flat", FLAT],
  ["Early boost", [25, 18, 8, 0, 0]],
  ["Midgame boost", [0, 12, 26, 12, 0]],
  ["Late boost", [0, 0, 8, 18, 28]],
];
export const samePoints = (a: Points, b: Points): boolean => a.every((v, i) => v === b[i]);
/** The curve with point `at` put at `value`: whole, and never beyond 50 % either way. A value that is no number moves nothing. */
export function pointPut(points: Points, at: number, value: number): Points {
  const to = Number.isFinite(value) ? Math.max(-MOST, Math.min(MOST, Math.round(value))) : null;
  // The same curve when nothing moves: a pointer that stays within one percent redraws nothing.
  return to === null || points[at] === undefined || points[at] === to ? points : (points.map((v, i) => (i === at ? to : v)) as unknown as Points);
}
/** "+12", "0", "−8". */
export const signed = (v: number): string => (v > 0 ? `+${v}` : v < 0 ? `−${-v}` : "0");

/** The numbers that can be adjusted: the Balance tab's own, without the level they are adjusted by. */
export const adjustable = (schemaId: string): Stat[] => metricsOf(schemaId).filter((s) => s.id !== levelKeyOf(schemaId));

export interface Span { lo: number; hi: number }
/** The levels the curve stands over: from the least of the rows to a round end at or above the most, in four equal
 *  parts of whole levels (at least one level each). */
export function spanOf(levels: readonly (number | null)[]): Span {
  let lo = Infinity, most = -Infinity;
  for (const v of levels) if (v !== null && Number.isInteger(v)) (lo = Math.min(lo, v)), (most = Math.max(most, v));
  if (lo === Infinity) lo = most = 0;
  return { lo, hi: lo + Math.max(4, Math.ceil((most - lo) / 4) * 4) };
}
/** The levels of the rows that `samplesOf` lists, for the span they stand over. */
export const levelsOf = (rows: readonly RowView[], columns: ColumnView[], stat: Stat, levelKey: string, keep: number | null = null): (number | null)[] =>
  rows.flatMap((r) => ((r.namePlaceholder && r.index !== keep) || stat.of((key) => numberOf(r, columns, key)) === null ? [] : [numberOf(r, columns, levelKey)]));
/** The level under point `at` (0 to 4). */
export const levelAt = (span: Span, at: number): number => Math.round(span.lo + ((span.hi - span.lo) * at) / 4);
/** The percent a row of `level` gets: on the line between the two points it stands between. */
export function percentAt(points: Points, span: Span, level: number): number {
  const t = Math.max(0, Math.min(4, ((level - span.lo) * 4) / (span.hi - span.lo)));
  const j = Math.min(3, Math.floor(t));
  return points[j]! + (points[j + 1]! - points[j]!) * (t - j);
}
/** What a whole `value` of a row of the whole `level` becomes under the curve, rounded to a whole number (a half
 *  goes up). Whole numbers up to the one division: between two points the percent is a fraction, and a product of
 *  fractions falls a hair short of a half that the sum in whole numbers reaches (150 at -45.6666… % is 81.5: 82). */
export function proposedAt(points: Points, span: Span, level: number, value: number): number {
  const d = span.hi - span.lo;
  const u = Math.max(0, Math.min(4 * d, (level - span.lo) * 4));
  const j = Math.min(3, Math.floor(u / d));
  return Math.round((value * ((100 + points[j]!) * d + (points[j + 1]! - points[j]!) * (u - j * d))) / (100 * d));
}

/** One column's new value in a row. */
export interface Put { key: string; value: number }
/**
 * What writing `value` as number `stat` of a row means in its columns, or why it cannot be written. An item's lowest
 * attack and how far its highest is above it are two columns (item_record.rs: `attack`, `attack_spread`): the lowest
 * moves under a highest that stays, as in Properties (form.ts `holds`), and the highest is written as its distance.
 */
export function putsOf(stat: Stat, value: number, get: (key: string) => number | null): Put[] | "Above max" | "Below min" {
  const least = get("attack"), spread = get("attack_spread");
  if (stat.id === "attack" && least !== null && spread !== null) return value > least + spread ? "Above max" : [{ key: "attack", value }, { key: "attack_spread", value: least + spread - value }];
  if (stat.id === "attack_most") return least === null || value < least ? "Below min" : [{ key: "attack_spread", value: value - least }];
  return [{ key: stat.id, value }];
}

/** Whether a column of type `ty` takes the whole number `value`. The 64-bit types are held to what a number here
 *  says exactly, and the unsigned one to 0 and above. */
export function fits(ty: string, value: number): boolean {
  if (!Number.isSafeInteger(value)) return false;
  const range = rangeOf(ty);
  if (range) return value >= range.min && value <= range.max;
  return ty !== "ulong" || value >= 0;
}

export type Reason ="Read only" | "Invalid" | "Limit" | "Above max" | "Below min";
/** A row in the preview: what it holds, the percent it gets, what it would hold, and why it is left as it is
 *  (`reason`, else ""). `chosen`: neither protected nor taken out by hand. `puts`: the columns that get another value. */
export interface Sample { index: number; step: Step; name: string; level: number | null; value: number; percent: number; proposed: number; reason: Reason | ""; chosen: boolean; puts: Put[]; icon?: RowView["icon"] }

/** A row as it was read: all of a [`Sample`] that no curve changes. `own`, `least`, `spread`: what its columns hold
 *  (the number's own column, an item's lowest attack and how far the highest is above it). */
export interface Base { index: number; step: Step; name: string; level: number | null; value: number; icon?: RowView["icon"]; own: number | null; least: number | null; spread: number | null }
/** The rows of one read, in the order they are listed, with what the read says of the columns a value goes into. */
export interface Bases { rows: Base[]; stat: Stat; editable: boolean; columns: ReadonlyMap<string, { editable: boolean; ty: string }> }

/**
 * The rows that have the number, in the order of their level, then of the list; those without a level (they stay as
 * they are) after all the others. A row the client has no name for ("???") is no record to balance, as on the Balance
 * tab (balanceRules.ts `barsOf`); the selected row (`keep`) is. `editable`: the table can be edited. Read once for a
 * view of the table: a curve that moves reads no cell again ([`samplesFrom`]).
 */
export function basesOf(rows: readonly RowView[], columns: ColumnView[], stat: Stat, levelKey: string, editable: boolean, keep: number | null = null): Bases {
  const at = new Map(columns.map((c, i) => [c.key, i]));
  // lineup/rules.ts `numberOf`, with the column found once for all rows.
  const number = (r: RowView, key: string): number | null => {
    const cell = r.cells[at.get(key) ?? -1];
    if (!cell || cell.absent || cell.text.trim() === "") return null;
    const n = Number(cell.text);
    return Number.isFinite(n) ? n : null;
  };
  const list: Base[] = [];
  for (const r of rows) {
    if (r.namePlaceholder && r.index !== keep) continue;
    const get = (key: string) => number(r, key);
    const value = stat.of(get);
    if (value === null) continue;
    list.push({ index: r.index, step: r.step, name: r.name || r.label, level: get(levelKey), value, icon: r.icon, own: get(stat.id), least: get("attack"), spread: get("attack_spread") });
  }
  list.sort((a, b) => Number(a.level === null) - Number(b.level === null) || (a.level ?? 0) - (b.level ?? 0) || a.index - b.index);
  return { rows: list, stat, editable, columns: new Map(columns.map((c) => [c.key, { editable: c.editable, ty: c.ty }])) };
}

/** What each row of `bases` would hold under the curve `points` over `span`. `skip`: rows taken out by hand (their
 *  places in the list). A table that cannot be edited is tried on all the same: every row says "Read only" beside
 *  what it would get. */
export function samplesFrom(bases: Bases, points: Points, span: Span, skip: ReadonlySet<number>): Sample[] {
  const { stat, columns } = bases;
  return bases.rows.map((b): Sample => {
    const { own, least, spread, ...base } = b;
    const whole = b.level !== null && Number.isInteger(b.level) && Number.isInteger(b.value);
    const percent = whole ? percentAt(points, span, b.level!) : 0;
    // One division, of whole numbers: 50 at +13 % is 56.5 and rounds up, where 50 × 1.13 falls a hair short of it.
    const proposed = whole ? proposedAt(points, span, b.level!, b.value) : b.value;
    const still = (reason: Reason): Sample => ({ ...base, percent, proposed, reason, chosen: false, puts: [] });
    if (!bases.editable) return still("Read only");
    if (!whole) return still("Invalid");
    const get = (key: string) => (key === "attack" ? least : key === "attack_spread" ? spread : key === stat.id ? own : null);
    const puts = putsOf(stat, proposed, get);
    if (typeof puts === "string") return still(puts);
    if (puts.some((p) => !columns.get(p.key)?.editable)) return still("Read only");
    if (puts.some((p) => !fits(columns.get(p.key)!.ty, p.value))) return still("Limit");
    return { ...base, percent, proposed, reason: "", chosen: !skip.has(b.index), puts: puts.filter((p) => p.value !== get(p.key)) };
  });
}

/** [`basesOf`] and [`samplesFrom`] in one. */
export const samplesOf = (rows: readonly RowView[], columns: ColumnView[], stat: Stat, levelKey: string, points: Points, span: Span, skip: ReadonlySet<number>, editable: boolean, keep: number | null = null): Sample[] =>
  samplesFrom(basesOf(rows, columns, stat, levelKey, editable, keep), points, span, skip);

/** The rows that would change: chosen, and with another value. */
export const changing = (samples: readonly Sample[]): Sample[] => samples.filter((s) => s.chosen && s.proposed !== s.value && s.puts.length > 0);

/** "Clear selection": every row out, the ones a reason holds now as well, so that none of them comes in by itself
 *  when another curve lifts its reason. */
export const allOut = (samples: readonly Sample[]): Set<number> => new Set(samples.map((s) => s.index));
/** Whether a row that could change is out by hand: the button then says "Select all". */
export const someOut = (samples: readonly Sample[], skip: ReadonlySet<number>): boolean => skip.size > 0 && samples.some((s) => s.reason === "" && skip.has(s.index));
/** Whether any row could change: the button is offered. */
export const anyFree = (samples: readonly Sample[]): boolean => samples.some((s) => s.reason === "");

/** A part of `table_edit_rows` that sets values of one row (session/rows_edit.rs `RowsEdit::Set`). */
export interface SetPart { kind: "set"; row: Step[]; edits: FieldEdit[] }
/** The change as the table takes it: every row that changes, each with its columns, as one undo step or none. */
export const partsOf = (list: Step[], samples: readonly Sample[]): SetPart[] => changing(samples).map((s) => ({ kind: "set", row: [...list, s.step], edits: s.puts.map((p) => ({ path: [p.key], text: String(p.value) })) }));

const n = (v: number) => v.toLocaleString("en-US");
/** Under the preview: "12 changes · 3 protected · 1 excluded". */
export function tallySaid(samples: readonly Sample[]): string {
  let changes = 0, held = 0, out = 0;
  for (const s of samples) {
    if (s.reason !== "") held++;
    else if (!s.chosen) out++;
    else if (s.proposed !== s.value && s.puts.length > 0) changes++;
  }
  return `${n(changes)} ${changes === 1 ? "change" : "changes"} · ${n(held)} protected · ${n(out)} excluded`;
}

/** What stands as a row's proposed value: why it is left, "Excluded", or the number. */
export const proposedSaid = (s: Sample): string => s.reason || (s.chosen ? n(s.proposed) : "Excluded");

/** The scale of the Values chart: a round top at or above the largest value drawn, in four equal parts. */
export function topOf(samples: readonly Sample[]): number {
  const highest = samples.reduce((top, s) => Math.max(top, s.value, s.chosen ? s.proposed : 0), 4);
  const step = 10 ** Math.floor(Math.log10(highest / 4));
  return Math.ceil(highest / step / 4) * 4 * step;
}

/** The rows of a long list that are drawn: those the window shows, and a few around them. */
export function windowOf(count: number, top: number, height: number, row: number, around = 8): { from: number; to: number } {
  const from = Math.max(0, Math.floor(top / row) - around);
  return { from, to: Math.min(count, Math.ceil((top + height) / row) + around) };
}
