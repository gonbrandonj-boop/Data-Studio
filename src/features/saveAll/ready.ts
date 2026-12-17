// The wait for a tab's editor, which gives its save once it is on screen (lib/savers).
import { saverOf, type Say, type Saver } from "../../lib/savers.ts";

/** How long a tab may take to open its file again. */
export const READY_MS = 30_000;

/** The tab's save once its editor gives one; null: it did not within `ms`, or the user stopped. */
export async function saverWhenReady(tabKey: string, ms: number, stopped = () => false): Promise<Saver | null> {
  for (const end = Date.now() + ms; ; ) {
    const saver = saverOf(tabKey);
    if (saver || stopped() || Date.now() >= end) return saver ?? null;
    await new Promise((r) => setTimeout(r, 30));
  }
}

/** A save only another view of the tab has: `show` brings that view up, and `back` the one the user had, however it ends. */
export async function throughView(tabKey: string, show: () => void, back: () => void, say: Say, stopped = () => false): Promise<boolean> {
  try {
    show();
    const save = await saverWhenReady(tabKey, READY_MS, stopped);
    if (save) return await save(say, stopped);
    say("error", stopped() ? "You stopped before its Edit view was ready. The edits are still here." : "Its Edit view did not open. The edits are still here.");
    return false;
  } finally {
    back();
  }
}
