// The rules of Review changes: what each unsaved change of a client's table is in the client's file, in the server's own
// file and in the old server's database, which of them a save takes, and the words of its buttons. Pure: no React, no
// Tauri.
import type { Issue, Step, TableChange } from "../../lib/api";
import type { Beside, ClientSide, Pick } from "../../lib/legacy/dbApi.ts";
import { PAIRED } from "../legacy/pairedTables.ts";
import type { PairKind } from "../legacy/pairs.ts";

/** The most changes one review lists; the ones past them stay unsaved. */
export const MOST = 500;

/** What the database holds for a change. `write`: another value, which a save changes; `same`: this value already;
 *  `none`: nothing a save could change, and why; `unknown`: not read, so nothing is said of its value. */
export type DbSide =
  | { kind: "write"; pick: Pick; column: string; value: string }
  | { kind: "same" }
  | { kind: "none"; why: string }
  | { kind: "unknown"; why: string };

/** One name for a change, the same after the list is read again. */
export const changeId = (c: { kind: TableChange["kind"]; path: Step[] }): string => `${c.kind} ${JSON.stringify(c.path)}`;

/** The columns of an item that change together: a save takes both or neither (session.rs `edit_alone`). */
const TOGETHER: readonly (readonly [string, string])[] = [["name", "name_text"], ["record18", "stroke"]];

/** `picked` with `c` ticked or not, and with it the change of the same row that says the same. */
export function tick(changes: readonly TableChange[], picked: ReadonlySet<string>, c: TableChange, on: boolean): Set<string> {
  const other = TOGETHER.flatMap(([a, b]) => (c.field === a ? [b] : c.field === b ? [a] : []))[0];
  const twin = other && changes.find((x) => x.kind === "cell" && x.field === other && x.row === c.row && JSON.stringify(x.list) === JSON.stringify(c.list));
  const next = new Set(picked);
  for (const one of twin ? [c, twin] : [c]) {
    if (on) next.add(changeId(one));
    else next.delete(changeId(one));
  }
  return next;
}

/** A row added or removed is always part of a client save: the places of the rows after it stand on it. */
export const always = (c: TableChange): boolean => c.kind !== "cell";

/** Whether the change is of a value of a row of the table's own list, which is what a database row holds. */
const ownValue = (c: TableChange): boolean => c.kind === "cell" && c.row !== null && c.list.length === 1 && c.path.length === 3;

/** The rows whose database rows a review reads. */
export const rowsOf = (changes: readonly TableChange[]): number[] => [...new Set(changes.filter(ownValue).map((c) => c.row!))];

/** What the database `beside` was read from holds for `c`; `unread`: why nothing was read. */
export function dbSide(c: TableChange, schemaId: string, beside: Beside | null, unread: string): DbSide {
  if (!(schemaId in PAIRED)) return { kind: "none", why: "No table of the server's database pairs with this client table" };
  if (c.kind !== "cell") return { kind: "none", why: "A save only updates rows: it never adds or removes one in the database" };
  if (!ownValue(c)) return { kind: "none", why: "This value is inside the row, and is compared only in the Database window" };
  if (!beside) return { kind: "unknown", why: unread };
  if (beside.missing.includes(c.row!)) return { kind: "none", why: `${beside.table} has no row for this record, and a save never adds one` };
  const found = beside.differences.filter((d) => d.row === c.row && d.grid === c.field);
  const [one] = found;
  if (!one) return beside.paired.includes(c.field) ? { kind: "same" } : { kind: "none", why: `${beside.table} has no column for this field` };
  if (found.length > 1) return { kind: "none", why: `${found.map((d) => d.column).join(" and ")} hold parts of this value: choose between them in the Database window` };
  if (one.noWrite) return { kind: "none", why: one.noWrite };
  return { kind: "write", pick: { key: one.key, column: one.column, client: one.client, database: one.database }, column: one.column, value: one.database };
}

/** The pair a table belongs to, whose two files are compared and saved together in their own view. */
export const pairOf = (schemaId: string, title: string): PairKind | null =>
  schemaId === "NPCQ" ? "NpcQuest" : /(^|\\)killstatus\.sdata$/i.test(title) ? "KillStatus" : null;

