// The stage's surface menu (Direction D v31's "Spot17", `viewport17.jsx:27-69`, `view.jsx:68-99`): what it offers
// for a place of the model, or for the view when the place is beside the model, and where it stands. Pure.

export type SurfaceId = "lens" | "probe" | "ruler" | "isolate" | "sides" | "light" | "tools" | "all" | "frame" | "views";

/** One line of the menu. `key`: the letter that runs it while the menu has the keyboard. `rule`: a line is drawn
 *  over it. */
export interface SurfaceEntry { id: SurfaceId; name: string; key?: string; rule?: boolean }

/** The lines, in the reference's order. `hit`: the place is on the model. `parts`: how many parts the model has, and
 *  `hidden` how many of them are out of sight. `views`: the model has a list of saved views. */
export function surfaceEntries(s: { hit: boolean; parts: number; hidden: number; views: boolean }): SurfaceEntry[] {
  const lines: SurfaceEntry[] = [];
  if (s.hit) {
    lines.push({ id: "lens", name: "Magnify here", key: "Z" }, { id: "probe", name: "Inspect surface", key: "P" }, { id: "ruler", name: "Measure from here", key: "M" });
    // A model of one part has nothing to leave out; with all others hidden already the part stands alone.
    if (s.parts > 1 && s.hidden < s.parts - 1) lines.push({ id: "isolate", name: "Isolate part", key: "I" });
  } else {
    lines.push({ id: "sides", name: "Camera views" }, { id: "light", name: "Lighting controls" }, { id: "tools", name: "Inspection tools" });
  }
  if (s.hidden > 0) lines.push({ id: "all", name: "Show all parts" });
  lines.push({ id: "frame", name: "Frame model", key: "F", rule: true });
  if (s.views) lines.push({ id: "views", name: "Camera bookmarks", key: "B" });
  return lines;
}

/** The line a letter runs; null: none. */
export const entryOf = (lines: readonly SurfaceEntry[], key: string): SurfaceEntry | null => (key.length === 1 ? (lines.find((l) => l.key === key.toUpperCase()) ?? null) : null);

/** The line the keyboard goes to from line `at`: the arrows and Tab go round, Home and End to the ends. */
export function entryStep(at: number, count: number, key: string, shift: boolean): number | null {
  if (count <= 0) return null;
  if (key === "ArrowDown" || (key === "Tab" && !shift)) return (at + 1) % count;
  if (key === "ArrowUp" || (key === "Tab" && shift)) return (at - 1 + count) % count;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  return null;
}

export const MENU_WIDE = 244;
const EDGE = 8, ASIDE = 17, ABOVE = 40;
/** How wide the menu is on a stage `w` wide. */
export const menuWide = (w: number): number => Math.max(0, Math.min(MENU_WIDE, w - EDGE * 2));
/** Where the menu stands for a place of the stage: right of it and a little above, left of it where the right has
 *  no room, and always inside the stage. */
export function menuAt(x: number, y: number, w: number, h: number, wide: number, high: number): { left: number; top: number } {
  const right = x + ASIDE;
  const left = right + wide > w - EDGE ? x - wide - ASIDE : right;
  return { left: Math.max(EDGE, Math.min(left, w - wide - EDGE)), top: Math.max(EDGE, Math.min(y - ABOVE, h - high - EDGE)) };
}

/** The keyboard's way to the menu: Shift with F10, or the menu key. */
export const isMenuKey = (e: { key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean; repeat?: boolean }): boolean =>
  !e.ctrlKey && !e.metaKey && !e.altKey && !e.repeat && (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey));

/** What the menu is called. */
export const menuSays = (part: string | null): string => (part ? `${part} actions` : "View actions");
/** A right press that moved this far (pixels) slid the picture: it asks for no menu. */
export const STILL = 3;
