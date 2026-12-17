import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { asksPassword, connectionOf, connectWhy, draftOf, FILE_HINT, NEW_DRAFT, PORT, SQLITE_EXTENSIONS, withEngine, type Draft } from "../../src/features/legacy/db.ts";
import { DIALECT_LABEL, DIALECTS, scriptName } from "../../src/features/legacy/dbPairs.ts";
import { connectionText, ENGINE_LABEL } from "../../src/features/legacy/setup.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const FILE = "C:\\Copies\\ps_gamedefs.db";

test("SQLite connects to a file: no host, port, user or password is asked or sent", () => {
  const lite: Draft = withEngine(NEW_DRAFT, "sqlite");
  assert.equal(asksPassword(lite), false);
  assert.equal(connectWhy(lite, ""), "Choose the SQLite file: a copy of the old server's PS_GameDefs");
  assert.equal(connectWhy({ ...lite, file: "  " }, ""), "Choose the SQLite file: a copy of the old server's PS_GameDefs");
  const chosen = { ...lite, file: ` ${FILE} `, user: "sa" };
  assert.equal(connectWhy(chosen, ""), null);
  assert.deepEqual(connectionOf(chosen), { engine: "sqlite", host: "", port: 0, database: FILE, user: "" });
  assert.equal(PORT.sqlite, 0);
  assert.match(FILE_HINT, /never made/);
  // It does not claim the file is left untouched: SQLite may still write its WAL or a hot journal's rollback beside it.
  assert.doesNotMatch(FILE_HINT, /as it is/);
  assert.match(FILE_HINT, /beside it/);
  assert.deepEqual(SQLITE_EXTENSIONS, ["db", "sqlite", "sqlite3", "db3"]);
});

test("switching to SQLite and back loses nothing typed", () => {
  const typed: Draft = { ...NEW_DRAFT, host: "10.0.0.5", port: "1500", database: "PS_GameDefs_Copy", windows: false, user: "sa" };
  const lite = { ...withEngine(typed, "sqlite"), file: FILE };
  assert.deepEqual(withEngine(lite, "sqlServer"), { ...typed, file: FILE });
  assert.equal(withEngine(withEngine(NEW_DRAFT, "sqlite"), "postgres").port, "5432", "the usual port follows the engine");
  // A server's draft keeps its own password rule.
  assert.equal(asksPassword(typed), true);
  assert.equal(asksPassword(NEW_DRAFT), false);
});

test("a kept SQLite connection comes back as its file and is said by its path", () => {
  const kept = { engine: "sqlite" as const, host: "", port: 0, database: FILE, user: "", state: "offline" as const };
  const draft = draftOf(kept);
  assert.deepEqual(draft, { ...NEW_DRAFT, engine: "sqlite", file: FILE });
  assert.deepEqual(connectionOf(draft), { engine: "sqlite", host: "", port: 0, database: FILE, user: "" });
  assert.equal(connectionText(kept), `${FILE} (SQLite)`);
  assert.equal(ENGINE_LABEL.sqlite, "SQLite");
});

test("scripts can be written in SQLite's dialect", () => {
  assert.deepEqual(DIALECTS, ["sqlServer", "postgres", "sqlite"]);
  assert.equal(DIALECT_LABEL.sqlite, "SQLite");
  assert.equal(scriptName("Items", "sqlite"), "Items-sqlite.sql");
  assert.equal(scriptName("Items", "sqlServer"), "Items-sqlserver.sql");
  for (const dialog of ["DbSync.tsx", "DbTables.tsx"]) assert.match(read(`src/features/legacy/${dialog}`), /\{DIALECTS\.map\(\(d\) => <option key=\{d\} value=\{d\}>/, dialog);
});

test("the Connect dialog offers SQLite, picks its file as files are opened, and sends no password for it", () => {
  const dialog = read("src/features/legacy/DbConnect.tsx");
  assert.match(dialog, /\(\["sqlServer", "postgres", "sqlite"\] as const\)\.map\(\(engine\)/);
  assert.match(dialog, /api\.pickFile\("Choose a SQLite file", SQLITE_EXTENSIONS, "SQLite database"\)/);
  assert.match(dialog, /const windows = !asksPassword\(draft\);/);
  assert.match(dialog, /const sent = windows \? null : password;/);
  assert.match(dialog, /<Field label="File" hint=\{FILE_HINT\}>/);
  assert.match(read("src/lib/legacy/setupApi.ts"), /export type Engine = "sqlServer" \| "postgres" \| "sqlite";/);
  // The Rust side knows the same engine, by the same name.
  assert.match(read("src-tauri/src/legacy/setup.rs"), /    Postgres,\n(    \/\/\/.*\n)*    Sqlite,\n\}/);
  assert.match(read("src-tauri/Cargo.toml"), /^rusqlite = \{ version = "=\d+\.\d+\.\d+", features = \["bundled"[^\]]*\] \}$/m);
});
