// Save all: the run over the open documents with unsaved work, and its summary. Pure: the dialog gives it the window.
import { choicesKey, isChoices } from "../../lib/drafts.ts";
import { setSavingAll, type Saver } from "../../lib/savers.ts";
import type { Tab } from "../../stores/app";
import { isForm, untabbed } from "./documents.ts";

export interface Doc {
  key: string;
  title: string;
}

/** How one document ended. `saved`: nothing of it is unsaved now. `clean`: it held nothing unsaved at its turn. `kept`:
 *  its work is still there, unsaved, and `why`. */
export interface Ended extends Doc {
  how: "saved" | "clean" | "kept";
  why: string;
}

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
    const [how, why] = io.stopped() ? (["kept", STOPPED] as const) : (io.at(i, doc), await saveOne(doc, io));
    ended.push({ key: doc.key, title: doc.title, how, why });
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
      ended.push(...missed.map(({ key, title }) => ({ key, title, how: "kept" as const, why: `Save all stopped before it: ${problem}` })));
      problem = null;
    }
    await guarded(back);
    await guarded(() => ended.push(...left()));
  } finally {
    setSavingAll(false);
  }
  return { ended, problem };
}

async function saveOne(doc: Doc, io: Io): Promise<readonly [Ended["how"], string]> {
  let said = "";
  try {
    await io.settled(doc);
    if (!io.unsaved(doc)) return ["clean", ""];
    const save = await io.open(doc);
    if (!save) return ["kept", NOT_OPENED];
    const saved = await save((_, text) => (said = text), io.stopped);
    if (!saved) return ["kept", said || NO_REASON];
    await io.clean(doc);
    return io.unsaved(doc) ? ["kept", STILL] : ["saved", said];
  } catch (e) {
    return ["kept", io.words(e) || NO_REASON];
  }
}

/** Unsaved work no save here keeps, for the summary: a page's own form, a map's portal choices, a table without a tab. */
export function leftAlone(s: { tabs: Tab[]; tables: Record<number, { title: string; state: { dirty: boolean } }>; pending: Record<string, string> }): Ended[] {
  const hidden = untabbed(s).map(([id, t]) => ({ key: `table:${id}`, title: t.title.split("\\").pop() ?? t.title, how: "kept" as const, why: NO_TAB }));
  const forms = Object.keys(s.pending).flatMap((key) => {
    const choices = isChoices(key);
    const tab = s.tabs.find((t) => (choices ? t.tableId !== undefined && choicesKey(t.tableId) === key : t.key === key && isForm(t)));
    const why = choices ? "Its portal choices are kept by making them agree on its page, not by a save." : "It is a form: the button on its page keeps it.";
    return tab ? [{ key: tab.key, title: tab.title, how: "kept" as const, why }] : [];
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

/** Why Save all does not start, or null. A value or record being typed would be dropped by leaving its tab. */
export function notNow(pending: Record<string, string>, formOpen: boolean): string | null {
  const keys = Object.keys(pending);
  if (keys.some((k) => k.startsWith("table:"))) return "A value is being edited: Enter keeps it, Escape drops it; then save all";
  if (keys.some((k) => k.startsWith("record:"))) return "A record has changes that are not applied: apply or drop them, then save all";
  return formOpen ? "Finish or close what is open first, then save all" : null;
}
