// The changes each table is running right now, so a leave or close save can wait for them.
const pending = new Map<number, Promise<unknown>>();

/**
 * Registers `p` as one of the table's pending changes; the table's entry settles once every change registered so far
 * has, and is dropped then (unless a newer change joined it). A change refused at once must not hide one still running.
 */
export function track<T>(tableId: number, p: Promise<T>): Promise<T> {
  const before = pending.get(tableId);
  const all = before ? Promise.allSettled([before, p]) : p;
  pending.set(tableId, all);
  const drop = () => void (pending.get(tableId) === all && pending.delete(tableId));
  all.then(drop, drop);
  return p;
}

export function runningChange(tableId: number): Promise<unknown> | null {
  return pending.get(tableId) ?? null;
}

/** The tables whose tab is closing while a change of theirs runs (the blur commit of a click on Done or ×): a refused
 *  commit then keeps its typed text in a toast that stays, since no editor can come back. */
export const closing = new Set<number>();

/** The tables a refused commit is reopening its editor in, with the typed text, until that editor is on screen (useSave):
 *  a close in between would drop it. */
export const reopening = new Map<number, string>();

/** A typed commit's answer (`run`, tracked) and whether its tab is closing, read as soon as it is answered: the close's
 *  wait (`closeAfter`) clears its mark only after this, as its reaction comes later on the same change. */
export async function afterRun(tableId: number, run: Promise<boolean>): Promise<{ kept: boolean; closing: boolean }> {
  const kept = await run;
  return { kept, closing: closing.has(tableId) };
}

/** closeTab's wait: `ids` are marked closing before it waits for `running`, and unmarked before `again` (the
 *  close, as one that waited). */
export function closeAfter(ids: number[], running: Promise<unknown>[], again: () => void): Promise<void> {
  for (const id of ids) closing.add(id);
  return Promise.allSettled(running).then(() => {
    for (const id of ids) closing.delete(id);
    again();
  });
}

/** The window's wait for `running` when it closes: `again` once all of it ended. `ask` when it has not after `most` ms, or
 *  at once when the window is closed a second time meanwhile: a save that never ends must not keep the studio open. */
export function closeWaits(most = 10_000): (running: Promise<unknown>[], again: () => void, ask: () => void) => void {
  let waiting: object | null = null;
  return (running, again, ask) => {
    if (waiting) return (waiting = null), ask();
    const mine = (waiting = {});
    const end = (then: () => void) => () => {
      if (waiting !== mine) return;
      waiting = null;
      clearTimeout(timer);
      then();
    };
    const timer = setTimeout(end(ask), most);
    void Promise.allSettled(running).then(end(again));
  };
}

export const EDITING_FIRST = "A value is being edited: Enter keeps it, Escape drops it; then close the tab";

/**
 * Why closing the tab of `ids` waits for the person, or null: a refused value is coming back into its editor,
 * or, on a close that did not wait for a change, an editor or field is open (useSave's `table:<id>`). After a wait a
 * refused value has gone to its toast, and a map field's value kept just now still has its entry until React renders.
 */
export function holdClose(ids: number[], waited: boolean, pending: Record<string, string>): string | null {
  const held = ids.some((id) => reopening.has(id) || (!waited && !!pending[`table:${id}`]));
  return held ? EDITING_FIRST : null;
}

/** What `read` answers once `seen` (the store's tables) stayed the same while it ran. An edit, a save or a close that came in
 *  meanwhile is newer than the answer: put in the store, the answer would show an edited table as unedited. */
export async function upToDate<T>(read: () => Promise<T>, seen: () => unknown): Promise<T> {
  for (;;) {
    const before = seen();
    const answer = await read();
    if (seen() === before) return answer;
  }
}
