// The user's own type names and categories as every table shows them: what ownTypes.ts (loaded with the first item table)
// last read for each archive. Part of the start, so small: the words are in ownWords.ts.
import { create } from "zustand";
import type { IconCell } from "../../lib/api";

/** `types`, whole item types, and `items`, single ones by their keys (`type << 8 | id`), each in order. */
export interface Category { id: string; name: string; color: string; icon: IconCell | null; types: number[]; items: number[] }
export interface OwnNames {
  types: Readonly<Record<number, { name: string; note: string }>>;
  categories: readonly Category[];
  /** Why none is saved now. */
  readOnly: string | null;
}
export const NO_OWN: OwnNames = { types: {}, categories: [], readOnly: null };

/** By the archive's id; 0: the project's, for the tables of no archive. */
export const useOwn = create<Readonly<Record<number, OwnNames>>>(() => ({}));
export const ownOf = (archiveId: number): OwnNames => useOwn.getState()[archiveId] ?? NO_OWN;

/** ownWords.ts `withOwnTypes`, once that is loaded: the names are read after it. */
export const ownSearch: { typed?: (expression: string, own: OwnNames) => string } = {};
