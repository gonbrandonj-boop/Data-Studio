// Grid selection input: mouse (click, Shift, Ctrl, drag, row numbers) and keyboard. Grid keys act only when focus is
// on the grid's scroll container; undo/redo/save/find are global shortcuts (the embedded editor runs them too; App mounts one table tab at a time).

import { useEffect, useRef, type Dispatch, type RefObject, type SetStateAction } from "react";
import { gridKey } from "./keys";
import { pageRows } from "./layout";
import type { Editing } from "./common";
import { addRange, extend, move, select, selectAll, selectCols, selectRows, type Bounds, type Cell, type Selection } from "./selection";
import { useFront } from "../../components/paneFocus";
import { TILE_GAP, TILE_HEIGHT, tileEdge, tileMove } from "./tiles";

/** What is open over the grid and takes its keys. */
const OVER = "[role=dialog],[role=menu]";

interface SelectionArgs {
  sel: Selection | null;
  setSel: Dispatch<SetStateAction<Selection | null>>;
  editing: Editing | null;
  bounds: Bounds;
  isList: boolean;
  scrollRef: RefObject<HTMLDivElement | null>;
  rowHeight: number;
  scrollTo: (row: number, col: number) => void;
  /** Tiles per row in tile mode, null in the grid: selections are then whole rows and the keys move by tiles. */
  tiles: number | null;
  /** The height of one row of tiles with its gap, where it is not the tiles' own (the record view's list). */
  tileStep?: number | null;
  /** Switches to the grid on this row; in the record view, goes to its fields. */
  openRow: (position: number) => void;
  /** The record editor (useRecordEditor), where the list has one. */
  editRow: ((position: number) => void) | null;
  startEdit: (position: number, col: number, replaceWith?: string) => void;
  toggle: (position: number, col: number) => void;
  clear: () => void;
  /** Shift+F10 or the menu key: the menu of the selection, at its active cell. */
  openMenu: () => void;
  copy: () => void;
  cut: () => void;
  /** Ctrl+Shift+V: the paste event that follows adds records as new rows. */
  armPasteNew: () => void;
  /** F3 / Ctrl+G (Shift: backwards), also from the filter box. */
  filterBox: RefObject<HTMLInputElement | null>;
  global: { undo: () => void; redo: () => void; save: () => void; find: () => void; replace: () => void; shortcuts: () => void; back: () => void; findNext: (back: boolean) => void };
  /** Alt+Enter: the record panel of the active row; F6: its model; Ins, Del (whole rows) and Shift+Del (grid and tiles). */
  record: { inspect: () => void; pick: () => void; model: () => void; insert: () => void; deleteRows: () => void; erase: () => void };
}

