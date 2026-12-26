// An old server's database beside an old client: Writing per open connection (never kept), its
// tables browsed read only, a client table beside its database table ("Use this value", a confirmed save) and `.sql`
// scripts in either dialect; a monster's values and drops, and grades as bags. `index`: the connection's place
// in the client's setup. Values only ever go as parameters.

import { invoke } from "@tauri-apps/api/core";
import type { Only, Step, TableState } from "../api";
import { readAgain } from "./dbChoice";
import type { Engine, Setup } from "./setupApi";

export interface DbColumn {
  name: string;
  kind: string;
  /** Numbered by the database itself (RowID): left out of a script's INSERTs. */
  identity: boolean;
}

/** A page of a table, its values as text (null: NULL). */
export interface DbPage {
  table: string;
  columns: DbColumn[];
  rows: (string | null)[][];
  total: number;
  offset: number;
}

/** A value that differs: `column` is the database's, `grid` the client table's. */
export interface Shown {
  key: string;
  name: string;
  row: number | null;
  column: string;
  grid: string;
  client: string;
  database: string;
  /** The database holds no value there at all (a NULL), shown in `database` as an empty text. */
  databaseNull?: boolean;
  /** Why "Use this value" does not take it. */
  noImport: string | null;
  /** Why a save does not write it. */
  noWrite: string | null;
}

export interface Compared {
  table: string;
  clientRows: number;
  databaseRows: number;
  /** The first 3,000; `total` counts all. */
  differences: Shown[];
  total: number;
  onlyClient: string[];
  onlyClientCount: number;
  notCompared: string[];
  problems: string[];
}

/** Some rows of a client table beside the database: every value of theirs that differs, the client's columns the database
 *  has one for, and the rows it lacks. */
export interface Beside {
  table: string;
  differences: Shown[];
  paired: string[];
  /** The database's columns the client's table has a column for. */
  columns: string[];
  missing: number[];
  /** Each of the missing rows as a review offers to add it (rows.rs). */
  adds: Addable[];
  /** The database's columns the client's file has no value for: what a new row takes from its model. */
  unpaired: string[];
}

/** A row to add to the database: the client row's key, and the key of the database's row whose values fill the columns
 *  the client's file has none for (null: they are left to the database). */
export interface RowAdd { key: string; like: string | null }

/** A client row the database lacks; `like`: the database's row it was copied from, when it has it. */
export interface Addable extends RowAdd { row: number }

/** A monster's values the client's file has no place for, sent with a review's save in the same transaction. */
export interface MobEdits { mob: number; edits: Edit[] }

/** What a save into the database does with the client's file: every unsaved edit staged, only the ones named, or none. */
export type ClientSide = { kind: "whole" } | { kind: "picked"; only: Only } | { kind: "left" };

/** What an open table's marks say of its whole table: the values that differ from the database, and the client's rows it
 *  lacks (not compared). */
export interface Marks {
  table: string;
  database: string;
  differ: number;
  missing: number;
}

/** What the database has for one value of a row: `part`, its place in a list column; `at`, its first byte in an item's
 *  record and how many. `low`: the file holds only the low byte of `text`. */
export interface Held {
  grid: string;
  part: number | null;
  at: [number, number] | null;
  text: string;
  agrees: boolean;
  low: boolean;
}

/** A value picked, with the two values shown: refused when one of them is another by now. */
export interface Pick {
  key: string;
  column: string;
  client: string;
  database: string;
}

/** A save shown before it asks: every statement, the script, and the token that confirms this very plan. */
export interface Plan {
  statements: string[];
  script: string;
  token: string;
  rows: number;
  values: number;
  /** How many of its statements add a row. */
  added: number;
  database: string;
  writing: boolean;
}

/** A save that committed; its script kept in the client's place, or why not (the save stands either way). `undo` is
 *  the script beside it that takes the save back, to read and run by hand; null when none was kept. */
export interface Saved {
  rows: number;
  script: string | null;
  scriptProblem: string | null;
  undo: string | null;
  staged: boolean;
}

