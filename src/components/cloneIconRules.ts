// "Clone" in Quick edit, for an item: the copy can get an icon of its own, a free icon of the original's sheet that
// gets the original's picture (legacy/clone_icon.rs makes it with the copy, as one action). This is what the form
// asks for and the words it says; nothing is written here.

import type { CloneIcon, IconCell, IconOffer, IconPlan } from "../lib/api";

export type { CloneIcon, IconOffer, IconPlan };

const fileOf = (path: string) => path.slice(path.lastIndexOf("\\") + 1);

/** What the table offered: an icon to take, or why this row gets none; null while it is read. */
export type Offered = IconOffer | { why: string } | null;

/** Whether the box can be ticked: an icon is offered. */
export const iconOffered = (offer: Offered): offer is IconOffer => offer !== null && !("why" in offer);

/** What is sent for an icon of its own once the client's index is known (`seen`); null: not ticked, none is offered,
 *  or the index is not known. `shown`: what the preview said of the icon, which the copy must still find so. */
export function iconOf(ticked: boolean, offer: Offered, seen: string | null, shown?: Pick<IconPlan, "value" | "blank"> | null): CloneIcon | null {
  if (!ticked || !iconOffered(offer) || seen === null) return null;
  return { seen, expect: shown?.value, blank: shown?.blank };
}

/** Why the copy cannot be made as the form stands: the box is ticked and the row gets no icon of its own (any more),
 *  so a copy made now would share the original's although the form asked for its own. Null: nothing is in the way. */
export function iconBlocked(ticked: boolean, offer: Offered, icon: CloneIcon | null): string | null {
  if (!ticked || icon) return null;
  if (offer && "why" in offer) return `The copy cannot get an icon of its own: ${offer.why}. Untick "Its own icon" to make it with the original's.`;
  return "The copy's own icon is still being read.";
}

/** "The original draws icon 6 of 01.dds. 7 icons of that sheet are drawn by no item: the copy would get icon 1, which
 *  holds no picture now." */
export function iconLine(o: IconOffer): string {
  const sheet = fileOf(o.sheet);
  const free = o.free === 1 ? "1 icon of that sheet is" : `${o.free} icons of that sheet are`;
  const taken = o.blank ? "which holds no picture now" : "whose picture no item draws: it would be written over";
  return `The original draws icon ${o.current} of ${sheet}. ${free} drawn by no item: the copy would get icon ${o.value}, ${taken}.`;
}

/** What the message says of the icon once the copy is made. */
export function iconMade(plan: IconPlan): string {
  return ` Its icon is icon ${plan.value} of ${fileOf(plan.sheet)}, a copy of the original's picture: the sheet's change waits in the client's change list, and "Replace picture…" in the icon picker gives it another.`;
}

/** Unticked, what the copy's icon is. */
export const ICON_SHARED = "Unticked, the copy draws the original's icon, and a new picture for one changes both.";

/** The sheet a cell is read from, as the client is asked for it: its file and the one read in its place. */
export const sheetKey = (c: Pick<IconCell, "file" | "fallback">): string => `${c.file}|${c.fallback ?? ""}`;

/** The sheets to read for the cells shown, each once. */
export function sheetsOf(cells: readonly Pick<IconCell, "file" | "fallback">[]): { key: string; file: string; fallback: string | null }[] {
  const seen = new Map<string, { key: string; file: string; fallback: string | null }>();
  for (const c of cells) seen.set(sheetKey(c), { key: sheetKey(c), file: c.file, fallback: c.fallback });
  return [...seen.values()];
}
