// The window's areas for open tabs, one to four: which tab each shows, where each stands, which one keys and commands
// go to, what moving a tab across, closing one or arranging them leaves, the dividers between them, and what is kept
// between runs. Pure: no React, no store.
//
// A tab is in one area, so a document never has two editors. The tab in front (`activeTab`) is the one keys and commands
// go to; its area has the focus. The other area keeps showing its own tab (`behind`), which takes no key until it is
// chosen. Nothing here names an area's tab twice: what an area shows is worked out from the tabs, so a tab closed or
// moved by any part of the program leaves no stale name behind.

type TabOf = { key: string; kind: string };

/** `side`: the tabs of the second area, by key; none: one area. `behind`: the tab shown in the area without the focus.
 *  `split`: the first area's share of the width.
 *
 *  Up to four areas (Direction D v31's one to four panes). What follows is left out of the object until it is used,
 *  so a window of one or two areas is exactly what it was: `third` and `fourth`, the tabs of those areas; `last`,
 *  the tabs shown before, newest first, by which an area that neither has the focus nor holds `behind` shows its
 *  newest; `stack`, two areas one above the other; `down`, the upper row's share of the height. */
export interface Layout {
  side: string[];
  behind: string | null;
  split: number;
  third?: string[];
  fourth?: string[];
  last?: string[];
  stack?: boolean;
  down?: number;
}

/** An area's number: 0 the first. */
export type Area = 0 | 1 | 2 | 3;
export const AREAS: readonly Area[] = [0, 1, 2, 3];
/** An area in words: "the second area". */
export const AREA_NAMES: readonly string[] = ["first", "second", "third", "fourth"];
/** How many tabs `last` remembers. */
const MOST_LAST = 24;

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

/** The area `key` is in: 0 the first. */
export const areaOf = (layout: Pick<Layout, "side" | "third" | "fourth">, key: string): Area =>
  layout.side.includes(key) ? 1 : layout.third?.includes(key) ? 2 : layout.fourth?.includes(key) ? 3 : 0;

/** The tab each of the four areas shows; null for an area with nothing to show. The area of the tab in front shows
 *  it; another shows `behind` while that is a tab of it, else the newest of its tabs in `last`, else its last tab.
 *
 *  `alone` names the tabs that are never on screen with another (a map: its editor listens to the whole window and
 *  draws through the one 3D view). One in front has the window to itself, the other areas' tabs staying where they
 *  are for when another tab is chosen; behind, the first area shows another of its tabs in its place. */
export function shownAll(tabs: readonly TabOf[], activeTab: string, layout: Layout, alone: (key: string) => boolean = () => false): [string | null, string | null, string | null, string | null] {
  const out: [string | null, string | null, string | null, string | null] = [activeTab, null, null, null];
  if (alone(activeTab) || !tabs.some((t) => areaOf(layout, t.key) !== 0)) return out;
  const focus = areaOf(layout, activeTab);
  for (const area of AREAS) {
    if (area === focus) {
      out[area] = activeTab;
      continue;
    }
    const its = tabs.filter((t) => areaOf(layout, t.key) === area && !(area === 0 && alone(t.key)));
    out[area] = its.find((t) => t.key === layout.behind)?.key ?? layout.last?.find((k) => its.some((t) => t.key === k)) ?? its.at(-1)?.key ?? null;
  }
  return out;
}

/** The tab the first area shows once Home is not in front: as `shownAll` picks it for an area without the focus
 *  (`behind`, else the newest in `last`), else the one used last (`recent`, newest first). Null with no such tab. */
export function underHome(tabs: readonly TabOf[], layout: Layout, recent: readonly string[]): string | null {
  const its = tabs.filter((t) => t.key !== "dashboard" && areaOf(layout, t.key) === 0).map((t) => t.key);
  return its.find((k) => k === layout.behind) ?? layout.last?.find((k) => its.includes(k)) ?? recent.find((k) => its.includes(k)) ?? null;
}

/** The tabs the first two areas show (`shownAll`): what a window of two areas is asked. */
export function shownIn(tabs: readonly TabOf[], activeTab: string, layout: Layout, alone: (key: string) => boolean = () => false): [string | null, string | null] {
  const [first, second] = shownAll(tabs, activeTab, layout, alone);
  return [first, second];
}

/** How many areas are on screen. */
export const areasOn = (shown: readonly (string | null)[]): number => shown.filter((k) => k !== null).length;

/** Where an area on screen stands in the workspace's grid: two columns and two rows with a divider's track between
 *  (CSS grid lines). */
export interface Placed {
  key: string;
  area: Area;
  column: string;
  row: string;
}
/** The areas on screen, placed. One has the workspace; two stand side by side, or one above the other with `stack`;
 *  of three the first is tall at the left and the others share the right; four make two rows of two. `across` and
 *  `down`: whether the grid has a divider between columns and between rows; `downColumn`: the columns the row
 *  divider crosses. */