/** A monster as its editor shows it: its row of Mobs, and its drop places 1 to 9 (null: no row). */
export interface Monster {
  mob: number;
  columns: DbColumn[];
  values: (string | null)[];
  drops: { place: number; grade: string | null; rate: string | null }[];
}

/** A change to a monster: one of its values, a drop place set, or a drop place cleared (grade 0, rate 0, row kept). */
export type Edit =
  | { kind: "value"; column: string; value: string }
  | { kind: "drop"; place: number; grade: string; rate: string }
  | { kind: "clear"; place: number };

/** A skill level's damage and heal as its editor shows them. Level 100 is a monster's or NPC's skill. */
export interface Skill {
  skill: number;
  level: number;
  name: string | null;
  columns: DbColumn[];
  values: (string | null)[];
}
/** A new value of one of its columns. */
export type Change = { column: string; value: string };

/** The client's items by grade (grade 0: none), the grades monsters drop, and the smallest grade neither uses. */
export interface Grades {
  bags: { grade: number; items: { key: string; name: string; row: number | null }[] }[];
  dropped: number[];
  free: number;
}

/** A drop place that names a grade; `name`: null when Mobs has no such monster, or no names. */
export interface Dropper {
  mob: number;
  name: string | null;
  place: number;
  rate: string;
}

/** `more`: there are more than `places`. `named`: Mobs keeps names. */
export interface Droppers {
  places: Dropper[];
  more: boolean;
  named: boolean;
}

/** A connection for a save of the whole database: its tables, and whether it is a file the studio made, as first saved. */
export interface DumpInfo {
  database: string;
  /** The engine its tables came from: a file the studio saved knows the one it was saved from. */
  engine: Engine;
  tables: string[];
  hasOriginal: boolean;
}

/** What "Only what changed" is held against: the file as it was first saved, or another open connection. */
type Against = { kind: "original" } | { kind: "connection"; index: number };

/** `whole`: no key finds its rows, so the script empties the table and fills it again. */
export interface DumpChange {
  table: string;
  changed: number;
  added: number;
  removed: number;
  whole: boolean;
}

export interface DumpChanges {
  tables: DumpChange[];
  notes: string[];
}

/** A script's dialect, or a SQLite database file (a full copy only). */
export type DumpTarget = Engine | "database";

/** `each`: one file per table, in a new folder. */
export interface DumpRequest {
  what: "full" | "changes";
  against: Against | null;
  target: DumpTarget;
  each: boolean;
}

/** `rows`: the rows written, or the changes. */
export interface Dumped {
  path: string;
  files: number;
  tables: number;
  rows: number;
  notes: string[];
}

