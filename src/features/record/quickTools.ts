// "Quick tools" of the row in the record view (Direction D v31's wheel: Q or a right click on the stage, eight ways
// around the row's name, 1 to 8). Each is a way this studio already has: nothing here is new but the wheel. Pure.

export type QuickId = "links" | "workshop" | "compare" | "editor" | "history" | "grid" | "find" | "review";
export interface QuickTool { id: QuickId; name: string; title: string; /** Why it cannot be used now; null: it can. */ off: string | null }

export const NO_OTHER_CLIENT = "No other client is open: open a second client to see this row beside the same row there";
const NO_LIST = "This row is not of a list of the table's own: its links are not followed from here";
/** As the table's own "Open model" says it (table/usePick.ts). */
export const NO_MODELS = "Open this table from its client to see its models";
/** As the command "Review all changes" says it (commandRules.ts `review.all`). */
export const NO_CHANGES = "Nothing is changed since the last save, and no change list holds anything";
const NO_EDITOR = "The rows of this list have no full editor";

/** The eight, from the top and clockwise, as the reference has them. `listed`: the row is of a list the table's links
 *  know; `others`: a second client is open; `models`, `changed`, `editor`: false when the table has no models to
 *  open, nothing waits for a review, or the list has no editor of a row (not said: it can). A tool that cannot be
 *  used keeps its place and its number and says why. The reference's "Quick look" is this studio's full editor of
 *  the row, and its "Table" the grid: each under the name it has here. */
export function quickTools(at: { listed: boolean; others: boolean; models?: boolean; changed?: boolean; editor?: boolean }): QuickTool[] {
  return [
    { id: "links", name: "Links", title: "What uses this row, what it uses and what a change to it reaches", off: at.listed ? null : NO_LIST },
    { id: "workshop", name: "Workshop", title: "Open what this row draws in the model editor (F6)", off: at.models === false ? NO_MODELS : null },
    { id: "compare", name: "Compare", title: "The row with this number in the other open clients, field by field", off: !at.listed ? NO_LIST : at.others ? null : NO_OTHER_CLIENT },
    { id: "editor", name: "Editor", title: "This row's full editor: every field with its tools", off: at.editor === false ? NO_EDITOR : null },
    { id: "history", name: "History", title: "History of this table: named snapshots", off: null },
    { id: "grid", name: "Grid", title: "Show this row in the table's grid, every column in its place", off: null },
    { id: "find", name: "Find field", title: "Find a property of this row (Ctrl+Shift+F)", off: null },
    { id: "review", name: "Review", title: "Review all changes, in every table and client", off: at.changed === false ? NO_CHANGES : null },
  ];
}

interface Keyed { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat?: boolean; isComposing?: boolean }
/** Q alone opens the wheel (and closes it): never with a modifier, never held down, never while text is composed. */
export const isQuickKey = (e: Keyed): boolean => e.key.toLowerCase() === "q" && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && !e.repeat && !e.isComposing;

/** What a key does in the open wheel: `close`, `run` the tool at a place, or `move` to one; `wait`: the wheel's key
 *  held down, taken and nothing done (the Q that opened it must not close it again, nor a held Enter run a tool);
 *  null: not the wheel's key. */
export function quickKey(e: Keyed, at: number, count: number): { kind: "close" } | { kind: "wait" } | { kind: "run" | "move"; at: number } | null {
  if (e.ctrlKey || e.metaKey || e.altKey) return null;
  const once = <T,>(does: T): T | { kind: "wait" } => (e.repeat ? { kind: "wait" } : does);
  if (e.key === "Escape" || e.key.toLowerCase() === "q") return once({ kind: "close" as const });
  if (e.key === "Enter" || e.key === " ") return once({ kind: "run" as const, at });
  if (/^[1-9]$/.test(e.key)) return Number(e.key) <= count ? once({ kind: "run" as const, at: Number(e.key) - 1 }) : null;
  const back = (e.key === "Tab" && e.shiftKey) || e.key === "ArrowLeft" || e.key === "ArrowUp";
  if (back || e.key === "Tab" || e.key === "ArrowRight" || e.key === "ArrowDown") return { kind: "move", at: (at + (back ? count - 1 : 1)) % count };
  if (e.key === "Home") return { kind: "move", at: 0 };
  if (e.key === "End") return { kind: "move", at: count - 1 };
  return null;
}

/** Where tool `i` of `count` stands from the wheel's middle, the first at the top and the rest clockwise. */
export const spoke = (i: number, count: number, radius: number): { x: number; y: number } => {
  const t = (i * 2 * Math.PI) / count;
  return { x: Math.round(Math.sin(t) * radius), y: -Math.round(Math.cos(t) * radius) };
};

/** The wheel's middle, kept whole inside the window: asked for at the pointer, it never leaves by an edge. */
export function wheelAt(x: number, y: number, size: number, win: { width: number; height: number }, edge = 10): { x: number; y: number } {
  const half = size / 2 + edge;
  const within = (v: number, most: number) => (most < 2 * half ? most / 2 : Math.min(most - half, Math.max(half, v)));
  return { x: Math.round(within(x, win.width)), y: Math.round(within(y, win.height)) };
}

/** A right press that stayed in its place asks for the wheel; one that moved is the stage's own drag. */
export const isStill = (from: { x: number; y: number }, to: { x: number; y: number }): boolean => Math.hypot(to.x - from.x, to.y - from.y) <= 4;
