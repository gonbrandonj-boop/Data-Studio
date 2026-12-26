// What a context menu offers. Pure: imports types only. Actions that identity or the table's state forbid are not
// offered as disabled items: they are listed in `absent`, each once, with the first reason that applies.

import type { Identity } from "../../lib/api";

export type MenuTarget = "cell" | "row" | "column" | "range";
export type MenuAction =
  | "edit" | "pick" | "open" | "copy" | "cut" | "paste" | "clear" | "copyRecords" | "copyRecordsJson" | "pasteRecords" | "pasteNew" | "insertAbove" | "insertBelow" | "duplicate"
  | "deleteRows" | "erase" | "selectRow" | "sortAsc" | "sortDesc" | "clearSort" | "filter" | "hide" | "pin" | "unpin" | "fit"
  | "fitAll" | "batch" | "inspect" | "model" | "editor" | "compare" | "category" | "materials" | "dbDroppers" | "dbDrops" | "rowFiles" | "glbExport" | "glbReplace" | "uses" | "clone" | "keepTemplate" | "putTemplate" | "star" | "pair" | "values";
export type MenuItem = { action: MenuAction; label: string; shortcut?: string };
export type MenuContext = {
  editable: boolean;
  readOnlyReason: string;
  growable: boolean;
  identity: Identity["by"] | null;
  identityReason: string | null;
  cellEditable: boolean;
  drill: boolean;
  pinned: boolean;
  sorted: boolean;
  canRemove: boolean;
  removeReason: string;
  oneRow: boolean;
  /** The record panel exists here (not in the map inspector's embedded table): Inspect is offered. */
  record: boolean;
  /** What F4 picks in the clicked column: an icon, a referenced row, or nothing. */
  pick: "icon" | "ref" | null;
  /** The list is the items, monsters or NPCs: Open model is offered; rows without a model answer with the reason. */
  model: boolean;
  /** The list's rows have a model the stage draws: "Compare models" and "Compare values" are offered, this row beside
   *  another. */
  pair?: boolean;
  /** The list has the record editor: Open editor is offered, on a range only when it is in one row. */
  editor?: boolean;
  /** The list is items: how many rows are selected, to compare them or put them in a category. */
  items?: number;
  /** The list is records that are not items: how many rows are selected, to compare them, and what they are ("monsters"). */
  rows?: number;
  rowsNoun?: string;
  /** The items have an enchant material and a description. */
  materials?: boolean;
  /** What the row has in the old server's database (`CLIENT_LINKS`). */
  links?: MenuAction[];
  /** A client's .MLT or .ITM, whose rows' files are renamed with them. */
  rowFiles?: boolean;
  /** A row of a client's own model lists: to a .glb and back. */
  glb?: boolean;
  /** A client's list: what names the row from the client's other tables, and what it names. */
  uses?: boolean;
  /** The list is a table's own (not one inside a row): its rows can be pinned (lib/pins.ts). */
  star?: boolean;
  /** The list has a "Create new" form (items, skills, monsters): a row is cloned through it, and kept as a template for it. */
  create?: boolean;
  /** The list is items: a kept template can be written over a row, which keeps its type and id. */
  putTemplate?: boolean;
};
/** What a client's row has in the old server's database. */
export const CLIENT_LINKS: Record<string, MenuAction[]> = { Item: ["dbDroppers"], Monster: ["dbDrops"] };
const LINKS: MenuAction[] = ["dbDroppers", "dbDrops"];

const LABELS: Record<MenuAction, [string, string?]> = {
  edit: ["Edit", "F2"], pick: ["Pick…", "F4"], open: ["Open"], copy: ["Copy", "Ctrl+C"], cut: ["Cut", "Ctrl+X"], paste: ["Paste", "Ctrl+V"],
  clear: ["Clear", "Backspace"], copyRecords: ["Copy records"], copyRecordsJson: ["Copy records as JSON"], pasteRecords: ["Paste records over"], pasteNew: ["Paste as new rows", "Ctrl+Shift+V"], insertAbove: ["Insert above"], insertBelow: ["Insert below", "Insert"],
  duplicate: ["Duplicate row"], clone: ["Clone…"], keepTemplate: ["Keep as a template…"], putTemplate: ["Put a template here…"], deleteRows: ["Delete rows", "Delete"], erase: ["Erase rows", "Shift+Delete"], selectRow: ["Select row", "Shift+Space"],
  sortAsc: ["Sort ascending"], sortDesc: ["Sort descending"], clearSort: ["Clear sort"], filter: ["Filter…"],
  hide: ["Hide column"], pin: ["Pin column"], unpin: ["Unpin column"], fit: ["Fit to content"],
  fitAll: ["Fit all columns"], batch: ["Batch edit…"], inspect: ["Inspect", "Alt+Enter"], model: ["Open model", "F6"], pair: ["Compare models", "C"], values: ["Compare values", "Shift+V"], editor: ["Open editor", "Double-click"],
  compare: ["Compare items…"], category: ["Add to category…"], materials: ["Enchant material names in descriptions…"], dbDroppers: ["Monsters that drop it…"], dbDrops: ["Drops…"], rowFiles: ["Rename the row's files…"], uses: ["What uses it…"], star: ["Pin or unpin this row"], glbExport: ["Export as a model file…"], glbReplace: ["Replace from a model file…"],
};

