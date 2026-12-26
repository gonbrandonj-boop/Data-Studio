// The rules of a review's plan (lib/legacy/reviewApi.ts): what the window asks to be planned, what a database says of a
// value (six things that are not a value, told apart), which changes are held differently by the server and need a
// choice before anything is sent, and the words of each place a plan writes to and of each place read again.
// Pure: no React, no Tauri.
import type { TableChange } from "../../lib/api";
import type { Beside, MobEdits } from "../../lib/legacy/dbApi.ts";
import type { Asked, Check, Destination, ReviewPlan } from "../../lib/legacy/reviewApi.ts";
import { PAIRED } from "../legacy/pairedTables.ts";
import { changeId, type Apply, type DbSide, type FileSide } from "./rules.ts";

/**
 * What a database says of one value. `value`: it holds one. The other six are never shown alike:
 * `null`: the row is there and the column holds no value at all; `empty`: it holds a text with nothing in it;
 * `zero`: it holds the number 0; `missingRow`: the table has no row for the record; `unavailable`: nothing was read
 * (no connection, or the reading failed); `notMapped`: the client's field has no column there.
 */
export type DbState = "value" | "null" | "empty" | "zero" | "missingRow" | "unavailable" | "notMapped";

/** A zero as a database writes it: 0, 0.0, -0, 0.00. */
const ZERO = /^-?0+(\.0+)?$/;

/** What `value` is, read from a column that held `isNull`. */
export const stateOfValue = (value: string, isNull: boolean): DbState => (isNull ? "null" : value === "" ? "empty" : ZERO.test(value) ? "zero" : "value");

/** What the database `beside` was read from says of the value `c` changes; null: this review compares it elsewhere
 *  (a value inside a row, a row added or removed), so it says nothing of it. */
export function dbStateOf(c: TableChange, schemaId: string, beside: Beside | null): { state: DbState; value: string } | null {
  if (!(schemaId in PAIRED)) return { state: "notMapped", value: "" };
  if (c.kind !== "cell" || c.row === null || c.list.length !== 1 || c.path.length !== 3) return null;
  if (!beside) return { state: "unavailable", value: "" };
  if (beside.missing.includes(c.row)) return { state: "missingRow", value: "" };
  const found = beside.differences.filter((d) => d.row === c.row && d.grid === c.field);
  const [one] = found;
  if (found.length > 1) return null;
  if (!one) return beside.paired.includes(c.field) ? { state: stateOfValue(c.now, false), value: c.now } : { state: "notMapped", value: "" };
  return { state: stateOfValue(one.database, !!one.databaseNull), value: one.database };
}

/** A database's value in words: never a bare blank, and a NULL never as an empty text. */
export function stateWords(state: DbState, value: string): string {
  switch (state) {
    case "null": return "NULL (no value)";
    case "empty": return "empty text";
    case "zero": return `${value} (zero)`;
    case "missingRow": return "no row for this record";
    case "unavailable": return "not read";
    case "notMapped": return "no column for this field";
    default: return value;
  }
}

/** What happens to a value the server holds differently: `mine` writes the typed value over it; `skip` leaves the
 *  server's as it is (the change still goes wherever else it was sent). */
export type Choice = "mine" | "skip";

/** A change the server holds neither as the table had it nor as it has it now: the three values, shown together.
 *  `noTake`: why the table cannot take the server's value from here. */
export interface Conflict {
  id: string;
  where: "database" | "file";
  was: string;
  now: string;
  theirs: string;
  theirsWords: string;
  noTake: string | null;
}

/** The ticked changes the chosen places hold differently from what the table had before the edit. A place that holds
 *  the old value is just behind (a save brings it up); one that holds the new value has it already. */
export function conflictsOf(
  changes: readonly TableChange[],
  picked: ReadonlySet<string>,
  sides: ReadonlyMap<string, DbSide>,
  files: ReadonlyMap<string, FileSide>,
  to: { database: boolean; file?: boolean },
  beside: Beside | null,
): Conflict[] {
  return changes.flatMap((c): Conflict[] => {
    const id = changeId(c);
    if (c.kind !== "cell" || !picked.has(id)) return [];
    const [db, file] = [sides.get(id), files.get(id)];
    const found: Conflict[] = [];
    if (to.database && db?.kind === "write") {
      const shown = beside?.differences.find((d) => d.key === db.pick.key && d.column === db.pick.column);
      const isNull = !!shown?.databaseNull;
      if (isNull || db.value !== c.was) {
        found.push({ id, where: "database", was: c.was, now: c.now, theirs: db.value, theirsWords: stateWords(stateOfValue(db.value, isNull), db.value), noTake: shown?.noImport ?? null });
      }
    }
    if (to.file && file?.kind === "write" && file.value !== c.was) {
      found.push({ id, where: "file", was: c.was, now: c.now, theirs: file.value, theirsWords: file.value || "empty text", noTake: "Open the two files side by side to take the server's value" });
    }
    return found;
  });
}

/** One name for a conflict's choice: a change can be held differently by the database and by the server's file. The
 *  three values are part of it, so a choice made on one set of values is none for another: the table edited again,
 *  the server's value changed, or another database picked, and the choice is asked for again. */
