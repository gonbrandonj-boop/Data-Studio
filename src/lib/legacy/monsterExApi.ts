// An old server's monsters, shStudio's monsterEx.SData (src-tauri/src/legacy/monster_ex.rs): the server's script of
// the open table, the table beside the client's monster list or the old server's database, and the file made from that
// database. The database is only read, and a script is only written to a file.

import { invoke } from "@tauri-apps/api/core";
import { api, type Step, type TableState } from "../api";
import { useApp } from "../../stores/app";
import type { Held } from "./dbApi";
import type { ClientChanges } from "./editApi";
import { setupApi, useSetups, type Connection, type Setup } from "./setupApi";

/** The one list of such a table. */
export const MONSTERS: Step[] = ["monsters"];

/** What a script holds: `changes` since the table was opened or from another file, everything as one transaction, or
 *  byte for byte as shStudio writes it. */
export type ScriptForm = "changes" | "everything" | "shStudio";

export interface Script {
  counts: { added: number; changed: number; removed: [number, string][]; places: number };
  bytes: number;
  notes: string[];
}

export type With = { kind: "table"; tableId: number } | { kind: "database"; clientId: number; index: number };

export interface Differs {
  row: number;
  id: number;
  name: string;
  column: string;
  other: string;
  here: string;
  there: string;
  /** The other side has no value (NULL). */
  none: boolean;
  /** The column has no room for the database's number: it cannot be taken. */
  noRoom: boolean;
}

export interface Compared {
  with: string;
  both: number;
  /** The first 3,000; `total` counts all. */
  differences: Differs[];
  total: number;
  onlyHere: [number, string][];
  onlyHereCount: number;
  onlyThere: string[];
  onlyThereCount: number;
  columns: string[];
  problems: string[];
}

export type MakeTo = { kind: "file"; path: string } | { kind: "client"; replace: boolean };

/** A number of the server the file has no room for; `file`: the nearest it can hold. */
export interface Unfit {
  id: number;
  name: string;
  column: string;
  server: string;
  file: number;
}

interface Made {
  monsters: number;
  file: string;
  /** The client has that file already: nothing was made. */
  exists: boolean;
  /** Every number the file has no room for: nothing was made. Sent back as `agreed`, they go in as `file`. */
  unfit: Unfit[];
  notes: string[];
  changes: ClientChanges | null;
}

/** What holds a monster's stats, money and drops: `name` is a monsterEx.SData's or a DBMonsterData.SData's in the client. */
export type MonsterSource = { kind: "database"; connection: Omit<Connection, "state"> } | { kind: "client"; name: string } | { kind: "file"; path: string };

/** One monster of a client's list as its source has it (monster_ex/source.rs). */
export interface FromServer {
  /** `own`: the open list's own file, Episode 8's DBMonsterData.SData. */
  sources: { source: MonsterSource; label: string; own: boolean }[];
  /** The source read, by its place in `sources`; null: there is none. */
  chosen: number | null;
  /** Why the source kept for this client is not the one read. */
  waits: string | null;
  /** Its number there. */
  mob: number;
  /** By the columns of a monsterEx.SData, in an Episode 8 file with more drop places than its nine; null: the database has no value. */
  values: Record<string, string | null>;
  /** A monsterEx.SData's values the client's own file has too. */
  held: Held[];
  /** Its name there, when it is another. */
  named: string | null;
  /** Its row in a monsterEx.SData, and that file's entry in the client. */
  row: number | null;
  entry: number | null;
  /** The source is a DBMonsterData.SData. */
  ep8: boolean;
  /** Its columns in `values` that no server's table is known to have, under the file's own names. */
  others: string[];
  problem: string | null;
}

export const monsterExApi = {
  /** `from`: the source chosen; null: the one the client keeps, else the first there is. `keep`: it was chosen just now, and
   *  the client keeps it. Read only. */
  fromServer: (tableId: number, row: number, from: MonsterSource | null, keep: boolean) => invoke<FromServer>("monster_ex_from_server", { tableId, row, from, keep }),
  /** Without `to`, what the script would do; nothing is written. `database`: read, to say what a script of everything lowers. */
  script: (tableId: number, form: ScriptForm, earlier: string | null, to: string | null = null, database: With | null = null) => invoke<Script>("monster_ex_script", { tableId, form, earlier, to, database }),
  compare: (tableId: number, other: With) => invoke<Compared>("monster_ex_compare", { tableId, with: other }),
  /** One Undo step in the table the values go to; gives its state. */
  take: (tableId: number, other: With, into: "here" | "there", picks: Pick<Differs, "row" | "id" | "column" | "here" | "there">[]) => invoke<TableState>("monster_ex_take", { tableId, with: other, into, picks }),
  make: (tableId: number, index: number, to: MakeTo, agreed: Unfit[] | null = null) => invoke<Made>("monster_ex_make", { tableId, index, to, agreed }),
};

export interface Database {
  clientId: number;
  index: number;
  connection: Connection;
}

/** The open connections of every open client, those of `first` before the others. */
export const databasesOf = (setups: Record<number, Setup>, first: number): Database[] =>
  Object.entries(setups)
    .flatMap(([id, setup]) => setup.connections.flatMap((connection, index) => (connection.state === "offline" ? [] : [{ clientId: Number(id), index, connection }])))
    .sort((a, b) => Number(b.clientId === first) - Number(a.clientId === first));

/** Reads the setup of every open client again: a window can open before any client's view did. */
export async function readSetups(): Promise<void> {
  const clients = Object.values(useApp.getState().archives).filter((a) => a.client);
  const setups = await Promise.all(clients.map(async (a) => [a.id, await setupApi.get(a.id)] as const));
  useSetups.setState(Object.fromEntries(setups), true);
}

/** Shows a row of the table in its grid: by the monster's own number, the list's identity. */
export async function goToMonster(tableId: number, row: number, valid?: () => boolean): Promise<void> {
  const view = await api.tableView(tableId, MONSTERS, row, 1, "", []);
  const key = view.rows[0]?.cells[view.columns.findIndex((c) => c.key === "mobid")]?.text ?? row;
  useApp.getState().focusTable(tableId, { path: MONSTERS, key, row, valid });
}
