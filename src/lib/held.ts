// What an old client's tab was showing, kept while the studio runs, also across a project's opening: a tab that is
// not shown is unmounted, and is shown again where it was left.

export const held = new Map<string, unknown>();

/** True when `value` is not what `key` last held, and holds it: an effect's reset to the top runs for a new folder or
 * index, not again when a hidden tab is shown. */
export function changed(key: string, value: string): boolean {
  const was = held.get(key);
  held.set(key, value);
  return was !== value;
}

/** Changes what `key` holds while its tab is not shown: what a step asked for before was made only now. A key that
 *  holds nothing stays so: its tab was closed. */
export function changeHeld<T>(key: string, next: T | ((was: T) => T)): void {
  if (held.has(key)) held.set(key, typeof next === "function" ? (next as (was: T) => T)(held.get(key) as T) : next);
}

/** What `key` holds, made once and then the same one each time its tab is shown. */
export function heldOnce<T>(key: string, make: () => T): T {
  if (!held.has(key)) held.set(key, make());
  return held.get(key) as T;
}

const making = new Set<Promise<unknown>>();

/** `change` is a document's change being made (a scene's step, a name given when its box is left): the studio's
 *  closing waits for it, since what it leaves unsaved is asked about only once it is made. */
export function whileMade<T>(change: Promise<T>): Promise<T> {
  making.add(change);
  const made = () => void making.delete(change);
  change.then(made, made);
  return change;
}

/** The changes of documents that are being made now ([`whileMade`]). */
export const beingMade = (): Promise<unknown>[] => [...making];

/** Lets go of all that is held for the tab `tab`, which was closed: every key that begins with its own and a colon. */
export function dropHeld(tab: string): void {
  for (const key of [...held.keys()]) if (key.startsWith(`${tab}:`)) held.delete(key);
}
