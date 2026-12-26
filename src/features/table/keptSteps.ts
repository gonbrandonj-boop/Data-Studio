// The table's crash journal as the window sees it (src-tauri table_journal.rs): what its bar says. Pure, so the words
// are tested without a window; the commands are in StepsKept.tsx.
import type { Step, TableState } from "../../lib/api.ts";
import type { TypedOne } from "./typedKeep.ts";

/** A journal left of the table by a studio that stopped (`Found`). */
export interface StepsFound {
  file: string;
  /** When it was started, in milliseconds since 1970. */
  at: number;
  studio: string;
  /** The steps it would bring back onto the table as it is now. */
  steps: number;
  /** Whether it is of the table as it is on disk now; one that is not is never brought back. */
  fits: boolean;
  why: string | null;
  /** Its last step was cut short by the stop. */
  torn: boolean;
  /** Actions over several tables the stop cut off: this table's part of each is not among `steps`. */
  cutOff?: StepsPart[];
  /** Whether an action over several tables was whole hangs on a journal that does not read just now (`why` names it). */
  unsure?: boolean;
}

/** What the second button of a journal that waits for another to read does, and what it gives up. */
export const WITHOUT_TITLE = "Brings the edits back without this table's part of an action over several tables that the unread journal may have said was whole. That part is not brought back later.";

/** An action over several tables, as a journal names this table's part of it (`Part`). */
export interface StepsPart { name: string; tables: string[] }

/** What bringing a journal back did (`Recovered`). */
export interface StepsBack {
  brought: number;
  of: number;
  stopped: string | null;
  broke: number;
  takenBack: boolean;
  /** Actions the stop cut off: this table's part of each was not brought back, and no table's is. */
  cutOff?: StepsPart[];
  /** Edits brought back that are this table's part of an action over several tables. */
  parts?: StepsPart[];
  /** Actions that were undone in some of their tables and not in others when the studio stopped. */
  apart?: StepsPart[];
  state: TableState;
}

const count = (n: number, one: string) => `${n.toLocaleString("en-US")} ${one}${n === 1 ? "" : "s"}`;

const over = (p: StepsPart) => `‘${p.name}’ over ${p.tables.join(", ")}`;

/** What is said of actions over several tables that a stop cut off: no table gets its part of one back. */
export function cutOffWords(parts: readonly StepsPart[] | undefined): string {
  if (!parts?.length) return "";
  const each = parts.map(over).join("; ");
  return `The studio stopped while ${each} was being written. It is brought back in none of its tables, so that none holds a part of it: do it again once the edits are back.`;
}

/** What the bar says of a left journal. `when`: its start, already in words. */
export function foundWords(f: StepsFound, when: string): string {
  if (!f.fits) return `Edits from ${when} were kept, but not for this table as it is now. ${f.why ?? ""}`.trim();
  const cut = f.torn ? " The last one was cut short by the stop and is not among them." : "";
  const said = f.why ? ` ${f.why}` : "";
  const off = cutOffWords(f.cutOff);
  return `The studio stopped on ${when} with ${count(f.steps, "edit")} of this table not saved.${cut}${said}${off ? ` ${off}` : ""}`;
}

/** What is said once a journal was brought back; `tone` warn: not all of it came back. */
export function backWords(b: StepsBack): { tone: "ok" | "warn"; text: string } {
  const parts = [`${count(b.brought, "edit")} brought back, not saved yet`];
  if (b.stopped) parts.push(`${count(b.of - b.brought, "edit")} could not be: ${b.stopped}`);
  if (b.broke > 0) parts.push(`${count(b.broke, "edit")} of that run failed part way; check the rows they touched`);
  if (b.takenBack) parts.push("the changes left out of the last save are still taken back: Undo gives them back");
  // Whole when the studio stopped, but here only this table's edit is back: the others have theirs in their own kept edits.
  const whole = b.stopped ? [] : (b.parts ?? []);
  if (whole.length) parts.push(`${whole.map(over).join("; ")} changed those tables together: here this table's part is back, and each of the others has its part once its own kept edits are brought back. Undo then takes them back together; before that it asks`);
  const apart = b.apart ?? [];
  if (apart.length) parts.push(`${apart.map(over).join("; ")} was undone in some of those tables and not in the others when the studio stopped: it is a step of its own in each table now, so undo or redo it in each`);
  const off = cutOffWords(b.cutOff);
  const warn = b.stopped || b.broke > 0 || b.takenBack || whole.length > 0 || apart.length > 0 || off !== "";
  return { tone: warn ? "warn" : "ok", text: `${parts.join(". ")}.${off ? ` ${off}` : ""}` };
}

