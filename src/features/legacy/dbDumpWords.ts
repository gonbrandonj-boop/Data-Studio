// The rules and words of "Save the database…" (DbDump.tsx). Pure: no React, no Tauri.
import type { DumpChange, Dumped, DumpRequest, DumpTarget } from "../../lib/legacy/dbApi.ts";
import type { Connection, Engine } from "../../lib/legacy/setupApi.ts";
import { DIALECT_LABEL, SCRIPT_SUFFIX } from "./dbPairs.ts";

export type What = DumpRequest["what"];

export const WHATS: readonly [What, string, string][] = [
  ["full", "Full copy", "Makes every table and fills it, for a new, empty database. Run as its first lines say, a script changes nothing where a table exists already."],
  ["changes", "Only what changed", "For your existing server: only the rows and values that differ."],
];
export const FILES: readonly [boolean, string, string][] = [
  [false, "One file", "Run as its first lines say, an error undoes all of it."],
  [true, "One file per table", "Run them in the order of their numbers, each as its first lines say. An error undoes its own file only: those before it stay done."],
];
export const DATABASE_FILE = "One SQLite file that the studio opens and edits without a server.";
export const LEFT_OUT = "The studio never runs a script: you run it on the server yourself. Views, procedures, triggers and foreign keys are not copied.";
export const NO_AGAINST =
  "There is nothing to compare with yet. Connect your server's database to this client too (Add… or Connect… under Databases). A database file that the studio saved needs none: it remembers how it was first saved.";

/** The script a connection gets first: its own engine's; a SQLite file is most often worked on for a SQL Server. */
export const firstTarget = (engine: Engine | undefined): Engine => (!engine || engine === "sqlite" ? "sqlServer" : engine);

/** What is asked for, from what is chosen: a database file is always a full copy and one file. */
export function requestOf(what: What, against: DumpRequest["against"], target: DumpTarget, engine: Engine | undefined, each: boolean): DumpRequest {
  const to = what === "changes" && target === "database" ? firstTarget(engine) : target;
  return { what, against: what === "changes" ? against : null, target: to, each: each && to !== "database" };
}

/** The file name offered: the database (a SQLite file's without its folder and ending), the dialect, what, and the day. */
export function dumpName(database: string, { what, target }: Pick<DumpRequest, "what" | "target">, day: Date): string {
  const name = database.replace(/^.*[\\/]/, "").replace(/\.(db3?|sqlite3?)$/i, "").replace(/[<>:"|?*]/g, "_") || "database";
  const date = [day.getFullYear(), day.getMonth() + 1, day.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
  return target === "database" ? `${name}-${what}-${date}.db` : `${name}-${SCRIPT_SUFFIX[target]}-${what}-${date}.sql`;
}

const count = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** The tables that differ. */
export const differing = (tables: DumpChange[]): DumpChange[] => tables.filter((t) => t.whole || t.changed || t.added || t.removed);

/** What the script changes, above its tables. */
export function changesText(tables: DumpChange[]): string {
  const of = differing(tables);
  if (!of.length) return "Nothing changed: there is nothing to save.";
  const sum = (key: "changed" | "added" | "removed") => of.reduce((all, t) => all + t[key], 0);
  return `${count(of.length, "table differs", "tables differ")}: ${count(sum("changed"), "row")} changed, ${sum("added").toLocaleString("en-US")} added, ${sum("removed").toLocaleString("en-US")} removed.`;
}

/** The warning on the tables a script empties first, or null. */
export function wholeText(tables: DumpChange[]): string | null {
  const names = tables.filter((t) => t.whole).map((t) => t.table);
  if (!names.length) return null;
  const one = names.length === 1;
  return `${names.join(", ")} ${one ? "is" : "are"} emptied and filled again: ${one ? "it has" : "they have"} no key to find a row by. Every row the server has in ${one ? "it" : "them"} is replaced.`;
}

/** A script in a dialect the database compared with does not run, or null. */
export const wrongDialect = (other: Connection | undefined, target: DumpTarget): string | null =>
  other && target !== "database" && other.engine !== target ? `${other.database} is ${DIALECT_LABEL[other.engine]}: a ${DIALECT_LABEL[target]} script does not run on it.` : null;

/** A file's tables that came from another engine than the script is for, or null. */
export const otherSource = (from: Engine, what: What, target: DumpTarget): string | null =>
  from === "sqlite" || target === "database" || from === target
    ? null
    : what === "changes"
      ? `This file came from ${DIALECT_LABEL[from]}: a ${DIALECT_LABEL[target]} script does not run on that server.`
      : `This file came from ${DIALECT_LABEL[from]}: in a ${DIALECT_LABEL[target]} script some columns get other types, which are named after the save.`;

/** What was saved. Its place is shown under it. */
export function savedText({ files, tables, rows }: Dumped, what: What): string {
  if (!files) return "Nothing changed: no file was written.";
  return `${what === "full" ? count(rows, "row") : count(rows, "change")} of ${count(tables, "table")} ${rows === 1 ? "is" : "are"} saved in ${count(files, "file")}.`;
}
