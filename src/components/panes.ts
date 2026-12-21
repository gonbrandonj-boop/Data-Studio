// The window's two areas for open tabs: which tab each shows, which one keys and commands go to, what moving a tab
// across or closing one leaves, the divider between them, and what is kept between runs. Pure: no React, no store.
//
// A tab is in one area, so a document never has two editors. The tab in front (`activeTab`) is the one keys and commands
// go to; its area has the focus. The other area keeps showing its own tab (`behind`), which takes no key until it is
// chosen. Nothing here names an area's tab twice: what an area shows is worked out from the tabs, so a tab closed or
// moved by any part of the program leaves no stale name behind.

type TabOf = { key: string; kind: string };

/** `side`: the tabs of the second area, by key; none: one area. `behind`: the tab shown in the area without the focus.
 *  `split`: the first area's share of the width. */
export interface Layout {
  side: string[];
  behind: string | null;
  split: number;
}

export const MIN_SPLIT = 0.2;
export const MAX_SPLIT = 0.8;
const MIDDLE = 0.5;
/** A press of an arrow key on the divider. */
export const SPLIT_STEP = 0.02;

/** The least width of an area, in CSS pixels: under it a table's two rows of tools no longer hold what they must. */
export const MIN_AREA = 600;
/** Whether a workspace this wide holds two areas. A narrower one shows the tab in front alone; the second area's tabs
 *  stay where they are for when the window is wider again. */
export const fitsTwo = (width: number): boolean => width >= 2 * MIN_AREA;

export const ONE_AREA: Layout = { side: [], behind: null, split: MIDDLE };

/** The area `key` is in: 0 the first, 1 the second. */
export const areaOf = (layout: Pick<Layout, "side">, key: string): 0 | 1 => (layout.side.includes(key) ? 1 : 0);

/** The tab each area shows; the second is null with one area. The area of the tab in front shows it; the other shows
 *  `behind` while that is a tab of it, else its last tab.
 *
 *  `alone` names the tabs that are never on screen with another (a map: its editor listens to the whole window and
 *  draws through the one 3D view). One in front has the window to itself, the second area's tabs staying where they
 *  are for when another tab is chosen; behind, the first area shows another of its tabs in its place. */
export function shownIn(tabs: readonly TabOf[], activeTab: string, layout: Layout, alone: (key: string) => boolean = () => false): [string | null, string | null] {
  const side = tabs.filter((t) => layout.side.includes(t.key));
  if (side.length === 0 || alone(activeTab)) return [activeTab, null];
  const focus = areaOf(layout, activeTab);
  const others = focus === 0 ? side : tabs.filter((t) => !layout.side.includes(t.key) && !alone(t.key));
  const other = others.find((t) => t.key === layout.behind)?.key ?? others.at(-1)?.key ?? null;
  return focus === 0 ? [activeTab, other] : [other, activeTab];
}

/** Whether keys and commands go to the tab `key`: only to the one in front, however many are on screen. */
export const takesKeys = (activeTab: string, key: string): boolean => activeTab === key;

/** `behind` after the tab in front changed from `was` to `now`: a tab chosen in the other area leaves `was` shown in
 *  its own; one chosen in the same area takes its place, and the other area keeps its tab. */
export function behindAfter(tabs: readonly TabOf[], layout: Layout, was: string, now: string): string | null {
  if (areaOf(layout, was) === areaOf(layout, now)) return layout.behind;
  return tabs.some((t) => t.key === was) ? was : layout.behind;
}

/** Whether a tab may go to the second area. Home, a client's page, Settings and What's new are pages there is one of,
 *  and a map tab is shown alone (`shownIn`): they stay in the first. */
export function canGoBeside(tab: TabOf, isMap: boolean): boolean {
  return !isMap && (tab.kind === "table" || tab.kind === "asset" || tab.kind === "legacyfile");
}

/** The tab `key` put in area `to`, and in front there. The area it left shows the tab that stood before it in the
 *  strip, else the one after. */
export function moved(tabs: readonly TabOf[], activeTab: string, layout: Layout, key: string, to: 0 | 1): { layout: Layout; activeTab: string } {
  if (areaOf(layout, key) === to || !tabs.some((t) => t.key === key)) return { layout, activeTab };
  const from = tabs.filter((t) => areaOf(layout, t.key) !== to && t.key !== key);
  const at = tabs.findIndex((t) => t.key === key);
  const before = from.filter((t) => tabs.indexOf(t) < at).at(-1) ?? from[0];
  const side = to === 1 ? [...layout.side, key] : layout.side.filter((k) => k !== key);
  // The tab in front before stays shown when it is in the area left; else the neighbour is.
  const stays = activeTab !== key && areaOf(layout, activeTab) !== to ? activeTab : (before?.key ?? null);
  return { layout: { ...layout, side, behind: stays }, activeTab: key };
}

/** The layout without the tabs that are no longer open; the same object when none went. */
export function pruned(tabs: readonly TabOf[], layout: Layout): Layout {
  const open = new Set(tabs.map((t) => t.key));
  const side = layout.side.filter((k) => open.has(k));
  const behind = side.length > 0 && layout.behind !== null && open.has(layout.behind) ? layout.behind : null;
  return side.length === layout.side.length && behind === layout.behind ? layout : { ...layout, side, behind };
}

/** The divider moved by `by` of the width: never so far that an area is too narrow to use. */
export function resized(split: number, by: number): number {
  const from = Number.isFinite(split) ? split : MIDDLE;
  return Math.round(Math.min(MAX_SPLIT, Math.max(MIN_SPLIT, from + by)) * 1000) / 1000;
}

const KEPT_VERSION = 1;

/** What is kept between runs. Tabs are of one run (their documents are opened anew), so only the divider's place is. */
export const toKeep = (layout: Layout): string => JSON.stringify({ version: KEPT_VERSION, split: layout.split });

/** The layout to start with from what was kept: one area, the divider where it was. Anything not written by `toKeep`
 *  (another version, a number out of range, text that is no JSON) is the plain layout. */
export function fromKept(kept: string | null): Layout {
  try {
    const v: unknown = JSON.parse(kept ?? "");
    if (typeof v !== "object" || v === null || Array.isArray(v)) return ONE_AREA;
    const { version, split } = v as { version?: unknown; split?: unknown };
    if (version !== KEPT_VERSION || typeof split !== "number" || !(split >= MIN_SPLIT && split <= MAX_SPLIT)) return ONE_AREA;
    return { ...ONE_AREA, split };
  } catch {
    return ONE_AREA;
  }
}
