// What a client's own tables say of its episode (src-tauri/src/legacy/evidence.rs), in the few words the client's
// Properties shows beside its format profile. Pure: no React, no Tauri.

/** What one table says: its form, and the episodes whose clients hold a table of that form. */
export interface TableSays {
  path: string;
  form: string;
  episodes: number[];
  /** Its form is an episode's, its envelope is not that episode's. */
  otherEnvelope: boolean;
}

export interface Evidence {
  /** What the index alone says. */
  index: string;
  tables: TableSays[];
  /** Tables that have a form in each episode and say nothing, with why. */
  silent: { path: string; why: string }[];
  /** The episodes every table fits, lowest first; empty when they fit no one episode or none says anything. */
  fits: number[];
  conclusion: string;
}

/** "Episode 5", "Episode 4 or 5", "Episode 4, 5 or 6". */
export function episodesText(episodes: readonly number[]): string {
  if (episodes.length === 0) return "";
  const last = episodes[episodes.length - 1]!;
  return episodes.length === 1 ? `Episode ${last}` : `Episode ${episodes.slice(0, -1).join(", ")} or ${last}`;
}

/** The short answer beside "What its tables say": an episode only when the tables name one. */
export function fitsShort(e: Evidence): { text: string; sure: boolean } {
  if (e.fits.length === 1) return { text: episodesText(e.fits), sure: true };
  if (e.fits.length > 1) return { text: `${episodesText(e.fits)}: not told apart`, sure: false };
  return { text: e.tables.length === 0 ? "Nothing" : "No one episode", sure: false };
}

/** A table's file name, as its path ends. */
export const tableLeaf = (path: string): string => path.split(/[\\/]/).pop() ?? path;
