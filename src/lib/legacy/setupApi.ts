// A client's setup: the old server's Data folder and the database connections beside the client,
// kept in its place, so they come back when it opens again. Nothing here reads the server's files.

import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";

/** `sqlite`: a file on this PC, its path kept as `database`, with no host, port or user. */
export type Engine = "sqlServer" | "postgres" | "sqlite";
/** Offline, or open Read only; Writing once that is on. */
export type ConnectionState = "offline" | "readOnly" | "writing";

/** How one Connect is secured: checked by Windows, or as the user ticked after a refusal. Never kept. */
export type Security = "checked" | "trustCertificate" | "unencrypted";

/** A connection to one of the old server's databases; never a password. */
export interface Connection {
  engine: Engine;
  host: string;
  port: number;
  database: string;
  /** Empty for SQL Server's Windows sign-in. */
  user: string;
  state: ConnectionState;
}

/** The old server's Data folder linked to the client; `gone` says why it cannot be found. */
interface ServerFolder {
  path: string;
  name: string;
  gone: string | null;
}

export interface Setup {
  server: ServerFolder | null;
  connections: Connection[];
}

export const setupApi = {
  get: (id: number) => invoke<Setup>("legacy_setup", { id }),
  /** "Reveal in File Explorer": the open client's own folder in Windows' file window. */
  showFolder: (id: number) => invoke<void>("legacy_client_show", { id }),
  /** Choose: links the folder `path` to the client open as `id`, replacing a linked one; only the setup changes. */
  chooseServer: (id: number, path: string) => invoke<Setup>("legacy_setup_server", { id, path }),
  /** A folder dropped on the Server root: linked only when no folder is linked, even one that cannot be found now. */
  dropServer: (id: number, path: string) => invoke<Setup>("legacy_setup_drop", { id, path }),
  unlinkServer: (id: number) => invoke<Setup>("legacy_setup_unlink", { id }),
  /** Connects to `connection` read only, as a job; `password` for a SQL user or PostgreSQL, null for Windows
   *  sign-in. It is sent once and never comes back. */
  connect: (id: number, connection: Omit<Connection, "state">, password: string | null, security: Security) =>
    invoke<{ jobId: number }>("legacy_db_connect", { id, connection, password, security }),
  /** Closes every open connection of the client; they stay in its setup, Offline. */
  disconnect: (id: number) => invoke<Setup>("legacy_db_disconnect", { id }),
};

/** Each open client's setup as last read, by archive id. The client's view reads it; the status line shows it. */
export const useSetups = create<Record<number, Setup>>(() => ({}));
