// Which open map tabs keep their unsaved edits on the disk (world_unsaved.rs), and the one order their writes go in.
// A half is live once what an earlier run kept of it was answered (brought back, dropped, or there was none): until
// then nothing is written or removed for it, so an offer is never lost to the tab's own keeping. No store here: the
// store's close asks this to forget (stores/app.ts), keeping.ts does the keeping.

import { errorMessage } from "../api";
import { worldApi, type Half, type MapRef } from "./worldApi";

interface Live { map: MapRef; halves: Set<Half>; turn: Promise<void> }
const live = new Map<number, Live>();

export const liveMap = (tableId: number): MapRef | undefined => live.get(tableId)?.map;
export const isLive = (tableId: number, half: Half): boolean => live.get(tableId)?.halves.has(half) ?? false;
export const liveTables = (): number[] => [...live.keys()];

/** The half `half` of `map` is the tab's to keep from now on. */
export function setLive(map: MapRef, half: Half): void {
  const had = live.get(map.tableId);
  if (had) (had.map = map), had.halves.add(half);
  else live.set(map.tableId, { map, halves: new Set([half]), turn: Promise.resolve() });
}

/** `job` after every write of the table `tableId` asked before it: a keep and a drop never cross. Not run, and null,
 *  when the table keeps nothing (it closed meanwhile). */
export function inKeptTurn<T>(tableId: number, job: (map: MapRef) => Promise<T>): Promise<T> | null {
  const l = live.get(tableId);
  if (!l) return null;
  const run = l.turn.then(() => job(l.map));
  l.turn = run.then(() => undefined, () => undefined);
  return run;
}

/** What to tell when `forgetKept` could not remove what a tab kept: it would be offered again as unsaved. */
export const NOT_FORGOTTEN = (why: string): string =>
  `What this map kept of its unsaved edits could not be removed from the disk: ${why} When the map opens again it offers them as not saved, though they were saved or given up: drop them there.`;

/** The tables `tableIds` close with their edits saved or given up: what their tabs kept is removed, after any write
 *  still running. Never rejects: it answers why something could not be removed (it is then offered when the map opens
 *  again, which the caller says), else null. Before the tables close, as the map's folder is found by its table. */
export function forgetKept(tableIds: number[]): Promise<string | null> {
  const jobs = tableIds.map((id) => {
    const l = live.get(id);
    if (!l) return null;
    live.delete(id);
    return l.turn.then(async () => {
      let why: string | null = null;
      for (const half of l.halves) await worldApi.unsavedDrop(l.map, half).catch((e: unknown) => void (why ??= errorMessage(e)));
      return why as string | null;
    });
  });
  const running = jobs.filter((j): j is Promise<string | null> => j !== null);
  return Promise.all(running).then((whys) => whys.find((w) => w !== null) ?? null);
}
