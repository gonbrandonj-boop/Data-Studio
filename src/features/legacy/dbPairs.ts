// The rules of an old client's tables beside the old server's database: which tables pair,
// which values "Use this value" and a save take, the words of a comparison and a page, and why Save waits. Pure: no
// React, no Tauri.
import type { Compared, DbPage, Marks, Pick, Plan, Shown } from "../../lib/legacy/dbApi.ts";
import type { Connection, ConnectionState, Engine, Setup } from "../../lib/legacy/setupApi.ts";

import { PAIRED } from "./pairedTables.ts";
/** Rows a page of Browse shows. */
export const PAGE = 100;

export const DIALECT_LABEL: Record<Engine, string> = { sqlServer: "SQL Server", postgres: "PostgreSQL", sqlite: "SQLite" };
/** The script dialects, in the order the pickers offer them. */
export const DIALECTS: readonly Engine[] = ["sqlServer", "postgres", "sqlite"];

/** The client's connections that are open, with their place in its setup. */
export const openConnections = (setup: Setup | undefined): { index: number; connection: Connection }[] =>
  (setup?.connections ?? []).flatMap((connection, index) => (connection.state === "offline" ? [] : [{ index, connection }]));

/** The place of `connection` in the client's setup now, open or closed; -1: it is kept no more. */
export const placeOf = (setup: Setup | undefined, c: Connection): number =>
  (setup?.connections ?? []).findIndex((x) => x.engine === c.engine && x.host === c.host && x.port === c.port && x.database === c.database && x.user === c.user);

/** Why a window opened on `connection` cannot read or save now, or null: a save whose end is not known closes it. */
export function closedWhy(setup: Setup | undefined, c: Connection | undefined): string | null {
  if (!c) return null;
  const now = setup?.connections[placeOf(setup, c)];
  return now && now.state !== "offline" ? null : `The connection to ${c.database} is closed. Connect it again to go on; what you typed stays here`;
}

/** The open connection a client's tables are compared with: the one `pick`ed in the Database window while it is open,
 *  else the first. */
export function chosenConnection(setup: Setup | undefined, pick: Connection | undefined): { index: number; connection: Connection } | undefined {
  const open = openConnections(setup);
  return (pick && open.find((c) => c.index === placeOf(setup, pick))) || open[0];
}

/** The database's name in a few words: a SQLite file's own name. */
export const databaseName = (database: string): string => database.split(/[\\/]/).at(-1) || database;

/** What an open table's marks say of it, in words; `ok`: nothing differs and no row is missing. */
export function marksText(m: Marks): { ok: boolean; text: string } {
  const where = databaseName(m.database);
  const missing = m.missing ? `${plural(m.missing, "row")} not in ${m.differ ? "it" : where}` : "";
  if (!m.differ) return { ok: !m.missing, text: missing || `Same as ${where}` };
  return { ok: false, text: [`${plural(m.differ, "value differs", "values differ")} from ${where}`, missing].filter(Boolean).join(", ") };
}

/** Whether a client table of `schemaId` pairs, and why its Database button waits (null: it does not). Undefined: the
 *  table has no button (not an old client's, or no table in the database). */
export function databaseWhy(schemaId: string, setup: Setup | undefined): string | null | undefined {
  if (!(schemaId in PAIRED)) return undefined;
  if (!openConnections(setup).length) return `Connect… a copy of the old server's database on this client's Databases root first: this table pairs with its ${PAIRED[schemaId]}`;
  return null;
}

/** A name column: brought in or saved only when names are wanted. */
export const isName = (column: string): boolean => /name$/i.test(column);

const pickOf = (d: Shown): Pick => ({ key: d.key, column: d.column, client: d.client, database: d.database });
export const pickKey = (p: { key: string; column: string }): string => `${p.key}\n${p.column}`;

/** The differences a "Pick all" takes for `use` ("import" or "save"), names only when `names`. */
export function pickable(differences: Shown[], use: "import" | "save", names: boolean): Shown[] {
  return differences.filter((d) => (use === "import" ? !d.noImport : !d.noWrite) && (names || !isName(d.column)));
}

/** The picked differences still among `differences` that `use` takes, as picks. */
export function picksFor(differences: Shown[], picked: ReadonlySet<string>, use: "import" | "save"): Pick[] {
  return differences.filter((d) => picked.has(pickKey(d)) && !(use === "import" ? d.noImport : d.noWrite)).map(pickOf);
}

const n = (x: number): string => x.toLocaleString("en-US");
const plural = (x: number, one: string, many = `${one}s`): string => `${n(x)} ${x === 1 ? one : many}`;

/** What a comparison found, in words. */
export function comparedText(c: Compared): string {
  const head = `${plural(c.clientRows, "row")} in the client, ${plural(c.databaseRows, "row")} in ${c.table}`;
  if (!c.total) return `${head}: every value compared is the same.`;
  const shown = c.differences.length < c.total ? ` (${n(c.differences.length)} shown)` : "";
  return `${head}: ${plural(c.total, "value differs", "values differ")}${shown}.`;
}

/** The rows only the client has, in words: never added to the database. */
export function onlyClientText(c: Compared): string | null {
  if (!c.onlyClientCount) return null;
  const more = c.onlyClientCount > c.onlyClient.length ? `, and ${n(c.onlyClientCount - c.onlyClient.length)} more` : "";
  return `${plural(c.onlyClientCount, "row")} only in the client (${c.onlyClient.join(", ")}${more}): a save from this window only updates rows the database has. Review changes can add the row of a record changed in the table.`;
}

/** What a window on a database does when it is closed. `away`: a question or the connect dialog is over it. */
export const closing = (w: { saving: boolean; away: boolean; unsaved: string | null }): "stay" | "ask" | "close" => (w.saving || w.away ? "stay" : w.unsaved ? "ask" : "close");

/** Why the shown plan cannot be saved on its connection, which is `state` now, or null. */
export function saveWhy(plan: Plan | null, state: ConnectionState | undefined): string | null {
  if (!plan) return "Show the save first";
  if (state !== "writing") return "This connection is read only: switch Writing on for it first";
  return null;
}

/** The words of the one ask before a save. */
export const confirmText = (plan: Plan): string =>
  `Save ${plural(plan.values, "value")} into ${plural(plan.rows, "row")} of ${plan.database}? The client's file is staged first with every unsaved edit of this table, not only these values; one transaction runs and every row is read back. Any difference rolls it all back, and your values stay in the table.`;

/** Which rows a page shows, in words. */
export function pageText(page: DbPage): string {
  if (!page.total) return `No rows in ${page.table}`;
  return `Rows ${n(page.offset + 1)} to ${n(page.offset + page.rows.length)} of ${n(page.total)} in ${page.table}`;
}

/** A script's file name: the table and the dialect. */
export const SCRIPT_SUFFIX: Record<Engine, string> = { sqlServer: "sqlserver", postgres: "postgresql", sqlite: "sqlite" };
export const scriptName = (table: string, dialect: Engine): string => `${table}-${SCRIPT_SUFFIX[dialect]}.sql`;
