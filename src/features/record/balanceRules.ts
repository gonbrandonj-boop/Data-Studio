// "Balance", under a record's model (Direction D v31's strip beside "Game preview"): one number of the selected row
// among the others of its kind, as bars in the order of their level, with the middle value drawn across. Its rules:
// which numbers can be chosen, which rows are its bars, the middle, and which bars are drawn where there are more
// than fit. Pure.

import type { ColumnView, RowView } from "../../lib/api.ts";
import { numberOf, pagesOf, type Stat } from "../lineup/rules.ts";

export interface Bar { index: number; name: string; level: number; value: number }

/** Rows read for one chart: an item type holds 255 at most; a whole list can hold more, and then that is said. */
export const BALANCE_ROWS = 2000;
/** Bars drawn at most: more would be thinner than a pixel in the strip. */
export const BALANCE_BARS = 140;

/** The column a list's rows are ordered by here. */
export const levelKeyOf = (schemaId: string): string => (schemaId === "ITEM" ? "required_level" : "level");

/** The numbers a list can be balanced by: the Lineup's own, in its order, the level last among them never first. */
export function metricsOf(schemaId: string): Stat[] {
  const all = pagesOf(schemaId).flatMap((p) => p.stats);
  const level = levelKeyOf(schemaId);
  return [...all.filter((s) => s.id !== level), ...all.filter((s) => s.id === level)];
}

/** The type of an item's row (the first part of its key); null for a list without types. */
export function typeOfRow(row: RowView, columns: ColumnView[]): number | null {
  const type = numberOf(row, columns, "type");
  if (type !== null) return type;
  const key = numberOf(row, columns, "key");
  return key === null ? null : key >> 8;
}

/** The filter that asks for the rows to compare with: an item's own type, or the whole list. */
export const groupFilter = (schemaId: string, type: number | null, all: boolean): string => (schemaId === "ITEM" && !all && type !== null ? `type=${type}` : "");

/** The rows that have the number, in the order of their level, then of the list. A row the client has no name for
 *  ("???") is no record to compare with; the selected row (`keep`) is, whatever its name. */
export function barsOf(rows: readonly RowView[], columns: ColumnView[], stat: Stat, levelKey: string, keep: number | null = null): Bar[] {
  return rows
    .flatMap((r): Bar[] => {
      if (r.namePlaceholder && r.index !== keep) return [];
      const value = stat.of((key) => numberOf(r, columns, key));
      return value === null ? [] : [{ index: r.index, name: r.name || r.label, level: numberOf(r, columns, levelKey) ?? 0, value }];
    })
    .sort((a, b) => a.level - b.level || a.index - b.index);
}

/** The numbers of the list that some row of `rows` has above 0: a sword has no defense to compare. */
export function metricsWith(metrics: readonly Stat[], rows: readonly RowView[], columns: ColumnView[]): Stat[] {
  return metrics.filter((stat) => rows.some((r) => (stat.of((key) => numberOf(r, columns, key)) ?? 0) > 0));
}

/** The middle value: of an even count, the mean of the two in the middle. 0 for none. */
export function medianOf(values: readonly number[]): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return (sorted[middle]! + sorted[sorted.length - 1 - middle]!) / 2;
}

/** The bars drawn: all where they fit, else every n-th in their order, the selected row's always among them. */
export function drawn(bars: readonly Bar[], keep: number | null, most = BALANCE_BARS): Bar[] {
  if (bars.length <= most) return [...bars];
  const step = Math.ceil(bars.length / most);
  return bars.filter((b, i) => i % step === 0 || b.index === keep);
}

/** A bar's height in percent of the tallest: a value above 0 is never drawn as nothing, 0 is a line. */
export const heightOf = (value: number, top: number): number => (top <= 0 || value <= 0 ? 3 : Math.max(4, Math.round((value / top) * 100)));

const n = (v: number) => (Number.isInteger(v) ? v.toLocaleString("en-US") : v.toLocaleString("en-US", { maximumFractionDigits: 1 }));
export const balanceNumber = n;

/** "2nd", "3rd", "4th", "21st". */
export function nth(v: number): string {
  const tens = v % 100, ones = v % 10;
  return `${n(v)}${tens >= 11 && tens <= 13 ? "th" : ones === 1 ? "st" : ones === 2 ? "nd" : ones === 3 ? "rd" : "th"}`;
}

/** Under the bars, at the right: how many rows are compared and how, and what was left out. */
export function comparedSaid(bars: number, shown: number, read: number, matched: number): string {
  const said = `${n(bars)} ${bars === 1 ? "record" : "records"} · By level`;
  const thinned = shown < bars ? ` · every ${nth(Math.ceil(bars / BALANCE_BARS))} drawn` : "";
  return read < matched ? `${said}${thinned} · the first ${n(read)} of ${n(matched)} rows read` : said + thinned;
}