const ORDER: Record<MenuTarget, MenuAction[]> = {
  cell: ["editor", "edit", "pick", "copy", "cut", "paste", "clear", "copyRecords", "copyRecordsJson", "clone", "keepTemplate", "putTemplate", "compare", "materials", "category", "inspect", "uses", "star", "model", "pair", "values", "rowFiles", "glbExport", "glbReplace", ...LINKS],
  row: ["editor", "selectRow", "copyRecords", "copyRecordsJson", "pasteRecords", "pasteNew", "insertAbove", "insertBelow", "duplicate", "clone", "keepTemplate", "putTemplate", "deleteRows", "erase", "compare", "materials", "category", "inspect", "uses", "star", "model", "pair", "values", "rowFiles", "glbExport", "glbReplace", ...LINKS],
  column: ["sortAsc", "sortDesc", "clearSort", "filter", "hide", "pin", "fit", "fitAll"],
  range: ["editor", "copy", "cut", "paste", "clear", "copyRecords", "copyRecordsJson", "compare", "materials", "category", "batch", "deleteRows", "erase"],
};

/** What kind of thing each action is: the menu draws a line where the kind changes, in the order the actions stand.
 *  1 open and look, 2 select and clipboard, 3 rows, 4 many rows at once, 5 the row's files and the server, 6 a
 *  column's order, 7 a column's place and width. */
const GROUP_OF: Record<MenuAction, number> = {
  editor: 1, edit: 1, open: 1, pick: 1, inspect: 1, uses: 1, star: 1, model: 1, pair: 1, values: 1,
  selectRow: 2, copy: 2, cut: 2, paste: 2, clear: 2, copyRecords: 2, copyRecordsJson: 2, pasteRecords: 2, pasteNew: 2,
  insertAbove: 3, insertBelow: 3, duplicate: 3, clone: 3, keepTemplate: 3, putTemplate: 3, deleteRows: 3, erase: 3,
  batch: 4, compare: 4, materials: 4, category: 4,
  rowFiles: 5, glbExport: 5, glbReplace: 5, dbDroppers: 5, dbDrops: 5,
  sortAsc: 6, sortDesc: 6, clearSort: 6, filter: 6,
  hide: 7, pin: 7, unpin: 7, fit: 7, fitAll: 7,
};
export const groupOf = (action: MenuAction): number => GROUP_OF[action];

/** An item table whose rows have an enchant material (record20, item.ts) and a description: the material's name can be
 *  put at the end of the text. One rule for the row's menu and for the record panel's Description. */
export const namesMaterials = (typeName: string, columns: readonly { key: string }[]): boolean =>
  typeName === "Item" && ["record20", "description"].every((k) => columns.some((c) => c.key === k));

/** The most columns Compare items has (compareRows.ts, its own chunk): the one the others are compared with, and six
 *  others. */
export const MOST_COMPARED = 7;
/** What is said when one more is asked for. */
export const MOST_COMPARED_SAID = `${MOST_COMPARED} items at most: the one the others are compared with, and ${MOST_COMPARED - 1} others`;
/** The most single items of a category (own_names.rs `MAX_ITEMS`). */
const MOST_KEPT = 2000;
const FIXED = "This list has a fixed length";

/** The reason when the list's rows never change. */
const lockedReason = (c: Pick<MenuContext, "identity" | "identityReason">) => (c.identity === "locked" || c.identity === "shownOnly" ? (c.identityReason ?? "") : null);

