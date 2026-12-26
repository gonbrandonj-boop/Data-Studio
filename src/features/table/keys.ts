// Keyboard mapping for the grid and the cell editor. Pure: no imports, no React.
// Paste is not mapped here: it arrives as the DOM paste event (Ctrl+Shift+V only marks it as "new rows").

export type KeyLike = { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean };

export type GridAction =
  | { type: "move"; dRow: number; dCol: number; grow: boolean }
  | { type: "page"; dir: 1 | -1; grow: boolean }
  | { type: "edge"; row: "first" | "last" | null; col: "first" | "last" | null; grow: boolean }
  | { type: "edit"; replaceWith?: string }
  | { type: "toggle" }
  | { type: "menu" }
  | { type: "pick" }
  | { type: "model" }
  | { type: "shortcuts" }
  | { type: "findNext"; back: boolean }
  | { type: "clear" | "insert" | "delete" | "erase" | "copy" | "cut" | "undo" | "redo" | "save" | "find" | "replace" | "selectAll" | "selectRow" | "selectCol" | "inspect" | "pasteNew" | "back" };

type EditorAction = { type: "commit"; dRow: number; dCol: number } | { type: "cancel" } | { type: "newline" };

const ARROWS: Record<string, [number, number]> = {
  ArrowUp: [-1, 0],
  ArrowDown: [1, 0],
  ArrowLeft: [0, -1],
  ArrowRight: [0, 1],
};

export function gridKey(e: KeyLike): GridAction | null {
  // Windows reports AltGr as ctrl+alt: a one-character key is typed text, unless the Ctrl branch maps it.
  // shortcut: the list mirrors the Ctrl branch below, keep them in step.
  if (e.ctrlKey && e.altKey && e.key.length === 1 && !"acxyzsfgh ".includes(e.key.toLowerCase())) {
    return { type: "edit", replaceWith: e.key };
  }
  const mod = e.ctrlKey || e.metaKey;
  if (mod) {
    const key = e.key.toLowerCase();
    if (key === "a") return { type: "selectAll" };
    if (key === "c") return { type: "copy" };
    if (key === "x") return { type: "cut" };
    if (key === "v" && e.shiftKey) return { type: "pasteNew" }; // the paste event itself still follows
    if (key === "z") return { type: e.shiftKey ? "redo" : "undo" };
    if (key === "y") return { type: "redo" };
    if (key === "s") return e.shiftKey ? null : { type: "save" }; // with Shift: Save all (components/SaveAll)
    if (key === "f") return e.shiftKey ? null : { type: "find" }; // with Shift: Properties' field search (RecordPanel)
    if (key === "h") return { type: "replace" };
    if (key === "g") return { type: "findNext", back: e.shiftKey };
    if (key === " ") return { type: "selectCol" };
    if (e.key === "Home") return { type: "edge", row: "first", col: "first", grow: e.shiftKey };
    if (e.key === "End") return { type: "edge", row: "last", col: "last", grow: e.shiftKey };
    if (Object.hasOwn(ARROWS, e.key)) {
      const [dRow, dCol] = ARROWS[e.key] as [number, number];
      const end = (d: number) => (d < 0 ? "first" : d > 0 ? "last" : null);
      return { type: "edge", row: end(dRow), col: end(dCol), grow: e.shiftKey };
    }
    return null;
  }
  if (e.altKey) {
    if (e.key === "Enter") return { type: "inspect" };
    if (e.key === "ArrowDown") return { type: "pick" };
    // Direction D v31's "record actions": the menu of the row in front, which holds every action the row has.
    if (e.key === "." && !e.shiftKey) return { type: "menu" };
    return e.key === "ArrowLeft" ? { type: "back" } : null;
  }
  if (e.key === " ") return e.shiftKey ? { type: "selectRow" } : { type: "toggle" };
  if (e.key === "Enter" && !e.shiftKey) return { type: "edit" };
  if (e.key === "F2") return { type: "edit" };
  if (e.key === "F1") return { type: "shortcuts" };
  if (e.key === "F4") return { type: "pick" };
  if (e.key === "F6") return { type: "model" }; // the item's model; the command says why when a row has none
  if (e.key === "F3") return { type: "findNext", back: e.shiftKey };
  if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) return { type: "menu" };
  if (Object.hasOwn(ARROWS, e.key)) {
    const [dRow, dCol] = ARROWS[e.key] as [number, number];
    return { type: "move", dRow, dCol, grow: e.shiftKey };
  }
  if (e.key === "Tab") return { type: "move", dRow: 0, dCol: e.shiftKey ? -1 : 1, grow: false };
  if (e.key === "Delete") return { type: e.shiftKey ? "erase" : "delete" };
  if (e.key === "Backspace") return { type: "clear" };
  if (e.key === "Insert") return { type: "insert" };
  if (e.key === "PageDown") return { type: "page", dir: 1, grow: e.shiftKey };
  if (e.key === "PageUp") return { type: "page", dir: -1, grow: e.shiftKey };
  if (e.key === "Home") return { type: "edge", row: null, col: "first", grow: e.shiftKey };
  if (e.key === "End") return { type: "edge", row: null, col: "last", grow: e.shiftKey };
  if (e.key.length === 1) return { type: "edit", replaceWith: e.key };
  return null;
}

export function editorKey(e: KeyLike, multiline: boolean): EditorAction | null {
  if (e.key === "Enter") {
    if (e.shiftKey && multiline) return { type: "newline" };
    return { type: "commit", dRow: e.shiftKey ? -1 : 1, dCol: 0 };
  }
  if (e.key === "Tab") return { type: "commit", dRow: 0, dCol: e.shiftKey ? -1 : 1 };
  if (e.key === "Escape") return { type: "cancel" };
  return null;
}
