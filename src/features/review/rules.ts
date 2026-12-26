// The rules of Review changes: what each unsaved change of a client's table is in the client's file, in the server's own
// file and in the old server's database, which of them a save takes, and the words of its buttons. Pure: no React, no
// Tauri.
import type { Issue, Step, TableChange } from "../../lib/api";
import type { Beside, ClientSide, Pick, RowAdd } from "../../lib/legacy/dbApi.ts";
import { PAIRED } from "../legacy/pairedTables.ts";
import type { FileBeside, PairKind } from "../legacy/pairs.ts";

/** The most changes one review lists; the ones past them stay unsaved. */
export const MOST = 500;

/**
 * The words of a save that was refused, by the refusal's `code`. A commit whose answer was lost (`unconfirmed`) may be
 * in the database: it is never called "not applied". The studio sends no save again by itself, this one least of all:
 * the person looks at the database first.
 */
export function refusedWords(code: string | null, message: string): string {
  if (code === "unconfirmed") return `It is not known whether the database took this save. Nothing is sent again until you say so. ${message}`;
  return `Not applied, and your edits are still in the table. ${message}`;
}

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

/** Whether the change is a row added to the table's own list: the row the database may have none for. */
const ownRow = (c: TableChange): boolean => c.kind === "added" && c.row !== null && c.list.length === 1;

/** The rows whose database rows a review reads. */
export const rowsOf = (changes: readonly TableChange[]): number[] => [...new Set(changes.filter((c) => ownValue(c) || ownRow(c)).map((c) => c.row!))];

/** A changed record the database has no row for, as a review offers to add it: the client table's row, what it is
 *  called, and the rows it is in the database (one; a skill: one a level) with the model offered for each. */
export interface MissingRow {
  row: number;
  name: string;
  adds: RowAdd[];
}

/** The changed records `beside` has no row for, in the changes' order. */
export function missingRows(changes: readonly TableChange[], beside: Beside | null): MissingRow[] {
  if (!beside) return [];
  const out = new Map<number, MissingRow>();
  for (const c of changes) {
    if (c.kind === "removed" || c.row === null || c.list.length !== 1 || out.has(c.row)) continue;
    const adds = beside.adds.filter((a) => a.row === c.row).map(({ key, like }) => ({ key, like }));
    if (adds.length) out.set(c.row, { row: c.row, name: (c.name ?? "").trim() || `row ${c.id ?? c.row}`, adds });
  }
  return [...out.values()];
}

/** `adds` with the model row the operator typed in place of the one offered; empty: no model. A skill's id stands for
 *  each of its levels (a level's key is `id/level`). */
export function withModel(adds: readonly RowAdd[], typed: string | undefined, schemaId: string): RowAdd[] {
  if (typed === undefined) return adds.map((a) => ({ ...a }));
  const model = typed.trim();
  const level = (key: string) => (schemaId === "SKIL" && key.includes("/") ? `/${key.split("/")[1]}` : "");
  return adds.map((a) => ({ key: a.key, like: model ? model + level(a.key) : null }));
}

/** The model row as the window shows it: of a skill, its id alone. */
export const modelShown = (adds: readonly RowAdd[], typed: string | undefined, schemaId: string): string =>
  typed ?? (schemaId === "SKIL" ? (adds[0]?.like?.split("/")[0] ?? "") : (adds[0]?.like ?? ""));

/** The rows a save adds to the database: of the records asked for (`on`, by row), each with its model (`models`: typed). */
export function addsOf(missing: readonly MissingRow[], on: ReadonlySet<number>, models: Readonly<Record<number, string>>, schemaId: string): RowAdd[] {
  return missing.flatMap((m) => (on.has(m.row) ? withModel(m.adds, models[m.row], schemaId) : []));
}