export const dbApi = {
  writing: (id: number, index: number, on: boolean) => invoke<Setup>("legacy_db_writing", { id, index, on }),
  tables: (id: number, index: number) => invoke<string[]>("legacy_db_tables", { id, index }),
  browse: (id: number, index: number, table: string, filter: { column: string; value: string } | null, offset: number, limit: number) =>
    invoke<DbPage>("legacy_db_browse", { id, index, table, column: filter?.column ?? null, value: filter?.value ?? null, offset, limit }),
  /** `keep`: rows whose every difference is shown, past the first 3,000 (the items a Set Grade just changed). */
  compare: (tableId: number, index: number, keep: string[] = []) => invoke<Compared>("legacy_db_compare", { tableId, index, keep }),
  /** Rows `rows` of the table beside their rows in the database; nothing is changed. */
  beside: (tableId: number, index: number, rows: number[]) => invoke<Beside>("legacy_db_beside", { tableId, index, rows }),
  /** Marks the table's values that agree with the database at `index` and those that differ, read once per `stamp`; null
   *  takes the marks away. Null: there are none, or a later call answers instead. */
  marks: (tableId: number, index: number | null, stamp: number) => invoke<Marks | null>("legacy_db_marks", { tableId, index, stamp }),
  /** What the database, as read for the marks, has for row `row` of `list`, or for each row (null); none without marks. */
  values: (tableId: number, list: Step[], row: number | null) => invoke<Held[][]>("legacy_db_values", { tableId, list, row }),
  /** "Use this value": one Undo step in the client's table; nothing is saved. */
  import: (tableId: number, index: number, picks: Pick[]) => invoke<TableState>("legacy_db_import", { tableId, index, picks }),
  /** What a save would send; nothing is sent. */
  /** `newBag`: a grade the Grades view gave as a new bag, refused if a database item outside it holds it now. */
  plan: (tableId: number, index: number, picks: Pick[], dialect: Engine | null, newBag: number | null = null, extra: MobEdits[] = [], adds: RowAdd[] = []) =>
    invoke<Plan>("legacy_db_plan", { tableId, index, picks, dialect, newBag, extra, adds }),
  save: (tableId: number, index: number, picks: Pick[], token: string, newBag: number | null = null, client: ClientSide = { kind: "whole" }, extra: MobEdits[] = [], adds: RowAdd[] = []) =>
    invoke<Saved>("legacy_db_save", { tableId, index, picks, token, newBag, client, extra, adds }).finally(readAgain),
  planScript: (tableId: number, index: number, picks: Pick[], dialect: Engine, path: string, extra: MobEdits[] = [], adds: RowAdd[] = []) =>
    invoke<void>("legacy_db_plan_script", { tableId, index, picks, dialect, path, extra, adds }),
  /** Every row of `table` as INSERTs in `dialect`; the rows written. */
  export: (id: number, index: number, table: string, dialect: Engine, path: string) => invoke<number>("legacy_db_export", { id, index, table, dialect, path }),
  dumpInfo: (id: number, index: number) => invoke<DumpInfo>("legacy_db_dump_info", { id, index }),
  dumpChanges: (id: number, index: number, against: Against) => invoke<DumpChanges>("legacy_db_dump_changes", { id, index, against }),
  /** The whole database into `path`: the file, or with `each` the folder the new folder goes into. The database is only read. */
  dump: (id: number, index: number, request: DumpRequest, path: string) => invoke<Dumped>("legacy_db_dump", { id, index, request, path }),
  /** Ends the save or comparison that runs on the connection: it stops at its next page and leaves no file. */
  dumpStop: (id: number, index: number) => invoke<void>("legacy_db_dump_stop", { id, index }),
  monster: (id: number, index: number, mob: number) => invoke<Monster>("legacy_db_monster", { id, index, mob }),
  /** The MobID there of monster `row` of the client's open list; refused when the list cannot be matched with it. */
  mobOf: (tableId: number, index: number, row: number) => invoke<number>("legacy_db_mob_of", { tableId, index, row }),
  /** What a save of `edits` to monster `mob` would send; nothing is sent. */
  monsterPlan: (id: number, index: number, mob: number, edits: Edit[], dialect: Engine | null) =>
    invoke<Plan>("legacy_db_monster_plan", { id, index, mob, edits, dialect }),
  monsterSave: (id: number, index: number, mob: number, edits: Edit[], token: string) =>
    invoke<Saved>("legacy_db_monster_save", { id, index, mob, edits, token }).finally(readAgain),
  skill: (id: number, index: number, skill: number, level: number) => invoke<Skill>("legacy_db_skill", { id, index, skill, level }),
  /** What a save of `changes` to that skill level would send; nothing is sent. */
  skillPlan: (id: number, index: number, skill: number, level: number, changes: Change[]) =>
    invoke<Plan>("legacy_db_skill_plan", { id, index, skill, level, changes }),
  skillSave: (id: number, index: number, skill: number, level: number, changes: Change[], token: string) =>
    invoke<Saved>("legacy_db_skill_save", { id, index, skill, level, changes, token }).finally(readAgain),
  grades: (tableId: number, index: number) => invoke<Grades>("legacy_db_grades", { tableId, index }),
  /** The drop places that name `grade`, by monster, the first 5,000. */
  droppers: (tableId: number, index: number, grade: number) => invoke<Droppers>("legacy_db_droppers", { tableId, index, grade }),
  /** One Undo step in the client's table; nothing is saved. */
  /** Each item with the grade shown for it: one that has another by now is refused. */
  setGrade: (tableId: number, items: [string, number][], grade: string) => invoke<TableState>("legacy_db_set_grade", { tableId, items, grade }),
};
