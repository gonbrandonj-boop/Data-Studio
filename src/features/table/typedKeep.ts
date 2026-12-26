// Text typed into a value and not entered yet, kept for a studio that stops (src-tauri table_journal.rs
// `keep_typed`). Pure: the order in which it is sent is tested without a window; the sending is in typedSend.ts.
import type { Step } from "../../lib/api.ts";

/** Text typed into the value at `path`; `was`: what the value showed when the typing began. */
export interface TypedOne { path: Step[]; text: string; was?: string | null }

/**
 * Sends the newest value and no other while one is on its way: a key never waits for the one before it, at most one
 * send runs, and the last value typed is always the last one sent. A send that fails is not tried again by itself;
 * the next value is.
 */
export function latestOnly<T>(send: (value: T) => Promise<unknown>): (value: T) => void {
  let flying = false;
  let next: { value: T } | null = null;
  const pump = () => {
    if (flying || !next) return;
    const { value } = next;
    next = null;
    flying = true;
    const done = () => { flying = false; pump(); };
    send(value).then(done, done);
  };
  return (value) => { next = { value }; pump(); };
}

/**
 * What a form holds and has not applied, as typed text of its row: each value of its draft at its place in the table,
 * with what the table held there. A value the table holds already is no typed text.
 */
export function draftTyped(row: Step[], draft: Iterable<{ path: Step[]; text: string }>, stored: (path: Step[]) => string | undefined): TypedOne[] {
  const out: TypedOne[] = [];
  for (const { path, text } of draft) {
    const was = stored(path);
    if (text !== was) out.push({ path: [...row, ...path], text, was: was ?? null });
  }
  return out;
}

/**
 * One place of the window that holds typed text (the grid's editor, Quick edit's record). `keep` sends what is typed
 * now. `done` says none is: after `settled`, the edit that took the text, has landed, and only when nothing was typed
 * meanwhile, so the text is on disk until its edit is.
 */
export function typedPlace(send: (typed: TypedOne[]) => Promise<unknown>) {
  const latest = latestOnly(send);
  let turn = 0;
  return {
    keep(typed: TypedOne[]) { turn++; latest(typed); },
    done(settled: Promise<unknown> | null) {
      const mine = ++turn;
      const clear = () => { if (turn === mine) latest([]); };
      if (settled) settled.then(clear, clear); else clear();
    },
  };
}
