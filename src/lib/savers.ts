// Save all: what each tab on screen saves with. Save all has no save of its own: every editor gives the one behind its
// Save button here while it is shown, and Save all brings the tabs to the front one after another and runs it.
import { useEffect } from "react";

/** Where a save says how it ended: a toast for the user's own Save, the summary for Save all. */
export type Say = (tone: "ok" | "info" | "warn" | "error", text: string, sticky?: boolean | "message") => unknown;
/** An editor's own save. It never asks: what the user's Save asks about stays unsaved, and `say` gets why. True: it was
 *  saved, or held nothing to save. `stopped`: whether the user stopped Save all, for a save that waits before it starts. */
export type Saver = (say: Say, stopped?: () => boolean) => Promise<boolean>;

/** Why Save all leaves a document whose save asks first. */
export const ASKS = "Saving it asks you something first: save it in its own tab.";

const savers = new Map<string, Saver>();
export const saverOf = (tabKey: string): Saver | undefined => savers.get(tabKey);
/** Gives a tab's save; the answer takes it back, unless a newer one took its place. */
export function giveSaver(tabKey: string, saver: Saver): () => void {
  savers.set(tabKey, saver);
  return () => void (savers.get(tabKey) === saver && savers.delete(tabKey));
}

/** The editor's save while it is on screen, as it is after each render. No key: it cannot save yet (it
 *  still loads, or another change of it runs), and Save all waits for it. */
export function useSaver(tabKey: string | null, saver: Saver | null): void {
  useEffect(() => (tabKey !== null && saver ? giveSaver(tabKey, saver) : undefined));
}

let all = false;
/** Whether Save all is running: a tab it leaves is not saved a second time by auto-save's save on leaving. */
export const savingAll = (): boolean => all;
export const setSavingAll = (on: boolean): void => void (all = on);
