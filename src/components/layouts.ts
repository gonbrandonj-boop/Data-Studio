// Workspace layouts (Direction D v31's "Workspace layouts"): the five arrangements of one to four areas, the presets
// that come with the studio, and the layouts a user names and keeps. Pure: no React, no store.
//
// A layout is how the window is divided, where the dividers stand and whether Details is shown. It names no document:
// tabs are of one run, so a layout is laid over whatever is open when it is chosen, and a document is never opened,
// closed, saved or changed by choosing one.

import { PLACES, type Place, type Placing } from "../features/drawer/place.ts";
import { MAX_SPLIT, MIN_SPLIT, type Layout, type Shape } from "./panes.ts";

/** What Details shows with a layout; left out: Details stays as the user has it. */
export type LayoutDetails = "properties" | "changes" | "hidden";

export interface NamedLayout {
  name: string;
  shape: Shape;
  /** The first column's share of the width, and the upper row's of the height. */
  split: number;
  down: number;
  details?: LayoutDetails;
  /** Where Details stands with the layout (features/drawer/place.ts); left out, and with Details hidden: where the
   *  user has it. A layout kept before Details had places has none. Kept without `details` when the panel showed a
   *  tab a layout cannot name: the place is laid, and shown or hidden is left as it is found. */
  place?: Place;
}

/** What a layout keeps of Details as it is now: `shown` is whether it shows for the document in front, chosen or as
 *  the studio starts it (null: that document has no Details), `tab` the one shown, `place` where the panel stands.
 *  Shown, its place is kept whatever its tab; a tab a layout cannot name (References and Problems are of one row)
 *  keeps the place alone. A document without Details keeps nothing: the layout then leaves Details as it finds it. */
export function detailsToKeep(shown: boolean | null, tab: string, place: Place): Pick<NamedLayout, "details" | "place"> {
  if (shown === null) return {};
  if (!shown) return { details: "hidden" };
  const shows = DETAILS.find((d) => d !== "hidden" && d === tab);
  return { ...(shows && { details: shows }), place };
}

/** Where Details stands once `named` is laid. A layout that shows Details (a tab, or a place it kept) shows the panel
 *  itself, not the strip it was folded to, and where the layout says if it says; one that hides Details, or says
 *  nothing of it, leaves `now` as it is. */
export function placingLaid(named: Pick<NamedLayout, "details" | "place">, now: Placing): Placing {
  if (named.details === "hidden" || (!named.details && !named.place)) return now;
  return { ...now, ...(named.place && { place: named.place }), folded: false };
}

/** The arrangements, in the order they are offered, with the words under each. */
export const SHAPES: readonly { shape: Shape; label: string; says: string }[] = [
  { shape: "one", label: "Single", says: "One area: the tab in front has the workspace" },
  { shape: "columns", label: "Side by side", says: "Two areas, side by side" },
  { shape: "rows", label: "Stacked", says: "Two areas, one above the other" },
  { shape: "three", label: "Three areas", says: "One tall area at the left, two at the right" },
  { shape: "four", label: "Four areas", says: "Two rows of two" },
];

/** The layouts that come with the studio. They are not kept in storage and cannot be removed. */
export const PRESETS: readonly (NamedLayout & { says: string })[] = [
  { name: "Edit", shape: "one", split: 0.5, down: 0.5, details: "properties", says: "One document with its Properties beside it" },
  { name: "Review", shape: "one", split: 0.5, down: 0.5, details: "changes", says: "One document with its Changes beside it" },
  { name: "Art", shape: "columns", split: 0.62, down: 0.5, details: "hidden", says: "A model or a picture large at the left, another file at the right; Details hidden" },
  { name: "Database", shape: "rows", split: 0.5, down: 0.58, details: "hidden", says: "Two tables, one above the other; Details hidden" },
  { name: "Compare", shape: "columns", split: 0.5, down: 0.5, details: "hidden", says: "Two documents side by side, in halves; Details hidden" },
];