/** Why rows cannot be added here (read-only, locked identity, fixed length), or null: shared by the menus and Ins. */
export function growReason(c: Pick<MenuContext, "editable" | "readOnlyReason" | "identity" | "identityReason" | "growable">): string | null {
  return (c.editable ? null : c.readOnlyReason) ?? lockedReason(c) ?? (c.growable ? null : FIXED);
}

/** Why `a` is not available, or null when it is. */
function whyNot(a: MenuAction, c: MenuContext): string | null {
  const ro = c.editable ? null : c.readOnlyReason;
  const locked = lockedReason(c);
  const byPosition = c.identity === "position" || c.identity === "idIsPosition" ? (c.identityReason ?? "") : null;
  switch (a) {
    case "edit":
      return ro ?? (c.cellEditable ? null : "This column cannot be edited here");
    case "pick":
      return ro ?? (c.cellEditable || c.drill ? null : "This column cannot be edited here"); // a skill group's levels cell answers "open the levels"
    case "cut": case "paste": case "pasteRecords": case "clear": case "batch": case "materials": case "erase": case "rowFiles": case "glbReplace":
      return ro;
    case "compare": {
      const rows = (c.items ?? c.rows)!;
      const most = c.items === undefined ? MOST_COMPARED_SAID.replace("items", c.rowsNoun ?? "rows") : MOST_COMPARED_SAID;
      return rows < 2 ? "Select two or more rows first" : rows > MOST_COMPARED ? `${most}. Select fewer rows` : null;
    }
    case "category":
      return c.items! > MOST_KEPT ? `${MOST_KEPT} items at most: put whole types in the category instead` : null;
    case "pasteNew":
      return growReason(c);
    case "insertAbove": case "insertBelow":
      return ro ?? locked ?? byPosition ?? (c.growable ? null : FIXED);
    case "duplicate":
      return growReason(c) ?? (c.oneRow ? null : "Duplicate needs one selected row");
    // The Clone window says itself where the copy can go: in a full item type, over a row of the type the user picks.
    case "clone":
      return ro ?? (c.oneRow ? null : "Clone needs one selected row");
    case "keepTemplate":
      return c.oneRow ? null : "A template is kept of one selected row";
    case "putTemplate":
      return ro ?? (c.oneRow ? null : "A template is written over one selected row");
    case "deleteRows":
      return ro ?? locked ?? (c.canRemove ? null : c.removeReason);
    default:
      return null;
  }
}

export function menuFor(target: MenuTarget, c: MenuContext): { items: MenuItem[]; absent: { label: string; reason: string }[] } {
  const items: MenuItem[] = [];
  const absent: { label: string; reason: string }[] = [];
  for (let action of ORDER[target]) {
    if (LINKS.includes(action) && !c.links?.includes(action)) continue;
    if ((action === "clearSort" && !c.sorted) || (action === "inspect" && !c.record) || (action === "uses" && !(c.uses && c.oneRow)) || (action === "star" && !(c.star && c.oneRow)) || ((action === "clone" || action === "keepTemplate") && !c.create) || (action === "putTemplate" && !c.putTemplate) || (action === "model" && !c.model) || ((action === "pair" || action === "values") && !c.pair) || (action === "compare" && c.items === undefined && c.rows === undefined) || (action === "category" && c.items === undefined) || (action === "materials" && !c.materials) || (action === "rowFiles" && !(c.rowFiles && c.oneRow)) || (action.startsWith("glb") && !(c.glb && c.oneRow)) || (action === "editor" && !(c.editor && (target !== "range" || c.oneRow))) || (action === "pick" && c.pick === null)) continue;
    if (action === "edit" && c.drill) action = "open"; // opening a list cell is not an edit
    if (action === "pin" && c.pinned) action = "unpin";
    const [label, shortcut] = action === "pick" ? [c.pick === "ref" ? "Pick by name…" : "Pick icon…", "F4"] : action === "compare" && c.items === undefined ? [`Compare ${c.rowsNoun ?? "rows"}…`] : LABELS[action];
    const reason = whyNot(action, c);
    if (reason === null) items.push(shortcut ? { action, label, shortcut } : { action, label });
    else absent.push({ label, reason });
  }
  return { items, absent };
}

/** Why selected rows cannot be removed (fixed length, rows not at the end, or not whole rows): the menu's and Del's one text. */
export function removeReason(growable: boolean, identity: Identity["by"] | null, identityReason: string | null): string {
  return !growable ? FIXED : identity === "position" || identity === "idIsPosition" ? (identityReason ?? "") : "Select rows, not columns";
}
