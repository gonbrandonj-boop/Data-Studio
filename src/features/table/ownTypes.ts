// Reads and saves the user's own type names and categories (src-tauri/src/own_names.rs). No table changes with them: every
// open one only reads its rows' names again.
import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type IconCell } from "../../lib/api";
import { inTurn } from "../../lib/legacy/mapEditApi";
import { useApp, written } from "../../stores/app";
import { NO_OWN, ownSearch, useOwn, type OwnNames } from "./ownShown.ts";
import { withOwnTypes } from "./ownWords.ts";

ownSearch.typed = withOwnTypes;

/** One act (own_names.rs `Change`). `icon`: a list of one, whose null is no icon. `before`: null is the end. */
export type OwnChange =
  | { act: "type"; of: number; name?: string; note?: string }
  | { act: "add"; id: string; name: string; types?: number[]; items?: number[] }
  | { act: "category"; id: string; name?: string; color?: string; icon?: [IconCell | null] }
  | { act: "members"; id: string; addTypes?: number[]; removeTypes?: number[]; addItems?: number[]; removeItems?: number[] }
  | { act: "move"; id: string; before: string | null }
  | { act: "remove"; id: string };
export interface ImportChange { what: string; how: string }
/** What an import changes; `stamp`: of the two files it was made from. */
export interface Look { changes: ImportChange[]; stamp: string }

/** One call after the other: an older answer never comes in over a newer one. */
const TURN = "own names";
const reading = new Map<number, Promise<OwnNames>>();
// Another project has names of its own.
useApp.subscribe((now, was) => now.project?.dir !== was.project?.dir && again());

const ask = (archiveId: number) =>
  inTurn(TURN, () => invoke<OwnNames>("own_names", { archiveId: archiveId || null }))
    .catch((e: unknown): OwnNames => ({ ...NO_OWN, readOnly: errorMessage(e) }))
    .then((names) => (useOwn.setState({ [archiveId]: names }), names));

/** The names for the tables of `archiveId`, read once; a change reads them again. */
export function readOwn(archiveId: number): Promise<OwnNames> {
  const read = reading.get(archiveId) ?? ask(archiveId);
  reading.set(archiveId, read);
  return read;
}

/** Reads them again for every archive they were read for (several share one file), then has the tables read their rows. */
async function again(): Promise<void> {
  const ids = [...reading.keys()];
  for (const id of ids) reading.set(id, ask(id));
  await Promise.all(reading.values());
  if (ids.length) useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));
}

export function useOwnNames(archiveId: number): OwnNames {
  useEffect(() => void readOwn(archiveId), [archiveId]);
  return useOwn((s) => s[archiveId]) ?? NO_OWN;
}

/** Saves one change; the rest stays as the file has it. The studio closes after it (`written`). */
export const saveOwn = (archiveId: number, change: OwnChange): Promise<void> =>
  written(() => inTurn(TURN, () => invoke("own_names_put", { archiveId: archiveId || null, change }))).then(again);

export const exportOwn = (archiveId: number, file: string): Promise<void> => inTurn(TURN, () => invoke("own_names_export", { archiveId: archiveId || null, file }));
/** What the file would change; nothing is written. */
export const lookAtOwn = (archiveId: number, file: string): Promise<Look> =>
  inTurn(TURN, () => invoke<Look>("own_names_import", { archiveId: archiveId || null, file, seen: null }));
/** Takes the file in, when it and the names here are still as they were looked at (`Look.stamp`). */
export const importOwn = (archiveId: number, file: string, seen: string): Promise<void> =>
  written(() => inTurn(TURN, () => invoke("own_names_import", { archiveId: archiveId || null, file, seen }))).then(again);