export function useSelection(a: SelectionArgs) {
  const { setSel, isList } = a;
  const drag = useRef<"cells" | "rows" | null>(null);
  useEffect(() => {
    const up = () => (drag.current = null);
    window.addEventListener("mouseup", up);
    return () => window.removeEventListener("mouseup", up);
  }, []);
  const focusGrid = () => a.scrollRef.current?.focus({ preventScroll: true });
  const onCellDown = (e: React.MouseEvent, position: number, col: number) => {
    if (e.button !== 0) return;
    const cell: Cell = { row: position, col };
    drag.current = "cells";
    focusGrid();
    setSel((s) => (e.shiftKey && s ? extend(s, cell) : (e.ctrlKey || e.metaKey) && s ? addRange(s, cell) : select(cell)));
  };
  const onRowDown = (e: React.MouseEvent, position: number) => {
    if (e.button !== 0 || !isList) return;
    drag.current = "rows";
    focusGrid();
    setSel((s) => selectRows(e.shiftKey && s ? s.anchor.row : position, position));
  };
  // Not the whole event: the record view's list selects on the release of a press that was no drag (TileView.tsx).
  // `pressed` false: the button is up again by then, so no run of rows is being selected by the moves that follow.
  const onTileDown = (e: Pick<React.MouseEvent, "button" | "shiftKey" | "ctrlKey" | "metaKey">, position: number, pressed = true) => {
    if (e.button !== 0) return;
    drag.current = pressed ? "rows" : null;
    focusGrid();
    const ctrl = e.ctrlKey || e.metaKey;
    setSel((s) => (e.shiftKey && s ? selectRows(s.anchor.row, position) : ctrl && s ? { ...addRange(s, { row: position, col: 0 }), mode: "rows" } : selectRows(position, position)));
  };
  // Double-click on a tile: that row alone, in the record editor, or the record panel for a plain list of values.
  const onTileOpen = (position: number) => (setSel(selectRows(position, position)), a.editRow ? a.editRow(position) : a.record.inspect());
  // A drag that stays on the same cell returns the same state, so React skips the render.
  const onCellEnter = (position: number, col: number, buttons: number) => {
    if (!drag.current) return;
    if ((buttons & 1) === 0) {
      drag.current = null; // the button was released outside the window: the drag is over
      return;
    }
    const to = { row: position, col: drag.current === "rows" ? 0 : col };
    setSel((s) => (s && (s.active.row !== to.row || s.active.col !== to.col) ? extend(s, to) : s));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const { sel, bounds, editing, scrollRef } = a;
    if (editing) return;
    const target = e.target as HTMLElement | null;
    const inFilter = !!target && target === a.filterBox.current; // the filter box keeps every key but find next and F1
    const f1 = e.key === "F1" && !!target && (inFilter || target.tagName === "SELECT"); // F1 also works from the filter box and the toolbar drop-downs
    if (!inFilter && !f1 && target && (target.tagName === "INPUT" || target.tagName === "SELECT" || target.tagName === "TEXTAREA")) return;
    if (document.querySelector(OVER)) return;
    const act = gridKey(e);
    if (!act || (inFilter && act.type !== "findNext" && act.type !== "shortcuts")) return;
    if (act.type === "findNext") {
      e.preventDefault();
      return a.global.findNext(act.back);
    }
    if (act.type === "undo" || act.type === "redo" || act.type === "save" || act.type === "find" || act.type === "replace" || act.type === "shortcuts" || act.type === "back") {
      e.preventDefault();
      a.global[act.type]();
      return;
    }
    // Everything else belongs to the grid, and only while the grid itself has focus (not a toolbar or sort button).
    if (!target || target !== scrollRef.current) return;
    if (act.type === "inspect") {
      e.preventDefault();
      return a.record.inspect();
    }
    if (act.type === "model") {
      e.preventDefault();
      return a.record.model();
    }
    if (act.type === "pick") {
      e.preventDefault();
      return a.record.pick();
    }
    if (act.type === "pasteNew") return a.armPasteNew(); // no preventDefault: the browser must still fire the paste
    if (act.type === "insert") {
      e.preventDefault();
      return a.record.insert();
    }
    const go = (next: Selection) => {
      e.preventDefault();
      setSel(next);
      if (!a.tiles) a.scrollTo(next.active.row, next.active.col); // the tile view scrolls to its active tile itself
    };
    if (bounds.rows === 0 || bounds.cols === 0) return;
    // Nothing selected yet: a navigation key lands on the first cell.
    if (!sel) {
      if (act.type === "move" || act.type === "page" || act.type === "edge") return go(a.tiles ? selectRows(0, 0) : select({ row: 0, col: 0 }));
      // Copy, cut and clear with nothing selected say so (oneBlockProblem) instead of doing nothing.
      if (act.type === "copy" || act.type === "cut" || act.type === "clear" || act.type === "delete" || act.type === "erase") {
        e.preventDefault();
        return act.type === "copy" ? a.copy() : act.type === "cut" ? a.cut() : act.type === "erase" ? a.record.erase() : a.clear();
      }
      return;
    }
    if (a.tiles) {
      const per = a.tiles, at = sel.active.row, n = bounds.rows;
      const to = (i: number, grow: boolean) => go(selectRows(grow ? sel.anchor.row : i, i));
      switch (act.type) {
        case "move": {
          const i = tileMove(at, act.dRow, act.dCol, per, n);
          return e.key === "Tab" && i === at ? undefined : to(i, act.grow); // Tab past the ends leaves the grid
        }
        case "page":
          return to(tileMove(at, act.dir * pageRows(scrollRef.current?.clientHeight ?? 0, a.tileStep ?? TILE_HEIGHT + TILE_GAP), 0, per, n), act.grow);
        case "edge":
          // In one column (the record view's list) a row of tiles is one row: Home and End go to the list's ends.
          return to(tileEdge(at, (act.row ?? act.col) as "first" | "last", act.row === null && per > 1, per, n), act.grow);
        case "edit": // Enter or F2 opens the grid on this row; typed text does nothing
          if (act.replaceWith !== undefined) return;
          e.preventDefault();
          return a.openRow(at);
        case "selectRow":
          return to(at, false);
        case "delete":
          e.preventDefault();
          return a.record.deleteRows();
        case "erase":
          e.preventDefault();
          return a.record.erase();
        case "menu":
          e.preventDefault();
          return a.openMenu();
        case "toggle":
        case "selectCol":
          return;
      }
    }
    switch (act.type) {
      case "edit":
        e.preventDefault();
        return a.startEdit(sel.active.row, sel.active.col, act.replaceWith);
      case "toggle":
        e.preventDefault();
        return a.toggle(sel.active.row, sel.active.col);
      case "clear":
        e.preventDefault();
        return a.clear();
      case "delete":
        e.preventDefault();
        return sel.mode === "rows" ? a.record.deleteRows() : a.clear();
      case "erase":
        e.preventDefault();
        return a.record.erase();
      case "menu":
        e.preventDefault();
        return a.openMenu();
      case "copy":
      case "cut":
        e.preventDefault();
        return act.type === "copy" ? a.copy() : a.cut();
      case "move": {
        const next = move(sel, act.dRow, act.dCol, bounds, act.grow);
        // Tab or Shift+Tab with no cell left in that direction (the last or first column: it does not wrap to the next
        // row) is left to the browser, which moves focus to the next control instead of trapping it.
        if (e.key === "Tab" && next.active.row === sel.active.row && next.active.col === sel.active.col) return;
        return go(next);
      }
      case "page": {
        const rows = pageRows(scrollRef.current?.clientHeight ?? a.rowHeight * 10, a.rowHeight);
        return go(move(sel, act.dir * rows, 0, bounds, act.grow));
      }
      case "edge": {
        const pick = (at: "first" | "last" | null, cur: number, n: number) => (at === "first" ? 0 : at === "last" ? n - 1 : cur);
        const to = { row: pick(act.row, sel.active.row, bounds.rows), col: pick(act.col, sel.active.col, bounds.cols) };
        return go(act.grow ? extend(sel, to) : select(to));
      }
      case "selectAll":
        return isList ? go(selectAll()) : undefined;
      case "selectRow":
        return isList ? go(selectRows(sel.active.row, sel.active.row)) : undefined;
      case "selectCol":
        return isList ? go(selectCols(sel.active.col, sel.active.col)) : undefined;
    }
  };
  // The mouse's back button, but never out of a value that is being typed: the press says whether one is, as it can end
  // the typing before the button comes up.
  const backPressed = useRef(false);
  const onMouseBack = (e: MouseEvent) => {
    if (e.button !== 3) return;
    e.preventDefault();
    if (e.type === "mousedown") {
      const at = document.activeElement;
      const typing = at !== a.filterBox.current && (at?.tagName === "INPUT" || at?.tagName === "TEXTAREA");
      backPressed.current = !a.editing && !typing && !document.querySelector(OVER);
    } else if (backPressed.current) {
      backPressed.current = false;
      a.global.back();
    }
  };
  const front = useFront();
  const handlers = useRef({ onKeyDown, onMouseBack });
  handlers.current = { onKeyDown, onMouseBack };
  useEffect(() => {
    // With two areas another editor is on screen too: only the tab in front takes the window's keys.
    const key = (e: KeyboardEvent) => front() && handlers.current.onKeyDown(e);
    const mouse = (e: MouseEvent) => front() && handlers.current.onMouseBack(e);
    window.addEventListener("keydown", key);
    window.addEventListener("mousedown", mouse, true);
    window.addEventListener("mouseup", mouse);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("mousedown", mouse, true);
      window.removeEventListener("mouseup", mouse);
    };
  }, []);

  return { onCellDown, onRowDown, onCellEnter, onTileDown, onTileOpen, onTileEnter: (position: number, buttons: number) => onCellEnter(position, 0, buttons) };
}
