// What the context menu's items do (useMenuActions), and the menu itself: where it opens, on what, with which items
// (useContextMenu). Both reuse the editor's own operations: nothing here changes a document directly.

import { createElement, useState, type Dispatch, type ReactNode, type RefObject, type SetStateAction } from "react";
import type { ColumnView, Identity, RowView, SortKey, TableInfo } from "../../lib/api";
import { ContextMenu } from "./ContextMenu";
import { DRILL, identityText } from "./common";
import { setHidden, setPinned, type ColumnLayout } from "./layout";
import { kindOf } from "../record/compareKinds.ts";
import { CLIENT_LINKS, menuFor, removeReason, type MenuAction, type MenuContext, type MenuTarget } from "./menu";
import { blockOf, contains, hasRow, select, selectRows, type Bounds, type Selection } from "./selection";

type At = { target: MenuTarget; position: number; col: number };

interface MenuActionsArgs {
  columns: ColumnView[];
  display: number[];
  bounds: Bounds;
  row: (i: number) => RowView | undefined;
  columnLayout: ColumnLayout;
  setColumnLayout: (l: ColumnLayout) => void;
  fit: (keys: string[]) => void;
  setSel: (s: Selection | null) => void;
  setSort: Dispatch<SetStateAction<SortKey[]>>;
  setAdding: (key: string | null) => void;
  startEdit: (position: number, col: number) => void;
  copy: () => void;
  cut: () => void;
  copyRecords: (json?: boolean) => void;
  pasteText: (text: string) => void;
  pasteRecordsText: (text: string, asNew: boolean) => void;
  clear: () => void;
  erase: () => void;
  insertRow: (duplicate: boolean, at?: number | null) => void;
  removeRows: () => void;
  /** `materials`: for the enchant material names at once. */
  openBatch: (materials: boolean) => void;
  /** The record panel, or null where there is none (embedded): Inspect is then not offered. */
  inspect: (() => void) | null;
  /** The record editor, or null where the list has none. */
  editRow: ((position: number, col?: number) => void) | null;
  /** F4: the picker for a column (usePick). */
  pick: (col: ColumnView) => void;
  /** F6: the item's model in the model viewer (usePick). */
  openModel: () => void;
  /** The dialog renaming the files of the row at this document index; null where none is. */
  rowFiles: ((index: number) => void) | null;
  /** The dialog that exports the row at this document index as a .glb, or replaces its files from one; null where none is. */
  glb: ((index: number, replace: boolean) => void) | null;
  /** The window on the drops of the row at this document index, in the old server's database; null where none is. */
  drops: ((index: number) => void) | null;
  /** The selected items beside each other (record/CompareItems.tsx). */
  compareItems: (category?: boolean) => void;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
}

function useMenuActions(a: MenuActionsArgs): (action: MenuAction, at: At) => void {
  return (action, { position, col }) => {
    const key = a.columns[a.display[col] ?? -1]?.key ?? "";
    const index = a.row(position)?.index ?? null; // the row's document index
    const fromClipboard = (use: (text: string) => void) =>
      void navigator.clipboard.readText().then(use, () => a.toast("warn", "The clipboard cannot be read from a menu here: press Ctrl+V"));
    switch (action) {
      case "edit": case "open": return a.startEdit(position, col); // a list cell opens (startEdit navigates)
      case "copy": return a.copy();
      case "cut": return a.cut();
      case "clear": return a.clear();
      case "paste": return fromClipboard(a.pasteText);
      case "pasteRecords": case "pasteNew": return fromClipboard((text) => a.pasteRecordsText(text, action === "pasteNew"));
      case "copyRecords": return a.copyRecords();
      case "copyRecordsJson": return a.copyRecords(true);
      case "insertAbove": return index === null ? undefined : a.insertRow(false, index);
      case "insertBelow": return index === null ? undefined : a.insertRow(false, index + 1);
      case "duplicate": return a.insertRow(true);
      case "deleteRows": return a.removeRows();
      case "erase": return a.erase();
      case "selectRow": return a.setSel(selectRows(position, position));
      case "sortAsc": case "sortDesc": return a.setSort([{ key, descending: action === "sortDesc" }]);
      case "clearSort": return a.setSort((s) => s.filter((k) => k.key !== key));
      case "filter": return a.setAdding(key);
      case "hide": return a.setColumnLayout(setHidden(a.columnLayout, a.columns.map((c) => c.key), key, true));
      case "pin": case "unpin": return a.setColumnLayout(setPinned(a.columnLayout, key, action === "pin"));
      case "fit": return a.fit([key]);
      case "fitAll": return a.fit(a.display.map((i) => a.columns[i]?.key ?? ""));
      case "batch": case "materials": return a.openBatch(action === "materials");
      case "compare": case "category": return a.compareItems(action === "category");
      case "inspect": return a.inspect?.();
      case "model": return a.openModel();
      case "rowFiles": return index === null ? undefined : a.rowFiles?.(index);
      case "glbExport": case "glbReplace": return index === null ? undefined : a.glb?.(index, action === "glbReplace");
      case "editor": return a.editRow?.(position, col < 0 ? undefined : col);
      case "dbDroppers": case "dbDrops": return index === null ? undefined : a.drops?.(index);
      case "pick": return a.columns[a.display[col] ?? -1] ? a.pick(a.columns[a.display[col] ?? -1]!) : undefined;
    }
  };
}

