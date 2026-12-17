import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CERTIFICATE_WORDS, choicesFor, connectionOf, connectWhy, DATABASE_HINT, draftOf, HOST_HINT, NEW_DRAFT, NO_ENCRYPTION_WORDS, usesWindows, withEngine, type Draft } from "../../src/features/legacy/db.ts";

// A made-up password: only ever looked for.
const TYPED = "made-up-pw";
/** A new connection with a database's name typed. */
const GIVEN: Draft = { ...NEW_DRAFT, database: "PS_GameDefs" };

test("a new connection is SQL Server on this PC with Windows sign-in, which needs no user and no password", () => {
  assert.equal(usesWindows(NEW_DRAFT), true);
  assert.equal(connectWhy(GIVEN, ""), null);
  assert.deepEqual(connectionOf(GIVEN), { engine: "sqlServer", host: "127.0.0.1", port: 1433, database: "PS_GameDefs", user: "" });
});

test("a new connection names no database: Connect unchanged never reaches a live server's PS_GameDefs", () => {
  assert.equal(NEW_DRAFT.database, "");
  assert.equal(connectWhy(NEW_DRAFT, ""), "Give the database's name: a copy of the old server's PS_GameDefs");
  assert.match(DATABASE_HINT, /^A copy of the old server.s PS_GameDefs/);
  assert.match(DATABASE_HINT, /never the live server's own/);
});

test("a SQL Server user and PostgreSQL wait for the user and the password; nothing of the password is in what is sent", () => {
  const sql: Draft = { ...GIVEN, windows: false };
  assert.equal(connectWhy(sql, TYPED), "Give the user");
  assert.equal(connectWhy({ ...sql, user: "sa" }, ""), "Give the password");
  assert.equal(connectWhy({ ...sql, user: "sa" }, TYPED), null);
  const pg = withEngine({ ...GIVEN, user: " postgres " }, "postgres");
  assert.equal(usesWindows(pg), false, "Windows sign-in is SQL Server's only");
  assert.equal(connectWhy(pg, ""), "Give the password");
  const sent = connectionOf(pg);
  assert.deepEqual(sent, { engine: "postgres", host: "127.0.0.1", port: 5432, database: "PS_GameDefs", user: "postgres" });
  assert.doesNotMatch(JSON.stringify(sent), new RegExp(TYPED));
});

test("the host, port and database are asked; an instance name asks for the port instead", () => {
  assert.equal(connectWhy({ ...NEW_DRAFT, host: " " }, ""), "Give the server's host");
  assert.match(connectWhy({ ...NEW_DRAFT, host: ".\\SQLEXPRESS" }, "") ?? "", /TCP port, not an instance name/);
  for (const port of ["", "0", "65536", "14.33", "x"]) assert.match(connectWhy({ ...NEW_DRAFT, port }, "") ?? "", /port/, port);
  assert.equal(connectWhy({ ...GIVEN, database: " " }, ""), "Give the database's name: a copy of the old server's PS_GameDefs");
});

test("switching the engine moves only the usual port; a kept connection comes back as typed", () => {
  assert.equal(withEngine(NEW_DRAFT, "postgres").port, "5432");
  assert.equal(withEngine({ ...NEW_DRAFT, port: "60922" }, "postgres").port, "60922");
  const kept = { engine: "sqlServer" as const, host: "10.0.0.5", port: 1500, database: "PS_GameDefs", user: "", state: "offline" as const };
  assert.deepEqual(draftOf(kept), { engine: "sqlServer", host: "10.0.0.5", port: "1500", database: "PS_GameDefs", windows: true, user: "", file: "" });
  assert.equal(draftOf({ ...kept, user: "sa" }).windows, false);
  assert.deepEqual(connectionOf(draftOf(kept)), { engine: "sqlServer", host: "10.0.0.5", port: 1500, database: "PS_GameDefs", user: "" });
});

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the Databases root's dialog loads in its own chunk and its commands are registered", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const DbConnect = lazy\(\(\) => import\("\.\/DbConnect"\)\);/);
  assert.match(read("src/features/legacy/LegacyHome.tsx"), /<Suspense fallback=\{<div role="dialog" aria-busy="true" aria-label="Loading the connection" \/>\}>/);
  const lib = read("src-tauri/src/lib.rs");
  for (const command of ["legacy_db_connect", "legacy_db_disconnect"]) assert.match(lib, new RegExp(`commands::legacy_db::${command},`));
  // The password field is never filled back: the form clears it once sent.
  assert.match(read("src/features/legacy/DbConnect.tsx"), /const sent = windows \? null : password;\n\s*setPassword\(""\);/);
});

test("a database elsewhere is said to connect encrypted, and a password typed is let go on switching to Windows sign-in", () => {
  for (const engine of ["sqlServer", "postgres"] as const) {
    assert.doesNotMatch(HOST_HINT[engine], /on this PC only|does not have yet/);
    assert.match(HOST_HINT[engine], /elsewhere/);
  }
  assert.match(read("src/features/legacy/DbConnect.tsx"), /set\(\{ windows: true \}\); setPassword\(""\);/);
});

/** A `&str` constant of the Rust db module, its line continuations joined as Rust joins them. */
const rustWords = (name: string) => {
  const found = read("src-tauri/src/legacy/db/mod.rs").match(new RegExp(`pub\\(crate\\) const ${name}: &str =\\s*"([^"]*)";`));
  assert.ok(found, name);
  return found[1].replace(/\\\n\s*/g, "");
};

test("the dialog's words for a refused certificate and for no encryption are the studio's own", () => {
  assert.equal(CERTIFICATE_WORDS, rustWords("CERTIFICATE"));
  assert.equal(NO_ENCRYPTION_WORDS, rustWords("NO_ENCRYPTION"));
  assert.notEqual(CERTIFICATE_WORDS, NO_ENCRYPTION_WORDS);
});

test("a refused certificate offers trusting it or no encryption, no encryption offers only that, and nothing else offers either", () => {
  assert.deepEqual(choicesFor(`${CERTIFICATE_WORDS}. Nothing was read.`), ["trustCertificate", "unencrypted"]);
  assert.deepEqual(choicesFor(`${NO_ENCRYPTION_WORDS}. Nothing was read.`), ["unencrypted"]);
  for (const other of ["Signing in failed; its words are not shown. Nothing was read.", "SQL Server at far:1433 refused: certificate", ""]) {
    assert.deepEqual(choicesFor(other), []);
  }
});

test("the choice goes with one Connect only: sent with it, then let go, and never kept", () => {
  const dialog = read("src/features/legacy/DbConnect.tsx");
  assert.match(dialog, /setupApi\.connect\(archiveId, connectionOf\(draft\), sent, security\)/);
  assert.match(dialog, /const security = offer && ticked/);
  assert.match(dialog, /setTicked\(null\);\n\s*setOffer\(null\);/);
  assert.match(read("src/lib/legacy/setupApi.ts"), /invoke<\{ jobId: number \}>\("legacy_db_connect", \{ id, connection, password, security \}\)/);
  assert.match(dialog, /Trust this server's own certificate/);
  assert.match(dialog, /Connect without encryption/);
  assert.match(dialog, /the password could be read by anyone between the two PCs/);
});
