// What the stage's part labels show now, for the "Part details" that stand over the row's Properties meanwhile
// (Direction D v31, `studio18.jsx:91-96`, `studio19.jsx:14-49`). The stage writes it while its labels are on and
// takes it away with them; nothing of it is kept.

import { create } from "zustand";
import type { SeenPart, StagePick } from "../../components/stagePick.ts";
import type { StageLook } from "./StageNav";

/** What a part's details may start on the stage, at the place the part's label points at. */
export type PartAction = "isolate" | "probe" | "ruler" | "lens";

export interface PartsShown {
  /** The table whose row the stage draws. */
  tableId: number;
  look: StageLook;
  /** Every part of the model by its file, and those the picture shows, in the labels' order. */
  names: string[];
  seen: SeenPart[];
  run: (what: PartAction, pick: StagePick) => void;
  /** The labels are taken away, and the details with them. */
  close: () => void;
}

/** `marked`: the part the details show, whose label is marked: the one last pointed at on the stage (the pointer or
 *  the keyboard on its label) or chosen in the details. `folded`: the details are put aside for the row's
 *  Properties, with one button back. */
export const useParts = create<{ shown: PartsShown | null; marked: number | null; folded: boolean }>(() => ({ shown: null, marked: null, folded: false }));

/** The stage's labels are gone: nothing is shown. Only the stage that wrote it takes it away. */
export const partsGone = (look: StageLook): void => void (useParts.getState().shown?.look === look && useParts.setState({ shown: null, marked: null, folded: false }));

/** The part the details show: the one marked while its label is still there, else the first labelled. Its place in
 *  `seen`; -1: no part is labelled. */
export function partShown(seen: readonly SeenPart[], marked: number | null): number {
  const at = marked === null ? -1 : seen.findIndex((s) => s.pick.part === marked);
  return at >= 0 ? at : seen.length ? 0 : -1;
}

/** The close-up's factors, and the one it opens at. */
export const CLOSE_UPS = [1, 1.5, 2] as const;
export type CloseUp = (typeof CLOSE_UPS)[number];
export const CLOSE_UP_FIRST: CloseUp = 1.5;

/** The part before or after place `at` of `count`, going round. */
export const partStep = (at: number, count: number, by: 1 | -1): number => (count > 0 ? (at + by + count) % count : -1);
