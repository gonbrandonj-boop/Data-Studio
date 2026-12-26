// What the repair of references shows and writes (RepairLayer): the changes of a plan with what the dry run found for
// each, which of them are ticked, and what is said of them. Pure: types only.
import type { Line, Seen } from "../../lib/legacy/graph.ts";
import type { Checked, DryRun, Plan, RepairTable, Repoint, Rewritten } from "./api.ts";

/** A record whose references are moved. `to` null: they are set to nothing; undefined: they are left as they are. */
export interface Move { from: Seen; to: Seen | null | undefined }

/** The moves that ask for something, as the plan takes them. */
export const movesAsked = (moves: readonly Move[]): { from: [Seen["target"], number]; to: [Seen["target"], number] | null }[] =>
  moves.flatMap((m) => (m.to === undefined ? [] : [{ from: [m.from.target, m.from.key] as [Seen["target"], number], to: m.to ? ([m.to.target, m.to.key] as [Seen["target"], number]) : null }]));

/** One reference of a plan: where it is, what it would write, or why it cannot be written. */
export interface Row {
  id: string;
  /** In the plan's tables. */
  table: number;
  line: Line;
  from: Seen;
  to: Seen | null;
  change: Repoint;
  would: Rewritten[] | null;
  problem: string | null;
}

export const changeOf = (line: Line, to: Seen | null): Repoint => ({ path: line.path, target: line.to.target, from: line.to.key, to: to ? to.key : null });

const NOT_RUN = "The table could not be opened for the dry run";
const sentence = (words: string): string => words.charAt(0).toUpperCase() + words.slice(1);

/** The plan's references in the order of its tables. `runs`: the dry run of each table, by its place in the plan's
 *  tables, its lines in the order `changesOf` gave them; a table without one could not be opened (`failed` says why). */
export function rowsOf(plan: Plan, runs: Readonly<Record<number, DryRun | undefined>>, failed: Readonly<Record<number, string | undefined>> = {}): Row[] {
  const rows: Row[] = [];
  const seen: Record<number, number> = {};
  for (const move of plan.moves) {
    move.lines.forEach((line, n) => {
      const at = (seen[line.table] = (seen[line.table] ?? -1) + 1);
      const found: Checked | undefined = runs[line.table]?.lines[at];
      // The record is not one this reference would find (its table looks in its own rows, or two rows hold the
      // number): never ticked, whatever the table's own dry run said of the value.
      const blocked = move.blocked?.[n] ?? null;
      rows.push({
        id: `${line.table}|${line.path.join("/")}`,
        table: line.table,
        line,
        from: move.from,
        to: move.to,
        change: changeOf(line, move.to),
        would: blocked ? null : (found?.would?.fields ?? null),
        problem: blocked ? sentence(blocked) : found ? found.problem : (failed[line.table] ?? NOT_RUN),
      });
    });
  }
  return rows.sort((a, b) => a.table - b.table);
}

/** What a table's dry run is asked: its references in the order `rowsOf` reads the answer in. */
export function changesOf(plan: Plan, table: number): Repoint[] {
  return plan.moves.flatMap((move) => move.lines.filter((l) => l.table === table).map((l) => changeOf(l, move.to)));
}

/** The tables of a plan that hold a reference, by their place in its tables. */
export const tablesOf = (plan: Plan): number[] => [...new Set(plan.moves.flatMap((m) => m.lines.map((l) => l.table)))].sort((a, b) => a - b);

/** The rows that can be written: ticked at first, every one of them. */
export const writable = (rows: readonly Row[]): string[] => rows.filter((r) => r.would).map((r) => r.id);

export interface Tally { ticked: number; left: number; cannot: number; tables: number }

export function tally(rows: readonly Row[], ticked: ReadonlySet<string>): Tally {
  const on = rows.filter((r) => r.would && ticked.has(r.id));
  return { ticked: on.length, left: rows.filter((r) => r.would && !ticked.has(r.id)).length, cannot: rows.filter((r) => !r.would).length, tables: new Set(on.map((r) => r.table)).size };
}

const n = (count: number, one: string, many = `${one}s`): string => `${count.toLocaleString("en-US")} ${count === 1 ? one : many}`;

/** The dry run in a sentence: what would be written, what is left as it is by choice, and what cannot be written. */
export function tallySaid(t: Tally): string {
  const parts = [
    t.ticked ? `${n(t.ticked, "reference")} in ${n(t.tables, "table")} would be written` : "Nothing would be written",
    t.left ? `${n(t.left, "reference")} left as ${t.left === 1 ? "it is" : "they are"}` : "",
    t.cannot ? `${n(t.cannot, "reference")} cannot be written and ${t.cannot === 1 ? "stays" : "stay"} as ${t.cannot === 1 ? "it is" : "they are"}` : "",
  ].filter(Boolean);
  return `${parts.join("; ")}.`;
}

/** What the write is given: the ticked references of each table, with the revision its dry run looked at. */
export function writesOf(rows: readonly Row[], ticked: ReadonlySet<string>, open: Readonly<Record<number, { tableId: number; revision: number } | undefined>>): RepairTable[] {
  const by = new Map<number, Repoint[]>();
  for (const r of rows) if (r.would && ticked.has(r.id)) by.set(r.table, [...(by.get(r.table) ?? []), r.change]);
  return [...by].flatMap(([table, changes]) => (open[table] ? [{ ...open[table], changes }] : []));
}

/** What a reference would hold, field by field: `type 1 → 25, type_id 1 → 43`. */
export const wouldSaid = (fields: readonly Rewritten[]): string => fields.map((f) => `${f.field} ${f.before} → ${f.after}`).join(", ");

/** Why a plan may not be written at all, or null. */
export function planRefusal(plan: Plan): string | null {
  if (plan.cut) return "More references name these records than one repair lists. Nothing is written from a plan that is not whole: repair fewer records at a time.";
  return null;
}
