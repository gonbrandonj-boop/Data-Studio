// The small pictures of a folder's textures for the Files tiles: asked for a few at a time, the tiles that came into
// view last first (a folder scrolled through leaves most of its tiles behind before their turn) and of those the
// upper ones first, and kept while their client's index and change list stay the same, the oldest forgotten past a
// count. Reads only (texture_peek opens and keeps nothing).
import { fitted, peekOf, TILE_SIDE, type Peek } from "./peekRules.ts";

/** As many pictures as are kept: each is made to fit TILE_SIDE, so 100 KB at the most and some 25 MB in all. */
export const KEPT_MOST = 240;
/** As many are read at once: each is a file read and decoded in the backend. */
export const AT_ONCE = 4;

interface Job { key: string; wanted: number; started: boolean; start: () => void }

/** A queue with its own kept answers; `read` is the backend's call (the tests give their own). */
export function tilePeeks(read: (archiveId: number, entry: number) => Promise<ArrayBuffer>) {
  const kept = new Map<string, Promise<Peek | null>>(); // in the order of their last use
  const drawn = new Map<string, Peek>(); // the kept ones that are read, for a tile that comes back
  const jobs = new Map<string, Job>();
  const waiting: Job[] = [];
  let fresh: Job[] = []; // asked for in this turn, in the order of the tiles
  let running = 0;
  const forget = (key: string) => (kept.delete(key), drawn.delete(key));
  const pump = () => {
    while (running < AT_ONCE) {
      const job = waiting.pop();
      if (!job) return;
      running++;
      job.start();
    }
  };
  /** The tiles of one turn go before the ones that waited, the first of them first. */
  const flush = () => {
    waiting.push(...fresh.reverse());
    fresh = [];
    pump();
  };
  const queue = (job: Job) => {
    if (fresh.length === 0) queueMicrotask(flush);
    fresh.push(job);
  };
  const unqueue = (job: Job) => {
    for (const list of [fresh, waiting]) {
      const at = list.indexOf(job);
      if (at >= 0) list.splice(at, 1);
    }
  };
  return {
    /** A picture that is kept and read: a tile that comes back draws it at once. */
    had: (archiveId: number, version: string, entry: number): Peek | null => drawn.get(`${archiveId}|${version}|${entry}`) ?? null,
    /** The picture of `entry`, or null when it cannot be drawn (said nowhere: the tile keeps its mark). `leave`: the
     *  tile is gone; a picture no tile waits for any more, and not yet begun, is not read. */
    ask(archiveId: number, version: string, entry: number): { picture: Promise<Peek | null>; leave: () => void } {
      const key = `${archiveId}|${version}|${entry}`;
      const had = kept.get(key);
      let job = jobs.get(key);
      if (had) {
        kept.delete(key);
        kept.set(key, had);
        if (job) job.wanted++;
      } else {
        let start!: () => void;
        const made: Job = { key, wanted: 1, started: false, start: () => start() };
        const picture = new Promise<Peek | null>((resolve) => {
          start = () => {
            made.started = true;
            // Whatever goes wrong, in the read or in the answer, is no picture: the turn is given up all the same.
            const answered = new Promise<ArrayBuffer>((take) => take(read(archiveId, entry))).then((a) => fitted(peekOf(a), TILE_SIDE)).catch(() => null);
            void answered.then((peek) => {
              running--;
              jobs.delete(key);
              // What could not be drawn is asked again by the next tile: the file may have been replaced since.
              if (kept.get(key) === picture) {
                if (peek) drawn.set(key, peek);
                else forget(key);
              }
              resolve(peek);
              pump();
            });
          };
        });
        job = made;
        jobs.set(key, made);
        kept.set(key, picture);
        for (const old of kept.keys()) {
          if (kept.size <= KEPT_MOST) break;
          if (!jobs.has(old)) forget(old);
        }
        queue(made);
      }
      const mine = job;
      let left = false;
      return {
        picture: kept.get(key)!,
        leave: () => {
          if (left || !mine) return;
          left = true;
          if (mine.started || --mine.wanted > 0) return;
          unqueue(mine);
          jobs.delete(key);
          forget(key);
        },
      };
    },
    /** For the tests: how many are kept, wait and run. */
    counts: () => ({ kept: kept.size, drawn: drawn.size, waiting: waiting.length + fresh.length, running }),
  };
}
