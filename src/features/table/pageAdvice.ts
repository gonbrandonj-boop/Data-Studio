// Words of the "Code pages of open tables" dialog: what each table's texts say of the page they were written in,
// where the page a table has came from, and the page of a client. The backend tells which pages fit
// (legacy/route/pages.rs) and which one a table opens in (legacy/route/page_of.rs); nothing here chooses one.
import type { PageFrom } from "../../lib/api";

/** pages.rs `PageAdvice`. */
export interface PageAdvice {
  tableId: number;
  codePage: string;
  /** Always false: every table can be shown in another page. */
  fixed: boolean;
  /** Its different texts with a letter past ASCII. */
  texts: number;
  /** Each answer: the pages that show every text the same, how many texts do not read in them, and a few of the
   *  table's own texts as the first of the pages shows them (the same texts in every answer). */
  fits: { pages: string[]; unread: number; samples: string[] }[];
  /** Whether the one answer is more than likely: five texts or more, which all read, checked against an alphabet. */
  sure: boolean;
  /** With one answer: how many texts look written in another page than it (rows left in another language). */
  mixed: number;
  problem: string | null;
}

/** pages.rs `PageChange`: `why` when the table keeps the page it had; `notKept` when it has the page but the choice
 *  could not be kept for the next time it opens. */
export interface PageChange {
  tableId: number;
  why: string | null;
  notKept: string | null;
}

/** pages.rs `EntryPage`: the page of one table of a client, by its entry, after a choice for it. */
export interface EntryPage {
  entry: number;
  codePage: string;
  from: PageFrom;
  unsure: boolean;
  /** What became of each open table of that entry. */
  tables: PageChange[];
}

/** The choice that is no page: the table takes what its client, the project or its own texts tell. */
export const AUTOMATIC = "automatic";

/** page_of.rs `ClientPage`: the page of one open client. */
export interface ClientPage {
  /** The page chosen for it, or null: its tables take what their texts tell. */
  chosen: string | null;
  /** The page its tables open in when their own texts tell nothing. */
  codePage: string;
  from: PageFrom;
  codePages: [string, string][];
  /** The open tables that took the page. */
  changed: number[];
  /** The open tables that keep their own, and why. */
  kept: string | null;
}

/** Where a table's page came from, after "Now <page>". */
export const fromWords = (from: PageFrom): string =>
  ({
    table: "chosen for this table",
    client: "chosen for its client",
    project: "the project's",
    texts: "told by its own texts",
    clientTexts: "told by its client's large tables",
    default: "nothing told it",
  })[from];

/** What a client's page is, under its selector. */
export function clientWords(p: ClientPage, name: (label: string) => string): string {
  if (p.chosen) return `Every table of this client is read and written in ${name(p.chosen)}, also the next time it opens.`;
  if (p.from === "project") return `Its tables take the project's page, ${name(p.codePage)}.`;
  if (p.from === "clientTexts") return `Its large tables' texts tell ${name(p.codePage)}. A table whose own texts tell another page takes that one.`;
  return `Its texts tell no page: a table opens in ${name(p.codePage)} unless its own texts tell another.`;
}

/** Why a table's texts may be shown wrong, for its header. */
export const UNSURE = "Its texts have letters that nothing told the code page of, or some that look written in another page, so they may be shown wrong. Open Code pages to read them in each page and choose one for the table or its client. No byte of the file changes.";

