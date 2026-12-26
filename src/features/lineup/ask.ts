// What the Lineup page (LineupLayer) shows: the list its rows are of, and the rows in its four slots. Not kept
// between runs. It stands where the change centre and Checkpoints stand, and each of the three gives way to another.
import { create } from "zustand";
import { api, type Step } from "../../lib/api";
import { useCheckpointsAsk } from "../checkpoints/ask.ts";
import { useReviewAllAsk } from "../reviewAll/ask.ts";
import { secondOf } from "./pairRules.ts";
import { fill, SLOTS } from "./rules.ts";

/** `slots`: the rows by their places in the list (document indexes); null: an empty slot. `chosen`: how many of them
 *  were the user's selection, the rest being the rows the page stood beside them. `pair`: the page as "Compare
 *  models", two rows alone with the second measured against the first (a row dropped on another's model,
 *  table/rowDrag.ts; the Lineup's own "Compare pair"). */
export interface Lineup { tableId: number; list: Step[]; slots: (number | null)[]; chosen: number; pair?: boolean }

export const useLineup = create<{ open: Lineup | null }>(() => ({ open: null }));

useReviewAllAsk.subscribe((s, was) => void (s.open && !was.open && useLineup.setState({ open: null })));
useCheckpointsAsk.subscribe((s, was) => void (s.open && !was.open && useLineup.setState({ open: null })));

/** Opens the page on these rows. */
export function showLineup(lineup: Lineup): void {
  useReviewAllAsk.setState({ open: false });
  useCheckpointsAsk.setState({ open: false });
  useLineup.setState({ open: lineup });
}

/** As many rows after the selection as are read to find ones with a name of their own. */
const LOOKED = 48;

/** The row last compared against in each table ("Compare models", its B): the next comparison opened on one row of
 *  that table stands it beside again. Not kept between runs. */
const seconds = new Map<number, number>();
export const noteSecond = (tableId: number, row: number): void => void seconds.set(tableId, row);

/** The rows with a name of their own among the next few after `first`. */
async function namedAfter(tableId: number, list: Step[], first: number, count: number): Promise<number[]> {
  const next = first + 1 < count ? await api.tableView(tableId, list, first + 1, LOOKED, "", []) : null;
  return next?.rows.filter((r) => !r.namePlaceholder && (r.name ?? "").trim() !== "").map((r) => r.index) ?? [];
}

/** The row another comparison of one row `first` stands it beside ("Compare values"), by the rule of "Compare
 *  models": the row compared last, else the next with a name of its own. Null: the list has one row alone. */
export const secondFor = async (tableId: number, list: Step[], first: number, count: number): Promise<number | null> =>
  secondOf(first, count, seconds.get(tableId) ?? null, await namedAfter(tableId, list, first, count));

/** Opens "Compare models" on rows of a list (`chosen`, by their places in it; `count`: the list's rows): the first is
 *  A, the second B. With one row chosen, B is the row compared last, else the next row with a name of its own.
 *  False: the list has one row alone. */
export async function openPair(tableId: number, list: Step[], chosen: readonly number[], count: number): Promise<boolean> {
  const first = chosen[0];
  if (first === undefined) return false;
  let second: number | null = chosen.find((c) => c !== first) ?? null;
  if (second === null) second = secondOf(first, count, seconds.get(tableId) ?? null, await namedAfter(tableId, list, first, count));
  if (second === null) return false;
  seconds.set(tableId, second);
  showLineup({ tableId, list, slots: [first, second], chosen: Math.min(chosen.length, 2), pair: true });
  return true;
}

/** Opens the page on the selected rows of a list (`chosen`, by their places in it; `count`: the list's rows). With
 *  fewer than four, the rows that follow stand beside them: the ones with a name first, as a client's item table
 *  holds runs of "???" rows. */
export async function openLineup(tableId: number, list: Step[], chosen: readonly number[], count: number): Promise<void> {
  const after = Math.max(...chosen) + 1;
  const next = chosen.length < SLOTS && after < count ? await api.tableView(tableId, list, after, LOOKED, "", []) : null;
  const named = next?.rows.filter((r) => !r.namePlaceholder && (r.name ?? "").trim() !== "").map((r) => r.index) ?? [];
  showLineup({ tableId, list, slots: fill(chosen, count, named), chosen: Math.min(chosen.length, SLOTS) });
}