export const conflictId = (c: Pick<Conflict, "id" | "where" | "was" | "now" | "theirs" | "theirsWords">): string => JSON.stringify([c.where, c.id, c.was, c.now, c.theirs, c.theirsWords]);

/** The conflicts nothing was chosen for yet. */
export const unsettled = (conflicts: readonly Conflict[], choices: Readonly<Record<string, Choice>>): Conflict[] => conflicts.filter((c) => !choices[conflictId(c)]);

/** Why the save waits for a choice, or null. */
export function conflictWhy(conflicts: readonly Conflict[], choices: Readonly<Record<string, Choice>>): string | null {
  const open = unsettled(conflicts, choices).length;
  if (!open) return null;
  return open === 1 ? "The server holds 1 value differently: choose what happens to it" : `The server holds ${open} values differently: choose what happens to each`;
}

/** `sides` and `files` with the conflicts left to the server (`skip`) taken out of what a save writes there. */
export function afterChoices<S extends DbSide | FileSide>(of: ReadonlyMap<string, S>, where: Conflict["where"], conflicts: readonly Conflict[], choices: Readonly<Record<string, Choice>>): Map<string, S> {
  const left = new Set(conflicts.filter((c) => c.where === where && choices[conflictId(c)] === "skip").map((c) => c.id));
  const why = where === "database" ? "Left as the database has it" : "Left as the server's file has it";
  return new Map([...of].map(([id, side]) => [id, left.has(id) ? ({ kind: "none", why } as S) : side]));
}

/** What the window asks to be planned and saved, from what its one button would do. The server's own file is saved
 *  with the client's in one step, both taking the same changes; else the database with the client; else the client. */
export function askedOf(seen: number, a: Apply, o: { index: number; fileSeen: string | null; extra: MobEdits[] }): Asked {
  if (a.file.length && o.fileSeen !== null) return { seen, client: a.keep.length ? a.file : [], file: { keep: a.file, seen: o.fileSeen }, database: null };
  const sends = a.picks.length + o.extra.length + (a.adds?.length ?? 0) > 0;
  return { seen, client: a.keep, file: null, database: sends ? { index: o.index, picks: a.picks, extra: o.extra, adds: a.adds ?? [] } : null };
}

/** Whether there is anything to plan: a plan of nothing is refused, so none is asked for. */
export const asksSomething = (a: Asked): boolean => a.client.length > 0 || !!a.file || !!a.database;

const count = (x: number, one: string): string => `${x.toLocaleString("en-US")} ${one}${x === 1 ? "" : "s"}`;

/** One place a plan writes to, in words: what it is, what goes there, and what the save insists on. */
export function destinationWords(d: Destination): { title: string; detail: string } {
  if (d.kind === "client") return { title: "The client: its change list", detail: `${count(d.changes, "change")}. Save on the client writes the list into data.sah and data.saf.` };
  if (d.kind === "file") return { title: `The server's own file: ${d.name}`, detail: `${count(d.changes, "value")}, written with the client's in one step. On the disk: ${d.path}` };
  const parts = [d.values && count(d.values, "value"), d.added && count(d.added, "new row")].filter(Boolean).join(" and ");
  return {
    title: `The server's database: ${d.database}, on ${d.server}`,
    detail: `${parts || "Nothing"}. ${expectsWords(d.rows)}${d.writing ? "" : " Writing is off: nothing can be sent."}`,
  };
}

/** What one transaction must write, or it is taken back whole. */
export const expectsWords = (rows: number): string => `One transaction: expects exactly ${count(rows, "row")}; another number takes everything back.`;

/** The plan's own name, short: enough to tell two plans apart and to find its record. */
export const planName = (plan: Pick<ReviewPlan, "id">): string => plan.id.slice(0, 12);

const PLACE: Record<Check["destination"], string> = { client: "The client's change list", file: "The server's file", database: "The database" };

/** One place read again after a save, in words. A place that could not be read is never said to hold the values. */
export function checkWords(c: Check): { ok: boolean; text: string } {
  const place = PLACE[c.destination];
  if (c.ok) return { ok: true, text: `${place} holds what was saved. ${c.how}` };
  return { ok: false, text: `${place} was not confirmed. ${c.how} ${c.wrong.join(" ")}`.trim() };
}

/** What a save did, for the one who is not looking at Review any more (it was closed, or its table was, while the
 *  save ran): never silent, and never more than the checks say. */
export function awayWords(table: string, checks: readonly Check[], notes: readonly string[], record: string | null): string {
  const failed = checks.filter((c) => !c.ok).length;
  const read = allConfirmed(checks) ? "every place was read again and holds it" : failed ? `${failed} of ${checks.length} place${checks.length === 1 ? "" : "s"} could not be confirmed when read again` : "no place was read again";
  return [`Review changes of ${table}: the save was made; ${read}.`, ...notes, record ? `Its record: ${record}` : "No record of it was kept."].join(" ");
}

/** Every place read again and holding it: what "Studio-verified" means for one save. Never true for no check at all. */
export const allConfirmed = (checks: readonly Check[]): boolean => checks.length > 0 && checks.every((c) => c.ok);
