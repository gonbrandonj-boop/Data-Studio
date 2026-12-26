// The app's messages: how long each stays and which are drawn. Pure: no React, no store.

type Said = { tone: "info" | "ok" | "warn" | "error"; text: string; sticky?: boolean | "message" };

/** How long a message stays by itself, in ms, longer the more there is to read; null: until it is closed. */
export function staysFor({ tone, text, sticky }: Said): number | null {
  if (sticky || tone === "error") return null;
  return Math.min(20_000, (tone === "warn" ? 8_000 : 5_000) + 50 * text.length);
}

/** One thing the studio said in a message, kept for this run after the message left the screen (the Messages panel
 *  of the bottom bar reads them back). */
export interface SaidLine {
  id: number;
  tone: Said["tone"];
  text: string;
  /** When it was said, in ms. */
  at: number;
}

export const MOST_SAID = 300;

/** The lines with `line` as the newest; past the most that are kept, the oldest go. */
export const saidWith = (list: readonly SaidLine[], line: SaidLine): SaidLine[] => [...list.slice(Math.max(0, list.length + 1 - MOST_SAID)), line];

/** The lines the panel shows, newest first: all of them, or the warnings and errors alone. */
export const saidShown = (list: readonly SaidLine[], problemsOnly: boolean): SaidLine[] =>
  list.filter((l) => !problemsOnly || l.tone === "warn" || l.tone === "error").reverse();

/** The warnings and errors said after the line `readTo`, the newest one the Messages panel has shown (null: it was
 *  not opened yet in this run). What only informs is not counted: the bar's number asks for a look. */
export const unreadOf = (list: readonly SaidLine[], readTo: number | null): number =>
  list.filter((l) => (l.tone === "warn" || l.tone === "error") && (readTo === null || l.id > readTo)).length;

/** The number's words for a tooltip and a screen reader. */
export const unreadSaid = (unread: number): string => (unread === 1 ? "1 warning or error not read yet" : `${unread} warnings or errors not read yet`);

export const MOST_DRAWN = 3;

/** The newest ones, or `all`; `more`: how many older ones there are. */
export function drawn<T>(list: T[], all: boolean): { shown: T[]; more: number } {
  const more = Math.max(0, list.length - MOST_DRAWN);
  return { shown: all ? list : list.slice(more), more };
}

const TYPED = "Your text: \u00ab";

/** The text a message keeps for the user because it was not applied (`Your text: \u00ab...\u00bb` at its end), or null: a
 *  button copies it, so a long one need not be selected by hand. */
export function typedIn(message: string): string | null {
  const from = message.indexOf(TYPED);
  return from === -1 || !message.endsWith("\u00bb") ? null : message.slice(from + TYPED.length, -1);
}