export function placed(shown: readonly (string | null)[], stack: boolean): { parts: Placed[]; across: boolean; down: boolean; downColumn: string } {
  const on = AREAS.flatMap((area) => (shown[area] != null ? [{ area, key: shown[area] as string }] : []));
  const n = on.length;
  const WHOLE = "1 / -1";
  const at: [string, string][] =
    n <= 1 ? [[WHOLE, WHOLE]]
    : n === 2 ? (stack ? [[WHOLE, "1"], [WHOLE, "3"]] : [["1", WHOLE], ["3", WHOLE]])
    : n === 3 ? [["1", WHOLE], ["3", "1"], ["3", "3"]]
    : [["1", "1"], ["3", "1"], ["1", "3"], ["3", "3"]];
  return {
    parts: on.map((p, i) => ({ ...p, column: at[i]![0], row: at[i]![1] })),
    across: n >= 3 || (n === 2 && !stack),
    down: n >= 3 || (n === 2 && stack),
    downColumn: n === 3 ? "3" : WHOLE,
  };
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

/** `layout` with these tabs in its second, third and fourth areas. An area left empty gives its number to the next,
 *  so the areas in use are always the first ones; `third` and `fourth` are in the object only while they hold a tab. */
function withAreas(layout: Layout, lists: readonly (readonly string[])[], behind: string | null): Layout {
  const [side = [], third = [], fourth = []] = lists.filter((l) => l.length > 0).map((l) => [...l]);
  const { third: _third, fourth: _fourth, ...rest } = layout;
  return { ...rest, side, behind, ...(third.length > 0 && { third }), ...(fourth.length > 0 && { fourth }) };
}

/** The tab `key` put in area `to`, and in front there. The area it left shows the tab that stood before it in the
 *  strip, else the one after. An area that is not in use yet is the next free one, whatever number was asked. */
export function moved(tabs: readonly TabOf[], activeTab: string, layout: Layout, key: string, to: Area): { layout: Layout; activeTab: string } {
  if (areaOf(layout, key) === to || !tabs.some((t) => t.key === key)) return { layout, activeTab };
  const left = areaOf(layout, key);
  const from = tabs.filter((t) => areaOf(layout, t.key) === left && t.key !== key);
  const at = tabs.findIndex((t) => t.key === key);
  const before = from.filter((t) => tabs.indexOf(t) < at).at(-1) ?? from[0];
  const lists = [layout.side, layout.third ?? [], layout.fourth ?? []].map((l, i) => (i + 1 === to ? [...l.filter((k) => k !== key), key] : l.filter((k) => k !== key)));
  // The tab in front before stays shown when it is in the area left; else the neighbour is.
  const stays = activeTab !== key && areaOf(layout, activeTab) !== to ? activeTab : (before?.key ?? null);
  const next = withAreas(layout, lists, stays);
  // With more than two areas, `behind` names one tab and the other areas show theirs by `last`: it starts with what
  // is on screen now, so no area changes its tab because another one was made. The area left shows its neighbour.
  if (layout.last || next.third) {
    const seen = shownAll(tabs, activeTab, layout).filter((k): k is string => k !== null);
    // Only an area whose tab on screen is the one that leaves shows another: the neighbour.
    const order = [...(seen.includes(key) && before ? [before.key] : []), ...seen, ...(layout.last ?? [])];
    next.last = order.filter((k, i) => k !== key && order.indexOf(k) === i);
  }
  return { layout: next, activeTab: key };
}

/** `layout` with the tabs of `areas` put in its second to fourth area (a tab is in one area), for a workspace opened
 *  again as it stood. Each names the area's number among the areas in use (1: the second area) and goes after the
 *  tabs there; with `insert` it is a new area at that number, the ones from there standing one further. More areas
 *  than the window holds share the last. `shown`: the tab in front first, then the tab each other area shows; `at`:
 *  the dividers and whether two areas stand one above the other, where it names them. */
export function stood(layout: Layout, areas: readonly { at: number; insert: boolean; keys: readonly string[] }[], shown: readonly string[], at: { split?: number; down?: number; stack?: boolean }): Layout {
  const added = new Set(areas.flatMap((a) => a.keys));
  let lists = [layout.side, layout.third ?? [], layout.fourth ?? []].map((l) => l.filter((k) => !added.has(k))).filter((l) => l.length > 0);
  for (const area of [...areas].sort((a, b) => a.at - b.at)) {
    const i = Math.max(0, area.at - 1);
    if (area.insert || i >= lists.length) lists.splice(Math.min(i, lists.length), 0, [...area.keys]);
    else lists[i] = [...lists[i]!, ...area.keys];
  }
  if (lists.length > 3) lists = [lists[0]!, lists[1]!, lists.slice(2).flat()];
  const { stack: _stack, ...rest } = layout;
  const next = withAreas(rest, lists, null);
  if (inRange(at.split)) next.split = at.split;
  if (inRange(at.down)) next.down = at.down;
  if ((at.stack ?? layout.stack) && next.side.length > 0 && !next.third) next.stack = true;
  const front = shown[0];
  // Two areas show the other one's tab by `behind`, as they always did; more show theirs by `last`.
  if (!next.third && !layout.last) return { ...next, behind: shown.find((k) => front !== undefined && areaOf(next, k) !== areaOf(next, front)) ?? null };
  const order = [...shown, ...(layout.last ?? [])];
  return { ...next, last: order.filter((k, i) => order.indexOf(k) === i).slice(0, MOST_LAST) };
}

/** The layout without the tabs that are no longer open; the same object when none went. */
export function pruned(tabs: readonly TabOf[], layout: Layout): Layout {
  const open = new Set(tabs.map((t) => t.key));
  const was = [layout.side, layout.third ?? [], layout.fourth ?? []];
  const lists = was.map((l) => l.filter((k) => open.has(k)));
  const behind = lists.some((l) => l.length > 0) && layout.behind !== null && open.has(layout.behind) ? layout.behind : null;
  const last = layout.last?.filter((k) => open.has(k));
  if (lists.every((l, i) => l.length === was[i]!.length) && behind === layout.behind && last?.length === layout.last?.length) return layout;
  const next = withAreas(layout, lists, behind);
  if (last) next.last = last;
  return next;
}

/** `last` after the tab in front changed from `was` to `now`: both at its head, `now` first. */
export function lastAfter(layout: Layout, was: string, now: string): string[] {
  return [now, was, ...(layout.last ?? []).filter((k) => k !== now && k !== was)].slice(0, MOST_LAST);
}

/** The arrangements the Workspace menu offers (Direction D v31's "Workspace layouts"). */
export type Shape = "one" | "columns" | "rows" | "three" | "four";
export const SHAPE_AREAS: Record<Shape, number> = { one: 1, columns: 2, rows: 2, three: 3, four: 4 };

/** The open tabs arranged in `shape`: the tab in front stays in the first area with every tab that never leaves it
 *  (`movable` says which may), and each further area takes one other tab, the ones on screen now first, then in the
 *  strip's order; the rest stay in the first area. `short`: how many areas could not be filled, there being too few
 *  tabs that may stand in one. */
export function arranged(tabs: readonly TabOf[], activeTab: string, layout: Layout, shape: Shape, movable: (tab: TabOf) => boolean): { layout: Layout; short: number } {
  const want = SHAPE_AREAS[shape] - 1;
  const seen = shownAll(tabs, activeTab, layout);
  const able = tabs.filter((t) => t.key !== activeTab && movable(t));
  const first = [...able.filter((t) => seen.includes(t.key)), ...able.filter((t) => !seen.includes(t.key))].slice(0, want);
  // In the strip's order, so the areas read as the tabs do.
  const taken = tabs.filter((t) => first.includes(t));
  const { stack: _stack, ...rest } = layout;
  const next = withAreas(rest, taken.map((t) => [t.key]), null);
  return { layout: shape === "rows" ? { ...next, stack: true } : next, short: want - taken.length };
}

/** The divider moved by `by` of the width: never so far that an area is too narrow to use. */
export function resized(split: number, by: number): number {
  const from = Number.isFinite(split) ? split : MIDDLE;
  return Math.round(Math.min(MAX_SPLIT, Math.max(MIN_SPLIT, from + by)) * 1000) / 1000;
}

const KEPT_VERSION = 1;

const inRange = (n: unknown): n is number => typeof n === "number" && n >= MIN_SPLIT && n <= MAX_SPLIT;

/** What is kept between runs. Tabs are of one run (their documents are opened anew), so only the dividers' places
 *  are: the one between the rows only once it was moved. */
export const toKeep = (layout: Layout): string => JSON.stringify({ version: KEPT_VERSION, split: layout.split, ...(layout.down !== undefined && { down: layout.down }) });

/** The layout to start with from what was kept: one area, the dividers where they were. Anything not written by
 *  `toKeep` (another version, a number out of range, text that is no JSON) is the plain layout. */
export function fromKept(kept: string | null): Layout {
  try {
    const v: unknown = JSON.parse(kept ?? "");
    if (typeof v !== "object" || v === null || Array.isArray(v)) return ONE_AREA;
    const { version, split, down } = v as { version?: unknown; split?: unknown; down?: unknown };
    if (version !== KEPT_VERSION || !inRange(split)) return ONE_AREA;
    return { ...ONE_AREA, split, ...(inRange(down) && { down }) };
  } catch {
    return ONE_AREA;
  }
}