/** What the database `beside` was read from holds for `c`; `unread`: why nothing was read. */
export function dbSide(c: TableChange, schemaId: string, beside: Beside | null, unread: string): DbSide {
  if (!(schemaId in PAIRED)) return { kind: "none", why: "No table of the server's database pairs with this client table" };
  if (c.kind === "removed") return { kind: "none", why: "A save never removes a row from the database: players may hold what it names" };
  if (c.kind === "added") {
    if (!ownRow(c)) return { kind: "none", why: "This row is inside another row, and is compared only in the Database window" };
    if (!beside) return { kind: "unknown", why: unread };
    const lacks = beside.adds.some((a) => a.row === c.row);
    return { kind: "none", why: lacks ? `${beside.table} has no row for it: it can be added, below` : `${beside.table} has a row with this key already: its values are compared in the Database window` };
  }
  if (!ownValue(c)) return { kind: "none", why: "This value is inside the row, and is compared only in the Database window" };
  if (!beside) return { kind: "unknown", why: unread };
  if (beside.missing.includes(c.row!)) return { kind: "none", why: `${beside.table} has no row for this record: it can be added, below` };
  const found = beside.differences.filter((d) => d.row === c.row && d.grid === c.field);
  const [one] = found;
  if (!one) return beside.paired.includes(c.field) ? { kind: "same" } : { kind: "none", why: `${beside.table} has no column for this field` };
  if (found.length > 1) return { kind: "none", why: `${found.map((d) => d.column).join(" and ")} hold parts of this value: choose between them in the Database window` };
  if (one.noWrite) return { kind: "none", why: one.noWrite };
  return { kind: "write", pick: { key: one.key, column: one.column, client: one.client, database: one.database }, column: one.column, value: one.database };
}

/** What the server's own file holds for a change. `write`: another value, which a save changes; `same`: this value
 *  already; `none`: nothing a save could change, and why; `unknown`: not read. */
export type FileSide = { kind: "write"; value: string } | { kind: "same" } | { kind: "none"; why: string } | { kind: "unknown"; why: string };

/** What the server's file `file` was read holding for `c`; `unread`: why nothing was read. */
export function fileSide(c: TableChange, file: FileBeside | null, unread: string): FileSide {
  if (!file) return { kind: "unknown", why: unread };
  if (file.refused) return { kind: "none", why: file.refused };
  const at = JSON.stringify(c.path), held = file.values.find((v) => JSON.stringify(v.path) === at);
  if (!held) return { kind: "none", why: "Not compared with the server's file" };
  return held.same ? { kind: "same" } : { kind: "write", value: held.server };
}

/** The pair a table belongs to: the server keeps its own file of it, which a review can save with the client's. */
export const pairOf = (schemaId: string, title: string): PairKind | null =>
  schemaId === "NPCQ" ? "NpcQuest" : /(^|\\)killstatus\.sdata$/i.test(title) ? "KillStatus" : null;

/** What the server's own files have to do with the table, in words. */
export function serverWords(schemaId: string, pair: PairKind | null, linked: boolean): string {
  if (pair && linked) return `The server reads its own ${pair}.SData, not the client's: tick it to save there too. Rows are added and removed side by side.`;
  if (pair) return `The server reads its own ${pair}.SData. No server folder is linked to this client, so that file was not looked at.`;
  if (schemaId in PAIRED) return `No separate server file for these fields: the server reads them from its database table ${PAIRED[schemaId]}.`;
  return "No server file is known to hold this table.";
}

/** `file`: the server's own file. */
export interface Targets {
  client: boolean;
  database: boolean;
  file?: boolean;
}

/** `keep`: the changes the client's file takes (none: it is not staged); `picks`: the values the database takes;
 *  `file`: the changes the server's own file takes, saved with the client's in one step; `more`: how many values only
 *  the server has (a monster's EXP, its drops) go to the database with them; `adds`: the rows it is given. */
export interface Apply {
  keep: [TableChange["kind"], Step[]][];
  picks: Pick[];
  file: [TableChange["kind"], Step[]][];
  more?: number;
  adds?: RowAdd[];
}

/** The values a save sends to the database, and the rows it adds there. */
const values = (a: Apply): number => a.picks.length + (a.more ?? 0);
const sent = (a: Apply): number => values(a) + (a.adds?.length ?? 0);

/** The ticked changes as each chosen target takes them. A row added or removed goes with any client save. */
export function applyOf(changes: readonly TableChange[], picked: ReadonlySet<string>, sides: ReadonlyMap<string, DbSide>, to: Targets, files?: ReadonlyMap<string, FileSide>): Apply {
  const ticked = changes.filter((c) => picked.has(changeId(c)));
  const kept = to.client && ticked.length ? changes.filter((c) => always(c) || picked.has(changeId(c))) : [];
  const written = to.database ? ticked.flatMap((c) => sides.get(changeId(c)) ?? []) : [];
  const takes = (c: TableChange) => ["write", "same"].includes(files?.get(changeId(c))?.kind ?? "");
  const filed = to.file ? ticked.filter(takes) : [];
  return { keep: kept.map((c) => [c.kind, c.path]), picks: written.flatMap((s) => (s.kind === "write" ? [s.pick] : [])), file: filed.map((c) => [c.kind, c.path]) };
}