/** What the server's own files have to do with the table, in words. */
export function serverWords(schemaId: string, pair: PairKind | null, linked: boolean): string {
  if (pair && linked) return `The server reads its own ${pair}.SData. It is not changed here: open the two side by side to change both.`;
  if (pair) return `The server reads its own ${pair}.SData. No server folder is linked to this client, so that file was not looked at.`;
  if (schemaId in PAIRED) return `No separate server file for these fields: the server reads them from its database table ${PAIRED[schemaId]}.`;
  return "No server file is known to hold this table.";
}

export interface Targets {
  client: boolean;
  database: boolean;
}

/** `keep`: the changes the client's file takes (none: it is not staged); `picks`: the values the database takes. */
export interface Apply {
  keep: [TableChange["kind"], Step[]][];
  picks: Pick[];
}

/** The ticked changes as each chosen target takes them. A row added or removed goes with any client save. */
export function applyOf(changes: readonly TableChange[], picked: ReadonlySet<string>, sides: ReadonlyMap<string, DbSide>, to: Targets): Apply {
  const ticked = changes.filter((c) => picked.has(changeId(c)));
  const kept = to.client && ticked.length ? changes.filter((c) => always(c) || picked.has(changeId(c))) : [];
  const written = to.database ? ticked.flatMap((c) => sides.get(changeId(c)) ?? []) : [];
  return { keep: kept.map((c) => [c.kind, c.path]), picks: written.flatMap((s) => (s.kind === "write" ? [s.pick] : [])) };
}

/** What a database save does with the client's file. */
export const clientSide = (seen: number, a: Apply): ClientSide => (a.keep.length ? { kind: "picked", only: { seen, keep: a.keep } } : { kind: "left" });

const count = (x: number, one: string): string => `${x.toLocaleString("en-US")} ${one}${x === 1 ? "" : "s"}`;

/** The one button that applies, in the words of what it does. */
export function applyWords(a: Apply): string {
  if (!a.picks.length) return a.keep.length ? `Stage ${count(a.keep.length, "client edit")}` : "Apply";
  if (!a.keep.length) return `Save ${count(a.picks.length, "value")} to the database`;
  return `Apply ${count(a.keep.length, "selected change")}`;
}

/** Why it cannot be pressed now, or null. `plan`: the statements shown are of this very selection. */
export function applyWhy(a: Apply, to: Targets, state: { ticked: number; stale: boolean; reading: boolean; plan: boolean; writing: boolean; database: string }): string | null {
  if (state.stale) return "Reading the table's changes";
  if (!state.ticked) return "Tick a change first";
  if (!to.client && !to.database) return "Choose where the changes go: the client, the database or both";
  // Until the database is read its part is missing from the button: pressed now, only the client would be saved.
  if (to.database && state.reading) return "Reading the database";
  if (!a.keep.length && !a.picks.length) return "The database has nothing to change for the ticked changes";
  if (!a.picks.length) return null;
  if (!state.plan) return "Making the statements";
  return state.writing ? null : `${state.database} is read only: switch Writing on, export the SQL, or untick the database`;
}

/** What stays unsaved once `a` is applied, in words. */
export function restWords(total: number, a: Apply): string {
  const stay = (n: number, what: string) => `${count(n, what)} ${n === 1 ? "stays" : "stay"} in the table, unsaved`;
  if (a.keep.length) return total > a.keep.length ? stay(total - a.keep.length, "other change") : "Nothing stays unsaved in the table";
  return a.picks.length ? `The client's file is not touched: ${stay(total, "change")}` : "";
}

/** The table's checks that are about a row with a change listed, errors first. */
export function issuesOf(issues: readonly Issue[], changes: readonly TableChange[]): Issue[] {
  const rows = new Set(changes.filter((c) => c.row !== null).map((c) => JSON.stringify(c.path.slice(0, 2))));
  const about = issues.filter((i) => rows.has(JSON.stringify(i.path.slice(0, 2))));
  return [...about.filter((i) => i.severity === "error"), ...about.filter((i) => i.severity !== "error")];
}