/** The question before a left journal is given up. */
export const dropWords = (f: StepsFound) =>
  f.fits ? `Give up ${count(f.steps, "edit")}? They cannot be brought back afterwards.` : "Remove these kept edits? They cannot be brought back afterwards.";

/** What studios that stopped left of one table of an open client, told before that table is opened (`LeftOf`). */
export interface TableLeft {
  archiveId: number;
  /** The table's place among the client's files. */
  entry: number;
  table: string;
  /** When the newest of its left journals was started, in milliseconds since 1970; 0 when none of them reads. */
  at: number;
  /** The edits those journals would bring back onto the table as its bytes are now. null: not known before the
   *  table is opened (its bytes are none a journal names, or a journal does not read). */
  steps: number | null;
  /** Why a left journal of it does not read. */
  unread: string | null;
}

/** A table with edits a stopped studio left, as Home and its client's page say it. `client`: named where tables of
 *  several clients are listed together. `when`: null where no journal says when (`at` 0). An unknown count is never
 *  said as none: the table is named, and opening it says what can be brought back. */
export function leftWords(l: Pick<TableLeft, "table" | "steps" | "unread">, client: string | null, when: string | null): string {
  const name = `${l.table}${client ? ` of ${client}` : ""}`;
  if (l.unread) return `${name}: a studio that stopped left edits of this table that could not be read here (${l.unread}). Opening the table names them.`;
  const stopped = when ? `the studio stopped on ${when}` : "a studio stopped";
  if (l.steps === null) return `${name}: ${stopped} and may have left edits of this table. Opening it says what can be brought back.`;
  return `${name}: ${stopped} with ${count(l.steps, "edit")} not saved.`;
}

/** What the button of such a table says it does. */
export const LEFT_TITLE = "Opens the table. Its own bar then says exactly what can be brought back, and asks before anything is given up.";

/** Said by a table's own bar once kept edits or typed text were brought back or given up, so that a list of them
 *  shown beside the table looks again. */
export const KEPT_CHANGED = "studio:kept-changed";

/** The newest reply only: `take(n)` says whether the reply to the `n`th asking is still the one to show. An older
 *  asking that answers late is dropped, so the list never goes back to what was true before. */
export function newestOnly(): { ask: () => number; take: (n: number) => boolean } {
  let asked = 0;
  return { ask: () => ++asked, take: (n) => n === asked };
}

/** The tables of one client only (`archiveId`), or of every open client. */
export const leftOf = <T extends Pick<TableLeft, "archiveId">>(all: readonly T[], archiveId?: number): T[] =>
  archiveId === undefined ? [...all] : all.filter((l) => l.archiveId === archiveId);

/** Typed text a studio that stopped left of the table (`TypedFound`). */
export interface TypedFound { file: string; at: number; typed: TypedOne[] }

/** 1st, 2nd, 3rd, 4th, 11th, 21st: a place in a list that reads the same however the list numbers its rows. */
export function ordinal(n: number): string {
  const tens = n % 100, ones = n % 10;
  const end = tens >= 11 && tens <= 13 ? "th" : ones === 1 ? "st" : ones === 2 ? "nd" : ones === 3 ? "rd" : "th";
  return `${n.toLocaleString("en-US")}${end}`;
}

/** Where text was typed, in words: the list, the row by its place, the value. The place is said as "1st row", never as
 *  a number: the grid numbers its rows its own way (an item table's first row is 0), and "row 1" beside it would
 *  point at the wrong row. */
export function placeWords(path: Step[]): string {
  const said = path.map((step) => (typeof step === "number" ? `${ordinal(step + 1)} row` : String(step)));
  return said.join(" › ");
}
