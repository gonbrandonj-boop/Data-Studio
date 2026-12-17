// Each turn of `useGameActors`, as plain functions over what one start's sender holds,
// so the gates (draft, revision, start, switch), the tool's event, the looks resend and the bar's words are tested as
// the hook runs them. The hook keeps only the timers, the invokes and React's state.

import { ActorLists } from "./actorPick.ts";
import { candidates, countWords, Keys, keyed, LOOKS_DIFFER, looksDiffer, mayGo, nearest, PLACING, type Actor, type ActorRows, type ActorsInstalled } from "./actors.ts";

/** What the bar says of the list: drawn, or not, and why. */
export interface Said { installed: ActorsInstalled | null; refused: string | null; sent: number; total: number; skipped: string[]; looks: boolean; hiddenShown: string | null }
export const NONE: Said = { installed: null, refused: null, sent: 0, total: 0, skipped: [], looks: false, hiddenShown: null };

/** One start's sender: its keys and lists, where the last list was chosen, whether one with actors went, the old client's
 *  monsters left out (looks); and the page's now: its rows, its revision, a draft, the switch, the client's names. */
export interface Sender {
  start: number | null; keys: Keys; lists: ActorLists; at: readonly [number, number] | null; full: boolean; noMonsters: boolean;
  rows: ActorRows | null; revision: number; busy: boolean; on: boolean; names: ReadonlyMap<number, string> | null | undefined;
}
export const sender = (start: number | null): Sender => ({ start, keys: new Keys(), lists: new ActorLists(), at: null, full: false, noMonsters: false, rows: null, revision: 0, busy: false, on: false, names: null });

/** A turn's outcome: the list to send, the change to the bar's words, or a new start (every u32 key given). */
export interface Turn { send?: { list: number; actors: Actor[] }; said?: (s: Said) => Said; restart?: true }

/** What goes to start `start`'s tool now (null: its picture is not shown, or the sender is another start's), the
 *  camera looking at `at`: an empty list when the switch went off; nothing during a draft or for rows read before the
 *  last edit; else the nearest, keyed. */
export function next(n: Sender, start: number | null, at: readonly [number, number]): Turn | null {
  if (start === null || n.start !== start) return null;
  if (!n.on) {
    const send = n.full ? { list: n.lists.sent(n.revision, new Map()), actors: [] } : undefined;
    n.full = false;
    return { send, said: () => NONE };
  }
  if (!n.rows || !mayGo(n.rows, n.revision, n.busy)) return {};
  const { all, skipped } = candidates(n.rows, n.noMonsters), chosen = nearest(all, at), built = keyed(chosen, n.keys);
  if (!built) return { restart: true };
  n.at = at;
  n.full = true;
  const hiddenShown = n.rows.hiddenShown ?? null;
  return { send: { list: n.lists.sent(n.rows.revision, built.table), actors: built.actors }, said: (s) => ({ ...s, refused: null, sent: chosen.length, total: all.length, skipped, hiddenShown }) };
}

/** The tool's `game-view-actors` event: null when it is another start's or no newer list; `resend` when an old client's
 *  monster table reads otherwise in the game's loader, so the list goes again without monsters, in words (once). */
export function heard(n: Sender, e: ActorsInstalled): { said: (s: Said) => Said; resend: boolean } | null {
  if (e.start !== n.start || !n.lists.installed(e.list)) return null;
  const resend = !!n.names && !n.noMonsters && looksDiffer(e.looks, n.names);
  if (resend) n.noMonsters = true;
  return { said: (s) => ({ ...s, installed: e, looks: s.looks || resend }), resend };
}

/** The tool refused list `list` in `words` (an older tool: the backend's OLD_TOOL): the lists before stay. */
export function refused(n: Sender, list: number, words: string): (s: Said) => Said {
  n.lists.refused(list);
  return (s) => ({ ...s, refused: words });
}

/** The bar's words: a refusal alone, else "Placing…", the counts, the looks and why hidden NPCs are shown; none when off. */
export function barWords(s: Said, placing: boolean, on: boolean): string[] {
  if (!on) return [];
  if (s.refused) return [s.refused];
  const i = s.installed, why = [...s.skipped, ...(i?.why ?? [])];
  const count = i && countWords({ drawn: i.drawn, skipped: s.skipped.length + i.skipped, sent: s.sent, total: s.total, why });
  return [placing ? PLACING : null, count, s.looks ? LOOKS_DIFFER : null, s.hiddenShown].filter((w): w is string => !!w);
}

/** The label of a source read from the client's own copy (`actor_source.rs` CLIENT_COPY). */
const CLIENT_COPY = "client copy";
/** What the old-client page's source is read again on: its file, the open tables (their unsaved edits)
 *  and the linked server's folder (a link, a Choose or an unlink changes only the setup); null while the switch is off. */
export const readKeyOf = (archiveId: number, entry: number, on: boolean, tables: number, server: string | null | undefined): string | null =>
  on ? `${archiveId}|${entry}|${tables}|${server ?? "-"}` : null;
/** Who a source's walls are: the map's file, and the server half they come from (the linked server's folder, the same
 *  for its saved and its open file, or the client's own copy), and the map's size. */
export const wallsKeyOf = (archiveId: number, entry: number, source: { from: string; size: number }, server: string | null | undefined): string =>
  `${archiveId}|${entry}|${source.from === CLIENT_COPY ? CLIENT_COPY : `server ${server ?? "?"}`}|${source.size}`;
/** The walls held, a bit for each cell, if they are the ones `key` names; null: fetch them. */
export const wallsOf = (walls: { key: string; bits: Uint8Array } | null, key: string | null): Uint8Array | null =>
  walls && key !== null && walls.key === key ? walls.bits : null;
/** The walls held after the switch went off (`"off"`: dropped, so turning it on fetches them again) or stayed on. */
export const wallsHeld = <W>(walls: W | null, change: "off" | null): W | null => (change === "off" ? null : walls);