const or = (names: string[]) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`);

/** The suggestion for one table, `name` giving a page's name from its label. */
export function adviceWords(a: PageAdvice, name: (label: string) => string): string {
  if (a.problem) return `Its texts could not be read: ${a.problem}`;
  if (!a.texts) return "Its texts have plain letters only: every page shows them the same.";
  const [first, ...more] = a.fits;
  const texts = a.texts === 1 ? "text with a special letter" : `${a.texts} texts with special letters`;
  if (!first) return `No page fits its ${texts} well.`;
  if (more.length) return `Not sure: its ${texts} fit${a.texts === 1 ? "s" : ""} more than one page, and they show different letters: ${a.fits.map((f) => or(f.pages.map(name))).join("; or ")}. Try one and read the names.`;
  const unread = first.unread ? ` ${first.unread} of its ${a.texts} texts ${first.unread === 1 ? "does" : "do"} not read in it.` : "";
  // Rows left in another language: the page still stands, and those texts are shown wrong in it.
  const mixed = a.mixed ? ` ${a.mixed} of its ${a.texts} texts ${a.mixed === 1 ? "looks" : "look"} written in another page, as rows left in another language are: ${a.mixed === 1 ? "it is" : "they are"} shown wrong in this one.` : "";
  if (first.pages.length > 1) return `Fits more than one page, and each shows its texts the same: ${or(first.pages.map(name))}.${unread}${mixed}`;
  return `${a.sure ? "Suggested" : "Probably"}: ${name(first.pages[0]!)}.${unread}${mixed}`;
}

/** A few of the table's own texts as each answer shows them, one line an answer: reading them tells two answers
 *  apart. Nothing for a table whose texts tell nothing to read. */
export function sampleLines(a: PageAdvice, name: (label: string) => string): string[] {
  if (a.problem) return [];
  return a.fits.filter((f) => f.samples.length > 0).map((f) => `In ${name(f.pages[0]!)}: ${f.samples.map((s) => `“${s}”`).join("  ")}`);
}

const count = (n: number) => `${n} table${n === 1 ? "" : "s"}`;

/** Why "Change N tables" does nothing yet, or null. */
export const missing = (page: string, chosen: number): string | null =>
  page && chosen ? null : `${[!chosen && "Tick a table", !page && "choose a code page"].filter(Boolean).join(" and ").replace(/^c/, "C")} first`;

/** What a change did, in one line. */
export function changedWords(said: PageChange[]): string {
  const kept = said.filter((c) => c.why !== null).length;
  const lost = said.filter((c) => c.why === null && c.notKept).length;
  return `Changed ${count(said.length - kept)}.${kept ? ` ${count(kept)} kept the page ${kept === 1 ? "it" : "they"} had: the reason is below ${kept === 1 ? "its" : "each"} name.` : ""}${lost ? ` For ${count(lost)} the choice could not be kept for the next time ${lost === 1 ? "it opens" : "they open"}: the reason is below ${lost === 1 ? "its" : "each"} name.` : ""}`;
}

/** The last change of several tables: each table's page before and after, and where the page before had come from
 *  (`told`: with whether its texts might be shown wrong in it), so Undo gives a table its client's or its texts' page
 *  back as that, not as a page chosen for it. */
export interface LastChange {
  was: [number, string][];
  told: [PageFrom, boolean][];
  now: [number, string][];
  /** The tables that were open then: one opened since may belong to the change too (`withSince`). */
  open: number[];
  undone: boolean;
  /** The change gave them back to Automatic: Redo does that again. */
  auto: boolean;
}

/** The change in the tables of it that are still open, and how many were closed since. Null: none is open, so there is
 *  nothing left to undo. */
export function stillOpen(last: LastChange, open: (tableId: number) => boolean): { change: LastChange | null; closed: number } {
  const here = <T>(list: T[]) => list.filter((_, at) => open(last.was[at]![0]));
  const was = here(last.was);
  return { change: was.length ? { ...last, was, told: here(last.told), now: here(last.now) } : null, closed: last.was.length - was.length };
}

/** The change with the tables opened since on the same texts as one of its tables (`since`: that table, and the one of
 *  the change; pages.rs `opened_since`): each goes where that one goes. One that shows another page than it by now was
 *  given its own, and is left out. */
export function withSince(change: LastChange, since: [number, number][], pageOf: (tableId: number) => string | undefined): LastChange {
  const has = change.undone ? change.was : change.now;
  const more = since.flatMap(([id, of]) => {
    const at = has.findIndex(([t]) => t === of);
    return at >= 0 && pageOf(id) === has[at]![1] ? [{ id, at }] : [];
  });
  const and = (list: [number, string][]) => [...list, ...more.map(({ id, at }): [number, string] => [id, list[at]![1]])];
  return { ...change, was: and(change.was), told: [...change.told, ...more.map(({ at }) => change.told[at]!)], now: and(change.now) };
}

/** What an Undo or a Redo did, in one line. */
export const steppedPages = (redo: boolean, tables: number, closed: number): string =>
  `${redo ? "Changed again" : "Undone"} in ${count(tables)}.${closed ? ` ${count(closed)} of the change ${closed === 1 ? "was" : "were"} closed since and ${closed === 1 ? "is" : "are"} left out.` : ""}`;

/** What an Undo back to Automatic says when one table refused it (`why`) and the others were given their page again.
 *  `notKept`: what the studio said of a choice it could not keep, on the way there and on the way back: the tables
 *  show the page they had, and that is still to be told. */
export const rolledBack = (why: string | null, notKept: (string | null)[]): string => {
  const said = [...new Set(notKept.filter((n): n is string => !!n))];
  return `No table was changed. One cannot go back to Automatic: ${why ?? "it gave no reason"}.${said.map((n) => ` ${n}`).join("")}`;
};

/** What one table says after a change of its own page, or null when all went as asked. */
export const notKeptWords = (c: PageChange | undefined): string | null =>
  c?.why == null && c?.notKept ? `The table has the page, but the choice could not be kept for the next time it opens: ${c.notKept}` : null;

/** What the other open tables of the same text file say after a page was chosen on one of them: the answer names the
 *  table asked first (said apart), then these. One with unsaved edits keeps its page, and what is typed there would be
 *  written in that page into a file kept under the new one, so it is named and told what to do. */
export function siblingWords(all: PageChange[], titleOf: (tableId: number) => string): string[] {
  return all.slice(1).flatMap((c) => {
    if (c.why !== null) return [`${titleOf(c.tableId)} is open on the same texts and keeps the page it had: ${c.why}. What is typed there is still written in that page: save or undo its edits, then choose the page again.`];
    const lost = notKeptWords(c);
    return lost ? [`${titleOf(c.tableId)}: ${lost}`] : [];
  });
}

/** Whether the texts fit some page, but not the one the table has now. */
export const misfits = (a: PageAdvice, now: string): boolean => a.fits.length > 0 && !a.fits.some((f) => f.pages.includes(now));
