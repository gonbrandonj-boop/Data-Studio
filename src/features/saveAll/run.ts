// Save all: the run over the open documents with unsaved work, and its summary. Pure: the dialog gives it the window.
import { choicesKey, isChoices } from "../../lib/drafts.ts";
import { setSavingAll, type Saver } from "../../lib/savers.ts";
import type { Tab } from "../../stores/app";
import { isForm, untabbed } from "./documents.ts";

/** Where a document's save writes. `list`: the change list of its client, which is not the client's files yet;
 *  `disk`: its own file on the disk; `own`: wherever its own editor's Save writes. */
export type Where = "list" | "disk" | "own";

export interface Doc {
  key: string;
  title: string;
  /** Where its save writes, and that place in words; absent: not known here. */
  where?: Where;
  to?: string;
  /** Why it cannot be saved from here (a table shown read-only); absent: it can. */
  locked?: string;
}

/** What was done to one document, which `how` alone does not say. `saved`: its save ended well and nothing of it is
 *  unsaved. `again`: its save ended well, and it holds unsaved work again or still. `clean`: it held nothing unsaved at
 *  its turn, so no save was made. `failed`: its save was made and did not end well. `cancelled`: the run was stopped
 *  before or during its save. `skipped`: it was left unticked. `notAttempted`: no save of it was started (its tab did
 *  not get ready, the run broke off before it, or no save here keeps it). */
export type Outcome = "saved" | "again" | "clean" | "failed" | "cancelled" | "skipped" | "notAttempted";

/** How one document ended. `saved`: nothing of it is unsaved now. `clean`: it held nothing unsaved at its turn. `kept`:
 *  its work is still there, unsaved, and `why`. `outcome`: what was done to it. */
export interface Ended extends Doc {
  how: "saved" | "clean" | "kept";
  outcome: Outcome;
  why: string;
}

/** A row of the summary about work no save of the run could keep or send. */
export const ended = (doc: Doc, outcome: Exclude<Outcome, "saved" | "clean">, why: string): Ended => ({ ...doc, how: "kept", outcome, why });

export interface Io {
  /** Whether the document holds unsaved work now. */
  unsaved: (doc: Doc) => boolean;
  /** Ends once the changes and saves of it that are still running have. */
  settled: (doc: Doc) => Promise<unknown>;
  /** Brings its tab to the front: its editor's own save, or null when the editor did not open. */
  open: (doc: Doc) => Promise<Saver | null>;
  /** Waits until the document is clean, a moment at most. */
  clean: (doc: Doc) => Promise<unknown>;
  /** Whether the user stopped the run. */
  stopped: () => boolean;
  /** Told before each document. */
  at: (index: number, doc: Doc) => void;
  words: (e: unknown) => string;
}

export const NOT_OPENED = "Its tab did not get ready in time, so it was not saved. Your work is still in it.";
export const STOPPED = "You stopped before its turn.";
export const STILL = "It was saved, but holds unsaved work again or still: look at it in its tab.";
const NO_TAB = "It has unsaved edits but no tab: open it again to save it.";
const NO_REASON = "It was not saved.";

/** Saves the documents one after another, each with its editor's own save. None stops the ones after it. */
export async function saveAll(docs: Doc[], io: Io, ended: Ended[] = []): Promise<Ended[]> {
  for (const [i, doc] of docs.entries()) {
    const [outcome, why] = io.stopped() ? (["cancelled", STOPPED] as const) : (io.at(i, doc), await saveOne(doc, io));
    ended.push({ ...doc, how: outcome === "saved" || outcome === "clean" ? outcome : "kept", outcome, why });
  }
  return ended;
}

/** The whole run: the saves, the user's tab in front again (`back`), then what no save keeps (`left`). It never throws, and
 *  auto-save's save on leaving a tab, off meanwhile, is on again however it ends. `problem`: what broke with nothing left
 *  unreached. */
export async function runAll(docs: Doc[], io: Io, back: () => Promise<unknown>, left: () => Ended[]): Promise<{ ended: Ended[]; problem: string | null }> {
  const ended: Ended[] = [];
  let problem: string | null = null;
  const guarded = async (step: () => unknown) => {
    try {
      await step();
    } catch (e) {
      problem ??= io.words(e) || "Save all broke off.";
    }
  };
  setSavingAll(true);
  try {
    await guarded(() => saveAll(docs, io, ended));
    const missed = docs.slice(ended.length);
    if (missed.length) {
      ended.push(...missed.map((doc) => ({ ...doc, how: "kept" as const, outcome: "notAttempted" as const, why: `Save all stopped before it: ${problem}` })));
      problem = null;
    }
    await guarded(back);
    await guarded(() => ended.push(...left()));
  } finally {
    setSavingAll(false);
  }
  return { ended, problem };
}

