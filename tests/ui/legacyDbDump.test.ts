// The words and rules of "Save the database…" (src/features/legacy/dbDumpWords.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import type { DumpChange } from "../../src/lib/legacy/dbApi.ts";
import type { Connection } from "../../src/lib/legacy/setupApi.ts";
import { changesText, differing, dumpName, firstTarget, otherSource, requestOf, savedText, wholeText, wrongDialect } from "../../src/features/legacy/dbDumpWords.ts";

const table = (name: string, more: Partial<DumpChange> = {}): DumpChange => ({ table: name, changed: 0, added: 0, removed: 0, whole: false, ...more });

test("a script starts in the connection's own dialect, a SQLite file's in SQL Server's", () => {
  assert.equal(firstTarget("postgres"), "postgres");
  assert.equal(firstTarget("sqlServer"), "sqlServer");
  assert.equal(firstTarget("sqlite"), "sqlServer");
  assert.equal(firstTarget(undefined), "sqlServer");
});

test("a database file is always a full copy in one file; a full copy is compared with nothing", () => {
  const original = { kind: "original" } as const;
  assert.deepEqual(requestOf("full", original, "database", "postgres", true), { what: "full", against: null, target: "database", each: false });
  assert.deepEqual(requestOf("changes", original, "database", "postgres", true), { what: "changes", against: original, target: "postgres", each: true });
  assert.deepEqual(requestOf("changes", { kind: "connection", index: 2 }, "sqlite", "sqlite", false), { what: "changes", against: { kind: "connection", index: 2 }, target: "sqlite", each: false });
});

test("the file name offered holds the database, the dialect, what and the day", () => {
  const day = new Date(2026, 11, 6);
  assert.equal(dumpName("PS_GameDefs", { what: "full", target: "sqlServer" }, day), "PS_GameDefs-sqlserver-full-2026-12-06.sql");
  assert.equal(dumpName("D:\\Server\\PS.GameDefs.db3", { what: "changes", target: "postgres" }, day), "PS.GameDefs-postgresql-changes-2026-12-06.sql");
  assert.equal(dumpName("a:b", { what: "full", target: "database" }, day), "a_b-full-2026-12-06.db");
});

test("only tables that differ are counted; one that is emptied and filled again always is", () => {
  assert.equal(changesText([table("Items")]), "Nothing changed: there is nothing to save.");
  const tables = [table("Items", { changed: 1200, added: 1 }), table("Mobs"), table("Skills", { whole: true }), table("MobItems", { removed: 3 })];
  assert.deepEqual(differing(tables).map((t) => t.table), ["Items", "Skills", "MobItems"]);
  assert.equal(changesText(tables), "3 tables differ: 1,200 rows changed, 1 added, 3 removed.");
  assert.equal(changesText([table("Items", { changed: 1 })]), "1 table differs: 1 row changed, 0 added, 0 removed.");
});

test("the tables emptied first are named with what is lost", () => {
  assert.equal(wholeText([table("Items", { changed: 2 })]), null);
  assert.match(wholeText([table("Log", { whole: true })]) ?? "", /^Log is emptied and filled again: it has no key .* in it is replaced\.$/);
  assert.match(wholeText([table("Log", { whole: true }), table("Guide", { whole: true })]) ?? "", /^Log, Guide are emptied and filled again: they have no key/);
});

test("a script in another dialect than the database compared with is said", () => {
  const other: Connection = { engine: "postgres", host: "127.0.0.1", port: 5432, database: "ps_live", user: "a", state: "readOnly" };
  assert.equal(wrongDialect(other, "sqlServer"), "ps_live is PostgreSQL: a SQL Server script does not run on it.");
  assert.equal(wrongDialect(other, "postgres"), null);
  assert.equal(wrongDialect(undefined, "sqlServer"), null, "the file as first saved");
});

test("a file that came from another engine than the script is for is said", () => {
  assert.equal(otherSource("postgres", "changes", "sqlServer"), "This file came from PostgreSQL: a SQL Server script does not run on that server.");
  assert.match(otherSource("sqlServer", "full", "sqlite") ?? "", /^This file came from SQL Server: in a SQLite script some columns get other types/);
  for (const target of ["postgres", "database"] as const) assert.equal(otherSource("postgres", "full", target), null);
  assert.equal(otherSource("sqlite", "full", "sqlServer"), null);
});

test("what was saved is said in numbers", () => {
  const saved = { path: "D:\\x.sql", files: 1, tables: 31, rows: 245112, notes: [] };
  assert.equal(savedText(saved, "full"), "245,112 rows of 31 tables are saved in 1 file.");
  assert.equal(savedText({ ...saved, files: 3, tables: 3, rows: 1 }, "changes"), "1 change of 3 tables is saved in 3 files.");
  assert.equal(savedText({ ...saved, files: 0 }, "changes"), "Nothing changed: no file was written.");
});
