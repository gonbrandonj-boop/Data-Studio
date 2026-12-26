// The record view's "Game preview" (Direction D v31's strip under an item's model): which rows have one, what it
// reads, and whether the strip is folded, kept between runs. Pure: no React.

import type { Step } from "../../lib/api";

/** The lists of a row the game's tooltip reads beside the row's own columns: an item's 134-byte record. */
export const PREVIEW_LISTS: Record<string, readonly string[]> = { Item: ["fixed_record"] };
/** How many values of such a list are read: more than the longest record holds. */
export const PREVIEW_BYTES = 200;

/** Whether rows of this type have a preview: only an item is drawn by rules the studio has from the game. */
export const hasGamePreview = (typeName: string): boolean => typeName in PREVIEW_LISTS;

/** The path of one of the row's lists. */
export const previewList = (list: Step[], step: Step, name: string): Step[] => [...list, step, name];

/** Where the strip's fold is kept between runs. */
export const PREVIEW_KEPT = "studio.record.gamePreview";
/** Anything but the fold's own kept word is the strip open, as at the first run. */
export const foldedFromKept = (kept: string | null): boolean => kept === "folded";
export const keptOfFolded = (folded: boolean): string => (folded ? "folded" : "open");

/** The tabs of the strip under a record's model (StageStrip.tsx). */
export type StripTab = "preview" | "balance";
/** Where the tab last shown is kept between runs. */
export const STRIP_KEPT = "studio.record.strip";
/** A list's tabs: the game's tooltip for an item, Balance where the list has numbers to compare (`metrics`: how many). */
export const stripTabs = (schemaId: string, metrics: number): StripTab[] => [...(schemaId === "ITEM" ? (["preview"] as const) : []), ...(metrics > 0 ? (["balance"] as const) : [])];
/** The tab shown: the one kept where the list has it, else its first; null for a list with no strip. */
export const stripTabOf = (kept: string | null, tabs: readonly StripTab[]): StripTab | null => tabs.find((t) => t === kept) ?? tabs[0] ?? null;
