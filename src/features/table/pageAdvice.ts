// Words of the "Code pages of open tables" dialog: what each table's texts say of the page they were written in.
// The backend (legacy/route/pages.rs) tells which pages fit; nothing here chooses one.

/** pages.rs `PageAdvice`. */
export interface PageAdvice {
  tableId: number;
  codePage: string;
  /** An .SData file on the disk: it keeps the page it was opened with. */
  fixed: boolean;
  /** Its different texts with a letter past ASCII. */
  texts: number;
  /** Each answer: the pages that show every text the same, and how many texts do not read in them. */
  fits: { pages: string[]; unread: number }[];
  /** Whether the one answer is more than likely: five texts or more, which all read, checked against an alphabet. */
  sure: boolean;
  problem: string | null;
}

/** pages.rs `PageChange`: `why` when the table keeps the page it had. */
export interface PageChange {
  tableId: number;
  why: string | null;
}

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
  if (first.pages.length > 1) return `Fits more than one page, and each shows its texts the same: ${or(first.pages.map(name))}.${unread}`;
  return `${a.sure ? "Suggested" : "Probably"}: ${name(first.pages[0]!)}.${unread}`;
}

const count = (n: number) => `${n} table${n === 1 ? "" : "s"}`;

/** Why "Change N tables" does nothing yet, or null. */
export const missing = (page: string, chosen: number): string | null =>
  page && chosen ? null : `${[!chosen && "Tick a table", !page && "choose a code page"].filter(Boolean).join(" and ").replace(/^c/, "C")} first`;

/** What a change did, in one line. */
export function changedWords(said: PageChange[]): string {
  const kept = said.filter((c) => c.why !== null).length;
  return `Changed ${count(said.length - kept)}.${kept ? ` ${count(kept)} kept the page ${kept === 1 ? "it" : "they"} had: the reason is below ${kept === 1 ? "its" : "each"} name.` : ""}`;
}

/** Whether the texts fit some page, but not the one the table has now. */
export const misfits = (a: PageAdvice, now: string): boolean => a.fits.length > 0 && !a.fits.some((f) => f.pages.includes(now));