/** The arrangement on screen: by how many areas are in use, and whether two stand one above the other. */
export function shapeOf(layout: Layout): Shape {
  const areas = 1 + [layout.side, layout.third ?? [], layout.fourth ?? []].filter((l) => l.length > 0).length;
  return areas >= 4 ? "four" : areas === 3 ? "three" : areas === 2 ? (layout.stack ? "rows" : "columns") : "one";
}

export const MOST_LAYOUTS = 24;
export const MOST_NAME = 40;
const KEPT_VERSION = 1;
const SHAPE_NAMES: readonly Shape[] = ["one", "columns", "rows", "three", "four"];
const DETAILS: readonly LayoutDetails[] = ["properties", "changes", "hidden"];

/** A name as it is kept: without the spaces round it, runs of spaces as one. */
export const tidyName = (name: string): string => name.trim().replace(/\s+/g, " ");

/** Why a layout cannot be kept under `name`; null when it can. A preset's name stays the preset's. */
export function nameWhy(name: string, kept: readonly NamedLayout[]): string | null {
  const n = tidyName(name);
  if (!n) return "Give the layout a name first";
  if (n.length > MOST_NAME) return `A layout's name is at most ${MOST_NAME} characters: this one has ${n.length}`;
  if (PRESETS.some((p) => p.name.toLowerCase() === n.toLowerCase())) return `${PRESETS.find((p) => p.name.toLowerCase() === n.toLowerCase())!.name} is a layout that comes with the studio: choose another name`;
  if (!kept.some((k) => k.name.toLowerCase() === n.toLowerCase()) && kept.length >= MOST_LAYOUTS) return `${MOST_LAYOUTS} layouts are kept already: remove one first`;
  return null;
}

/** The kept layouts with `layout` among them: one of the same name (whatever its capitals) is replaced in its place. */
export function withLayout(kept: readonly NamedLayout[], layout: NamedLayout): NamedLayout[] {
  const next = { ...layout, name: tidyName(layout.name) };
  const at = kept.findIndex((k) => k.name.toLowerCase() === next.name.toLowerCase());
  return at < 0 ? [...kept, next] : kept.map((k, i) => (i === at ? next : k));
}

export const withoutLayout = (kept: readonly NamedLayout[], name: string): NamedLayout[] => kept.filter((k) => k.name !== name);

const share = (n: unknown): number => (typeof n === "number" && n >= MIN_SPLIT && n <= MAX_SPLIT ? n : 0.5);

export const layoutsToKeep = (kept: readonly NamedLayout[]): string => JSON.stringify({ version: KEPT_VERSION, layouts: kept });

/** The kept layouts as far as they can be read. Text that is no list of this version is no layouts; an entry without
 *  a usable name or arrangement is left out and the others stay; a divider out of range stands in the middle; a
 *  second entry of one name, and any past the most that are kept, are left out. */
export function layoutsFromKept(text: string | null): NamedLayout[] {
  try {
    const v: unknown = JSON.parse(text ?? "");
    if (typeof v !== "object" || v === null || Array.isArray(v)) return [];
    const { version, layouts } = v as { version?: unknown; layouts?: unknown };
    if (version !== KEPT_VERSION || !Array.isArray(layouts)) return [];
    const out: NamedLayout[] = [];
    for (const entry of layouts as unknown[]) {
      if (typeof entry !== "object" || entry === null) continue;
      const { name, shape, split, down, details, place } = entry as Record<string, unknown>;
      const known = SHAPE_NAMES.find((s) => s === shape);
      if (typeof name !== "string" || !known) continue;
      const n = tidyName(name);
      if (!n || n.length > MOST_NAME || out.some((o) => o.name.toLowerCase() === n.toLowerCase())) continue;
      if (PRESETS.some((p) => p.name.toLowerCase() === n.toLowerCase())) continue;
      const shows = DETAILS.find((d) => d === details);
      // A place is of a layout that does not hide Details; one it never wrote is no place, and the rest of the layout stays.
      const stands = shows !== "hidden" ? PLACES.find((p) => p === place) : undefined;
      out.push({ name: n, shape: known, split: share(split), down: share(down), ...(shows && { details: shows }), ...(stands && { place: stands }) });
      if (out.length === MOST_LAYOUTS) break;
    }
    return out;
  } catch {
    return [];
  }
}
