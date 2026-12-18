// The root each client's tab shows, by archive id, kept while the studio runs: its view keeps it and
// opens on it again, and App reads it, as the inspector stands beside the Client root only. Startup code: tiny.
import { create } from "zustand";
import type { CutOff } from "../../lib/api";
import type { Root } from "./setup";

export const useShownRoots = create<Record<number, Root>>(() => ({}));

/** In place of the Client root's tree (null): Client folder, Tables or Maps. */
export type Beside = "folder" | "tables" | "maps" | null;
/** What each client's tab shows there, kept the same way: a table opened from Tables and its tab left come back to it. */
export const shownBeside = new Map<number, Beside>();
/** A client opens on its tables; one with a save to look at (a cut-off one) on its files, which say so. */
export const firstBeside = (id: number, cutOff: number): Beside => (shownBeside.has(id) ? shownBeside.get(id)! : cutOff ? null : "tables");
/** Whether a client read again has a cut-off save it had not: its files then show, as at its first open. */
export const newCutOff = (was: Pick<CutOff, "name" | "atMs">[] | undefined, now: Pick<CutOff, "name" | "atMs">[] | undefined): boolean =>
  !!now?.some((c) => !was?.some((w) => w.name === c.name && w.atMs === c.atMs));