interface ContextMenuArgs extends MenuActionsArgs {
  info: TableInfo;
  /** The type of the list's rows. */
  typeName: string;
  identity: Identity | null;
  canGrow: boolean;
  canRemove: boolean;
  sel: Selection | null;
  rowCount: number; // selected rows
  sort: SortKey[];
  tiles: boolean;
  pickKind: (c: ColumnView | undefined) => "icon" | "ref" | null;
  /** The list has item models (usePick). */
  models: boolean;
  scrollRef: RefObject<HTMLDivElement | null>;
}

export type OnMenu = (e: React.SyntheticEvent, target: MenuTarget, position: number, col: number) => void;

/** `onMenu`: a right-click or the menu key on a cell, row number, header or tile; `openKey`: the menu of the selection. */
export function useContextMenu(a: ContextMenuArgs): { onMenu: OnMenu; openKey: () => void; layer: ReactNode } {
  const [menu, setMenu] = useState<(At & { x: number; y: number }) | null>(null);
  const run = useMenuActions(a);
  const { sel, bounds } = a;
  const focusGrid = () => a.scrollRef.current?.focus({ preventScroll: true });
  const close = () => (setMenu(null), focusGrid());

  const onMenu: OnMenu = (e, target, position, col) => {
    e.preventDefault();
    if (target === "cell") {
      const cell = { row: position, col };
      const inside = sel !== null && contains(sel, cell, bounds);
      const many = sel !== null && (sel.mode !== "cells" || sel.extra.length > 0 || blockOf(sel, bounds).rows * blockOf(sel, bounds).cols > 1);
      if (!inside) a.setSel(select(cell));
      else if (many) target = "range";
    } else if (target === "row" && !(sel && hasRow(sel, position, bounds))) a.setSel(selectRows(position, position));
    const m = e as React.MouseEvent;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const keyed = e.type !== "contextmenu" || (m.clientX === 0 && m.clientY === 0);
    setMenu({ target, position, col, x: keyed ? r.left + 8 : m.clientX, y: keyed ? r.bottom : m.clientY });
  };

  const openKey = () => {
    if (!sel) return;
    const { row, col } = sel.active;
    const target: MenuTarget = a.tiles || sel.mode === "rows" ? "row" : sel.mode === "cols" ? "column" : sel.mode === "all" || sel.extra.length > 0 || sel.anchor.row !== row || sel.anchor.col !== col ? "range" : "cell";
    const el = a.scrollRef.current?.querySelector(`[id$="-r${row}-c${col}"], [id$="-tile-${row}"]`) ?? a.scrollRef.current;
    const r = el?.getBoundingClientRect();
    setMenu({ target, position: row, col, x: (r?.left ?? 0) + 24, y: (r?.bottom ?? 0) - 4 });
  };

  let layer: ReactNode = null;
  if (menu) {
    const cell = a.row(menu.position)?.cells[a.display[menu.col] ?? -1];
    const key = a.columns[a.display[menu.col] ?? -1]?.key ?? "";
    const id = a.identity?.by ?? null;
    const ctx: MenuContext = {
      editable: a.info.editable,
      readOnlyReason: a.info.readOnlyReason ?? "This file is read-only",
      growable: a.canGrow,
      identity: id,
      identityReason: identityText(a.identity),
      cellEditable: cell?.editable ?? false,
      drill: cell ? DRILL.includes(cell.kind) : false,
      pinned: a.columnLayout.pinned.includes(key),
      sorted: a.sort.some((k) => k.key === key),
      canRemove: a.canRemove,
      removeReason: removeReason(a.canGrow, id, identityText(a.identity)),
      oneRow: a.rowCount === 1,
      record: a.inspect !== null,
      pick: a.pickKind(a.columns[a.display[menu.col] ?? -1]),
      model: a.models,
      editor: a.editRow !== null,
      items: a.typeName === "Item" ? a.rowCount : undefined,
      // Any other list with the record editor has records to lay beside each other.
      rows: a.typeName !== "Item" && a.editRow !== null ? a.rowCount : undefined,
      rowsNoun: kindOf(a.typeName).many,
      materials: a.typeName === "Item" && ["record20", "description"].every((k) => a.columns.some((c) => c.key === k)),
      links: a.drops ? CLIENT_LINKS[a.typeName] : undefined,
      rowFiles: a.rowFiles !== null,
      glb: a.glb !== null,
    };
    const { items, absent } = menuFor(menu.target, ctx);
    layer = createElement(ContextMenu<MenuAction>, { x: menu.x, y: menu.y, items, absent, onClose: close, onAction: (act) => (setMenu(null), run(act, menu), focusGrid()) });
  }
  return { onMenu, openKey, layer };
}