/** One document's save, made once: a save that did not end well is never made again here. */
async function saveOne(doc: Doc, io: Io): Promise<readonly [Outcome, string]> {
  let said = "";
  let started = false;
  try {
    await io.settled(doc);
    if (!io.unsaved(doc)) return ["clean", ""];
    const save = await io.open(doc);
    if (!save) return [io.stopped() ? "cancelled" : "notAttempted", NOT_OPENED];
    started = true;
    const saved = await save((_, text) => (said = text), io.stopped);
    // A save that ended without saving after the run was stopped was stopped with it; else it failed.
    if (!saved) return [io.stopped() ? "cancelled" : "failed", said || NO_REASON];
    await io.clean(doc);
    return io.unsaved(doc) ? ["again", STILL] : ["saved", said];
  } catch (e) {
    return [started ? "failed" : "notAttempted", io.words(e) || NO_REASON];
  }
}

/** Unsaved work no save here keeps, for the summary: a page's own form, a map's portal choices, a table without a tab. */
export function leftAlone(s: { tabs: Tab[]; tables: Record<number, { title: string; state: { dirty: boolean } }>; pending: Record<string, string> }): Ended[] {
  const hidden = untabbed(s).map(([id, t]) => ended({ key: `table:${id}`, title: t.title.split(/[\\/]/).pop() ?? t.title }, "notAttempted", NO_TAB));
  const forms = Object.keys(s.pending).flatMap((key) => {
    const choices = isChoices(key);
    const tab = s.tabs.find((t) => (choices ? t.tableId !== undefined && choicesKey(t.tableId) === key : t.key === key && isForm(t)));
    const why = choices ? "Its portal choices are kept by making them agree on its page, not by a save." : "It is a form: the button on its page keeps it.";
    return tab ? [ended({ key: tab.key, title: tab.title }, "notAttempted", why)] : [];
  });
  return [...hidden, ...forms];
}

const documents = (n: number) => `${n} document${n === 1 ? "" : "s"}`;

/** The run in one sentence. */
export function summaryText(ended: Ended[]): string {
  const of = (how: Ended["how"]) => ended.filter((e) => e.how === how).length;
  const saved = of("saved"), kept = of("kept"), clean = of("clean");
  const rest = clean ? ` ${documents(clean)} had nothing left to save.` : "";
  if (!kept) return `${saved ? `Saved ${documents(saved)}.` : "Nothing was saved."}${rest}`;
  return `${saved ? `Saved ${documents(saved)}; ${kept}` : `Nothing was saved: ${kept}`} still ${kept === 1 ? "holds" : "hold"} unsaved work.${rest}`;
}

/** The summary's lists, in the order they are shown: what was done, by where it went, then what was not and why.
 *  Every document of the run is in exactly one of them. `goTo`: its rows still hold unsaved work to go to. */
export interface Section { title: string; note: string; rows: Ended[]; goTo: boolean }

const SECTIONS: readonly [title: string, note: string, of: (e: Ended) => boolean, goTo: boolean][] = [
  ["Failed", "Its save was made and did not end well. It was not tried again: your work is still in it, unsaved.", (e) => e.outcome === "failed", true],
  ["Saved, and unsaved again", "", (e) => e.outcome === "again", true],
  ["Stopped", "You stopped the run: these were not saved.", (e) => e.outcome === "cancelled", true],
  ["Never attempted", "No save of these was started.", (e) => e.outcome === "notAttempted", true],
  ["Left unticked", "", (e) => e.outcome === "skipped", true],
  ["Staged in a client's change list", "Not in the client's files yet: saving that change list writes them.", (e) => e.outcome === "saved" && e.where === "list", false],
  ["Written to the disk", "", (e) => e.outcome === "saved" && e.where === "disk", false],
  ["Saved", "", (e) => e.outcome === "saved" && e.where !== "list" && e.where !== "disk", false],
  ["Nothing left to save", "", (e) => e.outcome === "clean", false],
];

export function sectionsOf(ended: readonly Ended[]): Section[] {
  return SECTIONS.map(([title, note, of, goTo]) => ({ title, note, rows: ended.filter(of), goTo })).filter((s) => s.rows.length > 0);
}

/** What a server's database got from the run, which is nothing: said in every summary, with what waits for it.
 *  `waiting`: per client, how many monsters have values typed for its server's database. */
export function databaseSaid(waiting: readonly { client: string; monsters: number }[]): string {
  const none = "Nothing was sent to a server's database: Save all never does.";
  if (!waiting.length) return none;
  const each = waiting.map((w) => `${w.client}: ${w.monsters.toLocaleString("en-US")} monster${w.monsters === 1 ? "" : "s"}`).join("; ");
  return `${none} Values typed for a server's database still wait for their own review, in Review changes of that client's Monster table (${each}).`;
}

/** Why Save all does not start, or null. A value or record being typed would be dropped by leaving its tab. */
export function notNow(pending: Record<string, string>, formOpen: boolean): string | null {
  const keys = Object.keys(pending);
  if (keys.some((k) => k.startsWith("table:"))) return "A value is being edited: Enter keeps it, Escape drops it; then save all";
  if (keys.some((k) => k.startsWith("record:"))) return "A record has changes that are not applied: apply or drop them, then save all";
  return formOpen ? "Finish or close what is open first, then save all" : null;
}
