// The Connect dialog's rules: a connection being typed, what it sends, and why Connect waits. The
// studio's Rust checks it again before anything is sent. Pure: no React, no Tauri.
import type { Connection, Engine, Security } from "../../lib/legacy/setupApi.ts";

/** A connection as typed: the port as text, and SQL Server's Windows sign-in as a choice (sent as an empty user). A
 *  SQLite file's path is kept apart from the server's fields, so switching the engine loses nothing typed. */
export interface Draft {
  engine: Engine;
  host: string;
  port: string;
  database: string;
  windows: boolean;
  user: string;
  file: string;
}

/** The usual port of each engine; a SQLite file has none. */
export const PORT: Record<Engine, number> = { sqlServer: 1433, postgres: 5432, sqlite: 0 };

/** A new connection: SQL Server on this PC with Windows sign-in. No database is named: PS_GameDefs is a
 *  live server's own name too, so Connect unchanged would reach it; the user names the copy. */
export const NEW_DRAFT: Draft = { engine: "sqlServer", host: "127.0.0.1", port: "1433", database: "", windows: true, user: "", file: "" };

/** The Database field's hint. */
export const DATABASE_HINT = "A copy of the old server's PS_GameDefs, by the name you gave the copy: never the live server's own.";

/** The File field's hint (SQLite). */
export const FILE_HINT = "A SQLite file on this PC holding a copy of the old server's PS_GameDefs. It is never made, and is read only until a save; SQLite may still write its own journal files beside it. No user or password.";
/** The extensions the file picker offers for a SQLite file. */
export const SQLITE_EXTENSIONS = ["db", "sqlite", "sqlite3", "db3"];

export const HOST_HINT: Record<Exclude<Engine, "sqlite">, string> = {
  sqlServer:
    "The host (127.0.0.1 on this PC, or the name or address of a PC elsewhere) and the instance's TCP port, from SQL Server Configuration Manager: TCP/IP, IP Addresses, IPAll. An instance name like .\\SQLEXPRESS finds no port while SQL Server Browser is off. Elsewhere, the connection is encrypted and Windows checks the server's certificate.",
  postgres:
    "The host (127.0.0.1 on this PC, or the name or address of a PC elsewhere) and PostgreSQL's port. Elsewhere, the connection is encrypted and Windows checks the server's certificate.",
};

/** The studio's words when Windows did not accept the server's certificate; the same as the Rust db module's. */
export const CERTIFICATE_WORDS =
  "Windows did not accept this server's certificate (made by the server itself or by an authority this PC does not trust, made for another name, or out of date), so nothing of the sign-in was sent";
/** The studio's words when the server offers no encryption; the same as the Rust db module's. */
export const NO_ENCRYPTION_WORDS = "This server offers no encryption, so nothing of the sign-in was sent";

/** What a Connect that failed with `message` lets the user tick for the next one: none unless the studio's own
 * words say the certificate was refused or there is no encryption. */
export function choicesFor(message: string): Exclude<Security, "checked">[] {
  if (message.startsWith(CERTIFICATE_WORDS)) return ["trustCertificate", "unencrypted"];
  if (message.startsWith(NO_ENCRYPTION_WORDS)) return ["unencrypted"];
  return [];
}

/** The draft of a kept connection; a SQLite file's starts the server's fields from a new connection's. */
export const draftOf = (c: Connection): Draft =>
  c.engine === "sqlite"
    ? { ...NEW_DRAFT, engine: "sqlite", file: c.database }
    : { engine: c.engine, host: c.host, port: String(c.port), database: c.database, windows: c.engine === "sqlServer" && !c.user, user: c.user, file: "" };

/** `d` with its engine set to `engine`: the other engine's usual port becomes this one's. */
export const withEngine = (d: Draft, engine: Engine): Draft => ({
  ...d,
  engine,
  port: d.port === String(PORT[d.engine]) ? String(PORT[engine]) : d.port,
});

/** Whether `d` signs in with Windows: SQL Server only. */
export const usesWindows = (d: Draft): boolean => d.engine === "sqlServer" && d.windows;

/** Whether a password is asked for `d`: not for Windows sign-in, nor for a SQLite file. */
export const asksPassword = (d: Draft): boolean => d.engine !== "sqlite" && !usesWindows(d);

/** What Connect sends for `d`, trimmed. A SQLite file is its path alone. */
export const connectionOf = (d: Draft): Omit<Connection, "state"> =>
  d.engine === "sqlite"
    ? { engine: "sqlite", host: "", port: 0, database: d.file.trim(), user: "" }
    : { engine: d.engine, host: d.host.trim(), port: Number(d.port.trim()), database: d.database.trim(), user: usesWindows(d) ? "" : d.user.trim() };

/** Why Connect cannot run for `d` with `password` typed, or null. */
export function connectWhy(d: Draft, password: string): string | null {
  if (d.engine === "sqlite") return d.file.trim() ? null : "Choose the SQLite file: a copy of the old server's PS_GameDefs";
  const port = Number(d.port.trim());
  if (!d.host.trim()) return "Give the server's host";
  if (d.host.includes("\\")) return "Give the host and the instance's TCP port, not an instance name";
  if (!Number.isInteger(port) || port < 1 || port > 65535) return "Give the server's port, 1 to 65535";
  if (!d.database.trim()) return "Give the database's name: a copy of the old server's PS_GameDefs";
  if (usesWindows(d)) return null;
  if (!d.user.trim()) return "Give the user";
  if (!password) return "Give the password";
  return null;
}
