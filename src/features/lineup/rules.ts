// The Lineup (Direction D v31's page of that name): up to four rows of one list side by side, each with its model
// and a few of its numbers as bars. This file is its rules: which rows stand in the slots, which numbers a list has
// to line up, how long a bar is and what a difference says. Pure: no React, no store, no calls.

import type { ColumnView, RowView } from "../../lib/api";
import { quote } from "../table/filters.ts";

/** As many rows as the page stands side by side. */
export const SLOTS = 4;

/** One number of a row. `of`: read from the row's columns by their keys; null where the row has none. */
export interface Stat { id: string; label: string; of: (get: (key: string) => number | null) => number | null }
export interface Page { id: string; label: string; stats: Stat[] }

const col = (key: string, label: string): Stat => ({ id: key, label, of: (get) => get(key) });

// An item's numbers by the names its form gives them (features/record/item.ts: "Purchasing price" record4c,
// "Selling price" record50, "Lapis slots" slots, "Endurance" quality). The most a weapon hits is its attack and its
// spread together, as the game's own tooltip says it (features/record/tooltip.ts, "attack-power a - a+spread").
const ITEM: Page[] = [
  {
    id: "combat", label: "Combat",
    stats: [
      col("required_level", "Level"), col("attack", "Min attack"),
      { id: "attack_most", label: "Max attack", of: (get) => { const least = get("attack"), spread = get("attack_spread"); return least === null ? null : least + (spread ?? 0); } },
      col("defense", "Defense"), col("resistance", "Resistance"),
    ],
  },
  { id: "bonuses", label: "Bonuses", stats: [col("str", "Str"), col("dex", "Dex"), col("rec", "Rec"), col("int", "Int"), col("wis", "Wis"), col("luc", "Luc")] },
  { id: "economy", label: "Economy", stats: [col("record4c", "Buy price"), col("record50", "Sell price"), col("slots", "Lapis slots"), col("quality", "Endurance")] },
];
// A client's monster table holds little of a monster: the rest is the server's.
const MONSTER: Page[] = [{ id: "stats", label: "Stats", stats: [col("level", "Level"), col("hp", "HP"), col("movement_speed", "Move speed")] }];

/** The numbers a list has to line up, by pages; none for a list whose rows are models alone. */
export const pagesOf = (schemaId: string): Page[] => (schemaId === "ITEM" ? ITEM : schemaId === "MONS" ? MONSTER : []);

/** A row's number in the column `key`; null where the list has no such column, the row leaves it out, or it is no number. */
export function numberOf(row: RowView, columns: ColumnView[], key: string): number | null {
  const cell = row.cells[columns.findIndex((c) => c.key === key)];
  if (!cell || cell.absent || cell.text.trim() === "") return null;
  const n = Number(cell.text);
  return Number.isFinite(n) ? n : null;
}

export interface Line { stat: Stat; values: (number | null)[]; most: number }

/** A page's numbers for the rows in the slots (null: an empty slot). A number none of the rows has, or that is 0 in
 *  all of them, is left out: an armour has no attack to line up. `most`: the largest of the row, which fills its bar. */
export function linesOf(page: Page, rows: (RowView | null)[], columns: ColumnView[]): Line[] {
  return page.stats.flatMap((stat) => {
    const values = rows.map((r) => (r ? stat.of((key) => numberOf(r, columns, key)) : null));
    const most = Math.max(0, ...values.map((v) => v ?? 0));
    return values.some((v) => v !== null && v !== 0) ? [{ stat, values, most }] : [];
  });
}

/** How much of its track a bar fills, in percent: by the largest of the four. A number above 0 is never drawn as nothing. */
export const barOf = (value: number | null, most: number): number => (value === null || value <= 0 || most <= 0 ? 0 : Math.max(2, Math.round((value / most) * 100)));

/** A number beside the reference's: "+3", "−2", "=" for the same; null where either has none. */
export function deltaOf(value: number | null, reference: number | null): string | null {
  if (value === null || reference === null) return null;
  const d = value - reference;
  return d === 0 ? "=" : `${d > 0 ? "+" : "−"}${Math.abs(d)}`;
}

/** The rows that stand in the slots when the page opens: the selected ones, the first four of them; with fewer, the
 *  rows that follow the last one in the list, then the ones before the first, so the page opens full as the design
 *  draws it. `count`: the rows of the list. `named`: rows after the selection that have a name of their own, which
 *  stand before a row the table holds as a "???" placeholder. Null: the list has fewer rows than slots. */
export function fill(selected: readonly number[], count: number, named: readonly number[] = []): (number | null)[] {
  const has = (r: number) => Number.isInteger(r) && r >= 0 && r < count;
  const rows = [...new Set(selected.filter(has))].slice(0, SLOTS);
  if (rows.length === 0) return Array<number | null>(SLOTS).fill(null);
  for (const r of named) if (rows.length < SLOTS && has(r) && !rows.includes(r)) rows.push(r);
  for (let next = rows.at(-1)! + 1; rows.length < SLOTS && next < count; next++) if (!rows.includes(next)) rows.push(next);
  for (let before = rows[0]! - 1; rows.length < SLOTS && before >= 0; before--) if (!rows.includes(before)) rows.push(before);
  return [...rows, ...Array<number | null>(SLOTS - rows.length).fill(null)];
}

/** The slots with `row` put in slot `at`. A row stands once: one that already stands in another slot changes places
 *  with what was in `at`. */
export function replaced(slots: readonly (number | null)[], at: number, row: number): (number | null)[] {
  const from = slots.indexOf(row);
  if (from === at) return [...slots];
  return slots.map((s, i) => (i === at ? row : i === from ? slots[at]! : s));
}

/** Typed words as a filter of the monster list: a number finds by the monster's number too. Items have their own
 *  words (features/record/goods.ts `wordsFilter`). */
export function monsterFilter(typed: string): string {
  const text = typed.trim();
  if (!text) return "";
  return /^\d{1,9}$/.test(text) ? `mob_id=${Number(text)} || display_name~${quote(text)}` : `display_name~${quote(text)}`;
}

/** Whether a list can be searched by words here. */
export const searchable = (schemaId: string): boolean => schemaId === "ITEM" || schemaId === "MONS";

/** The two rows "Compare pair" stands beside each other: the reference and the active slot's, the reference first.
 *  Null where they are one slot or either is empty: there is no pair to compare then. */
export function pairOf(slots: readonly (number | null)[], reference: number, active: number): [number, number] | null {
  const a = slots[reference] ?? null, b = slots[active] ?? null;
  return reference === active || a === null || b === null ? null : [a, b];
}

/** The four slots a pair goes back to: its two rows first, then the rows next to them (`fill`). */
export const pairWidened = (slots: readonly (number | null)[], count: number): (number | null)[] => fill(slots.filter((s): s is number => s !== null), count);

/** Said over the slots: which rows the page chose itself. */
export function filledSaid(selected: number): string | null {
  if (selected >= SLOTS) return null;
  const from = selected + 1;
  return `Slot${from === SLOTS ? ` ${SLOTS} is` : `s ${from} to ${SLOTS} are`} the rows next to ${selected === 1 ? "the selected one" : "the selected ones"} in the table: choose a slot and a row below to change it.`;
}