/** What a database save does with the client's file. */
export const clientSide = (seen: number, a: Apply): ClientSide => (a.keep.length ? { kind: "picked", only: { seen, keep: a.keep } } : { kind: "left" });

const count = (x: number, one: string): string => `${x.toLocaleString("en-US")} ${one}${x === 1 ? "" : "s"}`;

/** The one button that applies, in the words of what it does. */
export function applyWords(a: Apply): string {
  if (a.file.length) return a.keep.length ? `Save ${count(a.file.length, "change")} to the client and the server's file` : `Save ${count(a.file.length, "value")} to the server's file`;
  if (!sent(a)) return a.keep.length ? `Stage ${count(a.keep.length, "client edit")}` : "Apply";
  const rows = a.adds?.length ?? 0;
  if (!a.keep.length) return `Save ${[values(a) && count(values(a), "value"), rows && count(rows, "new row")].filter(Boolean).join(" and ")} to the database`;
  return `Apply ${count(a.keep.length + (a.more ?? 0), "selected change")}`;
}

/** Why it cannot be pressed now, or null. `plan`: the statements shown are of this very selection. */
export function applyWhy(a: Apply, to: Targets, state: { ticked: number; stale: boolean; reading: boolean; plan: boolean; writing: boolean; database: string; readingFile?: boolean }): string | null {
  if (state.stale) return "Reading the table's changes";
  if (!state.ticked) return "Tick a change first";
  if (!to.client && !to.database && !to.file) return "Choose where the changes go: the client, the server or both";
  if (to.file && state.readingFile) return "Reading the server's file";
  // Until the database is read its part is missing from the button: pressed now, only the client would be saved.
  if (to.database && state.reading) return "Reading the database";
  if (to.file && !a.file.length) return "The server's file takes none of the ticked changes";
  // One save writes the server's file with the client, another the database with the client: never both in one press.
  if (a.file.length && sent(a)) return "The server's file and the database are saved one after the other: untick one of them";
  if (!a.keep.length && !sent(a) && !a.file.length) return "The database has nothing to change for the ticked changes";
  if (!sent(a)) return null;
  if (!state.plan) return "Making the statements";
  return state.writing ? null : `${state.database} is read only: switch Writing on, export the SQL, or untick the database`;
}

/** Why no plan could be made, as Review says it. The check behind it is the one the database comparison uses, whose
 *  words name that page's button: here the button that reads everything again is "Make the plan again". */
export function planWords(why: string): string {
  return why.replace(/\bCompare again\b/g, "Make the plan again");
}

/** The link to the server's database ended while it was ticked here: what that means for this save. Null while it
 *  holds, or when the database was no part of the save. */
export function linkLost(was: { online: boolean; ticked: boolean }, online: boolean): string | null {
  if (online || !was.online || !was.ticked) return null;
  return "The server's database is no longer connected, so it is no part of this save any more. Every change typed is still here: connect it again to send them there, or save the client without it.";
}

/** What stays unsaved once `a` is applied, in words. */
export function restWords(total: number, a: Apply): string {
  const stay = (n: number, what: string) => `${count(n, what)} ${n === 1 ? "stays" : "stay"} in the table, unsaved`;
  if (a.keep.length) return total > a.keep.length ? stay(total - a.keep.length, "other change") : "Nothing stays unsaved in the table";
  if (!total) return "";
  return sent(a) || a.file.length ? `The client's file is not touched: ${stay(total, "change")}` : "";
}

/** The table's checks that are about a row with a change listed, errors first. */
export function issuesOf(issues: readonly Issue[], changes: readonly TableChange[]): Issue[] {
  const rows = new Set(changes.filter((c) => c.row !== null).map((c) => JSON.stringify(c.path.slice(0, 2))));
  const about = issues.filter((i) => rows.has(JSON.stringify(i.path.slice(0, 2))));
  return [...about.filter((i) => i.severity === "error"), ...about.filter((i) => i.severity !== "error")];
}
