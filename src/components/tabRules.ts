// The tab row's rules (Direction D v31, C4; its workspace list DESK-006 and DESK-007): which tabs a bulk close
// closes, where a pinned tab stands, how a tab is moved along the row, the tabs by last use, the open documents a
// typed text finds, and which closed tab can be opened again. Pure: no React, no store.
type TabOf = { key: string; kind: string; archiveId?: number; pinned?: true };

const HOME = "dashboard";

/** A client's or archive's own tab that a bulk close must leave: closing it closes every tab in it, and one of
 *  those is the tab kept or a pinned one. */
const holdsKept = (tabs: readonly TabOf[], t: TabOf, keep: TabOf | undefined): boolean =>
  t.kind === "archive" && (keep?.archiveId === t.archiveId || tabs.some((p) => p.pinned && p.key !== t.key && p.archiveId === t.archiveId));

/** What "Close others" closes: all but Home, `keep` itself, the pinned tabs, and the client or archive `keep` or a
 *  pinned tab is in. */
export function othersOf(tabs: readonly TabOf[], keep: string): string[] {
  const kept = tabs.find((t) => t.key === keep);
  return tabs.filter((t) => t.key !== keep && t.key !== HOME && !t.pinned && !holdsKept(tabs, t, kept)).map((t) => t.key);
}

/** What "Close to the right" closes: the tabs after `key` in the row, by the same rules. */
export function rightOf(tabs: readonly TabOf[], key: string): string[] {
  const at = tabs.findIndex((t) => t.key === key);
  if (at < 0) return [];
  const others = new Set(othersOf(tabs, key));
  return tabs.slice(at + 1).filter((t) => others.has(t.key)).map((t) => t.key);
}

/** The row in its order: Home, the pinned tabs, the rest; each group as it was. The same array when it is in order. */
export function ordered<T extends TabOf>(tabs: readonly T[]): readonly T[] {
  const next = [...tabs.filter((t) => t.key === HOME), ...tabs.filter((t) => t.key !== HOME && t.pinned), ...tabs.filter((t) => t.key !== HOME && !t.pinned)];
  return next.every((t, i) => t === tabs[i]) ? tabs : next;
}

/** The row with `key` moved to stand before `before` (null: last). A tab stays in its own group: a pinned one among
 *  the pinned, another after them; Home does not move and nothing goes before it. The same array when nothing moves. */
export function movedTo<T extends TabOf>(tabs: readonly T[], key: string, before: string | null): readonly T[] {
  const tab = tabs.find((t) => t.key === key);
  if (!tab || key === HOME || before === key) return tabs;
  const rest = tabs.filter((t) => t.key !== key);
  const to = before === null ? -1 : rest.findIndex((t) => t.key === before);
  const next = to < 0 ? [...rest, tab] : [...rest.slice(0, to), tab, ...rest.slice(to)];
  const done = ordered(next);
  return done.every((t, i) => t === tabs[i]) ? tabs : done;
}

/** The tabs by last use after the front one changed from `was` to `now`: `now` first, then the ones before it. Only
 *  open tabs are kept. */
export function recentAfter(recent: readonly string[], tabs: readonly { key: string }[], was: string, now: string): string[] {
  const open = new Set(tabs.map((t) => t.key));
  return [...new Set([now, was, ...recent])].filter((k) => open.has(k));
}

/** The order Ctrl+Tab walks: the tab in front, then the others by last use, then the ones never in front, in the
 *  row's order. */
export function walkOrder(recent: readonly string[], tabs: readonly { key: string }[], active: string): string[] {
  const open = new Set(tabs.map((t) => t.key));
  return [...new Set([active, ...recent, ...tabs.map((t) => t.key)])].filter((k) => open.has(k));
}

/** The place `step` on from `at` in a walk of `count`, round its ends. */
export const stepIn = (count: number, at: number, step: number): number => (count <= 0 ? 0 : (((at + step) % count) + count) % count);

export interface DocumentOf {
  key: string;
  title: string;
  /** What else it is found by: its file or path, its client, its kind, its number in the client's list. */
  also: readonly string[];
}

/** The open documents a typed text finds: every word of it somewhere in the title or in what else the document is
 *  known by, whatever the capitals. Titles that begin with the text come first; the rest keep the row's order. No
 *  text finds them all. */
export function foundDocuments<D extends DocumentOf>(docs: readonly D[], text: string): D[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [...docs];
  const whole = words.join(" ");
  const hit = docs.filter((d) => {
    const hay = [d.title, ...d.also].join("\n").toLowerCase();
    return words.every((w) => hay.includes(w));
  });
  const first = (d: D) => (d.title.toLowerCase().startsWith(whole) ? 0 : d.title.toLowerCase().includes(whole) ? 1 : 2);
  return hit.map((d, i) => ({ d, i })).sort((a, b) => first(a.d) - first(b.d) || a.i - b.i).map((x) => x.d);
}

/** A closed tab that can be opened again: a table by its place in its client or its file, a file viewer or a page by
 *  its tab as it was. `archiveId`: the client it needs open (none: a file on the disk, or a page of the studio). */
export interface ClosedTab<T = unknown> {
  title: string;
  archiveId?: number;
  table?: { archiveId: number; entry: number } | { file: string };
  tab?: T;
}

export const MOST_CLOSED = 20;

/** The closed tabs with one more, newest first; one closed twice is kept once. */
export function withClosed<T>(closed: readonly ClosedTab<T>[], one: ClosedTab<T>): ClosedTab<T>[] {
  const same = (a: ClosedTab<T>) => a.title === one.title && a.archiveId === one.archiveId && JSON.stringify(a.table) === JSON.stringify(one.table);
  return [one, ...closed.filter((c) => !same(c))].slice(0, MOST_CLOSED);
}

/** The newest closed tab whose client is still open (`open`: the open clients' numbers), or null. */
export function reopenable<T>(closed: readonly ClosedTab<T>[], open: ReadonlySet<number>): ClosedTab<T> | null {
  return closed.find((c) => c.archiveId === undefined || open.has(c.archiveId)) ?? null;
}
