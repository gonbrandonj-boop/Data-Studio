// The world editor's workspace: where each panel is (a dock, a floating window, or closed), how big the docks are, and
// the layouts kept by name. Pure, but for the two calls that read and write the browser's store.

export type Side = "left" | "right" | "bottom";
export type Place = Side | "float" | "closed";

/** A panel as the page declares it: `home` is where it is in the first layout. */
export interface PanelDef { id: string; name: string; home: Place }

export interface Layout {
  /** Where each panel is; one not named is at its home. */
  at: Record<string, Place>;
  /** Each dock's size in pixels: the width of a side dock, the height of the bottom one. */
  size: Record<Side, number>;
  /** The panel shown in a dock that holds several. */
  tab: Partial<Record<Side, string>>;
}

/** What is kept: the layout as it is, and those saved by name. */
export interface Kept { now: Layout; saved: Record<string, Layout> }

export const SIDES: readonly Side[] = ["left", "right", "bottom"];
const PLACES: readonly Place[] = [...SIDES, "float", "closed"];
/** A dock's least, first and most size. */
export const SIZES: Record<Side, readonly [number, number, number]> = { left: [200, 288, 560], right: [260, 340, 640], bottom: [120, 220, 520] };
/** Layouts kept by name, and how long a name is. */
export const MOST_SAVED = 12;
export const MOST_NAME = 40;

export const firstLayout = (): Layout => ({ at: {}, size: { left: SIZES.left[1], right: SIZES.right[1], bottom: SIZES.bottom[1] }, tab: {} });

export const placeOf = (l: Layout, p: PanelDef): Place => l.at[p.id] ?? p.home;
export const panelsAt = <P extends PanelDef>(l: Layout, panels: readonly P[], place: Place): P[] => panels.filter((p) => placeOf(l, p) === place);
/** The panel a dock shows: the one chosen while it is still there, else its first. */
export const shownAt = <P extends PanelDef>(l: Layout, panels: readonly P[], side: Side): P | null => {
  const here = panelsAt(l, panels, side);
  return here.find((p) => p.id === l.tab[side]) ?? here[0] ?? null;
};

const isSide = (p: Place): p is Side => p !== "float" && p !== "closed";
/** Panel `id` moved to `to`; in a dock it is the one shown. */
export const moved = (l: Layout, id: string, to: Place): Layout => ({ ...l, at: { ...l.at, [id]: to }, tab: isSide(to) ? { ...l.tab, [to]: id } : l.tab });
export const tabShown = (l: Layout, side: Side, id: string): Layout => ({ ...l, tab: { ...l.tab, [side]: id } });
/** A dock's size kept between its least and its most. */
export const clamped = (side: Side, size: number) => Math.round(Math.min(SIZES[side][2], Math.max(SIZES[side][0], Number.isFinite(size) ? size : SIZES[side][1])));
export const resized = (l: Layout, side: Side, size: number): Layout => ({ ...l, size: { ...l.size, [side]: clamped(side, size) } });

const record = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
/** A layout read from the store, which may hold anything: what is no layout's part is left at its first value. */
export function layoutOf(value: unknown): Layout {
  const l = firstLayout();
  if (!record(value)) return l;
  if (record(value.at)) for (const [id, place] of Object.entries(value.at)) if (PLACES.includes(place as Place)) l.at[id] = place as Place;
  if (record(value.size)) for (const side of SIDES) if (typeof value.size[side] === "number") l.size[side] = clamped(side, value.size[side]);
  if (record(value.tab)) for (const side of SIDES) if (typeof value.tab[side] === "string") l.tab[side] = value.tab[side];
  return l;
}

export const cleanName = (name: string) => name.replace(/\s+/g, " ").trim().slice(0, MOST_NAME);
/** `now` saved as `name` (an old one of that name is replaced); null when the name is empty or no more can be kept. */
export function savedAs(k: Kept, name: string): Kept | null {
  const as = cleanName(name);
  if (!as || as === "__proto__" || (!Object.hasOwn(k.saved, as) && Object.keys(k.saved).length >= MOST_SAVED)) return null;
  return { ...k, saved: { ...k.saved, [as]: k.now } };
}
export function forgotten(k: Kept, name: string): Kept {
  const { [name]: _, ...saved } = k.saved;
  return { ...k, saved };
}

export function keptOf(text: string | null): Kept {
  let value: unknown = null;
  try {
    value = text === null ? null : JSON.parse(text);
  } catch {
    // Not a layout: the first one, then.
  }
  const saved: Record<string, Layout> = {};
  if (record(value) && record(value.saved))
    for (const [name, l] of Object.entries(value.saved).slice(0, MOST_SAVED)) if (cleanName(name) === name && name !== "__proto__") saved[name] = layoutOf(l);
  return { now: layoutOf(record(value) ? value.now : null), saved };
}

export function readKept(key: string): Kept {
  try {
    return keptOf(localStorage.getItem(key));
  } catch {
    return keptOf(null);
  }
}
export function writeKept(key: string, k: Kept) {
  try {
    localStorage.setItem(key, JSON.stringify(k));
  } catch {
    // Not remembered, then: the layout still holds for this run.
  }
}
