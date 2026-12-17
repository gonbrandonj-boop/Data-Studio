// Which row a monster or NPC in the game's picture is. Every list sent has a
// number and its own key table; a hit names the list it was drawn from. It selects only when that list is the newest the
// tool installed, no newer one is waiting, and the page's rows are still the ones the list was built from; otherwise the
// picture may still show a row that moved or went, so nothing is selected.

import type { GameViewHit } from "../../lib/api.ts";
import type { Candidate } from "./actors.ts";

/** The list the tool's monster and NPC hits carry (`protocol.rs`). */
export const ACTOR_LIST = 255;
/** The card's words when a hit cannot be trusted yet. */
export const CATCHING_UP = "The game view is catching up with your last edit.";
/** The old-client page's card: its rows are edited on the server map's own page. */
export const OPEN_SERVER_MAP = "Open the server map to edit it";

/** A monster or NPC as a row of the page: its list, its row, and (a monster) its number in its area. */
export interface ActorRow { list: Candidate["list"]; row: number; k: number }

interface Sent { revision: number; table: ReadonlyMap<number, Candidate> }

/** The lists of one start, by number: sent and not yet answered, or the newest installed. */
export class ActorLists {
  private lists = new Map<number, Sent>();
  private last = 0;
  /** The newest list the tool installed (it only rises); null before the first. */
  newest: number | null = null;

  /** A list built from rows read at `revision`, with its key table, is sent: its number. */
  sent(revision: number, table: ReadonlyMap<number, Candidate>): number {
    this.lists.set(++this.last, { revision, table });
    return this.last;
  }
  /** The tool installed list `list` (its `actors` event): whether it is the newest now. */
  installed(list: number): boolean {
    if (!this.lists.has(list) || (this.newest !== null && list <= this.newest)) return false;
    this.newest = list;
    for (const n of this.lists.keys()) if (n < list) this.lists.delete(n);
    return true;
  }
  /** The tool refused list `list`: the lists before stay as they were. */
  refused(list: number): void {
    if (list !== this.newest) this.lists.delete(list);
  }
  /** A list is sent and not yet answered. */
  get waiting(): boolean {
    return [...this.lists.keys()].some((n) => this.newest === null || n > this.newest);
  }
  /** What the newest installed list drew under key `key`, while the page's rows are at `revision`; null otherwise. */
  known(key: number | undefined, list: number | undefined, revision: number): ActorRow | null {
    const newest = this.newest === null ? undefined : this.lists.get(this.newest);
    if (key === undefined || list !== this.newest || !newest || newest.revision !== revision || this.waiting) return null;
    const c = newest.table.get(key);
    return c ? { list: c.list, row: c.row, k: c.k } : null;
  }
  /** The row a click on `hit` selects, with the page's rows at `revision`: CATCHING_UP when the picture may be older than
   *  the rows; null for a hit that is no monster or NPC. */
  pick(hit: GameViewHit, revision: number): ActorRow | typeof CATCHING_UP | null {
    if (hit.list !== ACTOR_LIST) return null;
    return this.known(hit.key, hit.actors, revision) ?? CATCHING_UP;
  }
}
