// The app's messages: how long each stays and which are drawn. Pure: no React, no store.

type Said = { tone: "info" | "ok" | "warn" | "error"; text: string; sticky?: boolean | "message" };

/** How long a message stays by itself, in ms, longer the more there is to read; null: until it is closed. */
export function staysFor({ tone, text, sticky }: Said): number | null {
  if (sticky || tone === "error") return null;
  return Math.min(20_000, (tone === "warn" ? 8_000 : 5_000) + 50 * text.length);
}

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
