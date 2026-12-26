// The list the shortcuts panel shows. A data table, checked against gridKey and editorKey by tests/ui/shortcuts.test.ts:
// an entry with `press` (and `also`) must map to its `action`, and every key combination gridKey or editorKey
// maps must have an entry. Keys handled in components (menus, pickers, the record panel, paste, tile view) have no
// `press`: they are kept by hand, from reading the handlers. Each text says what the code does today.
import type { KeyLike } from "./keys.ts";

export type Shortcut = {
  keys: string;
  does: string;
  group: "Move" | "Select" | "Edit" | "Rows" | "Copy and paste" | "Find" | "Panels and pickers" | "Menus and dialogs" | "Record editor" | "Tile view" | "Save and history";
  /** A key the test feeds to `gridKey` (or `editorKey` with `editor`); `also` are the other keys of the label. */
  press?: KeyLike;
  also?: KeyLike[];
  action?: string;
  editor?: { multiline: boolean };
};

/** "Ctrl+Shift+End" -> the KeyLike a browser would send (the key name last; "Space" is " "). */
export function p(spec: string): KeyLike {
  const parts = spec.split("+");
  const key = parts.pop() as string;
  return { key: key === "Space" ? " " : key, ctrlKey: parts.includes("Ctrl"), metaKey: false, shiftKey: parts.includes("Shift"), altKey: parts.includes("Alt") };
}
const keys = (...specs: string[]) => ({ press: p(specs[0] as string), also: specs.slice(1).map(p) });
const NOT_INSPECTOR = " Not in the map inspector.";

export const SHORTCUTS: Shortcut[] = [
  { group: "Move", keys: "Arrow keys", does: "Move the active cell", ...keys("ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight"), action: "move" },
  { group: "Move", keys: "Tab, Shift+Tab", does: "Next or previous cell; in the last or first column the focus leaves the grid", ...keys("Tab", "Shift+Tab"), action: "move" },
  { group: "Move", keys: "Ctrl+Arrow keys", does: "Jump to the first or last row or column", ...keys("Ctrl+ArrowDown", "Ctrl+ArrowUp", "Ctrl+ArrowLeft", "Ctrl+ArrowRight"), action: "edge" },
  { group: "Move", keys: "Home, End", does: "First or last column of the row", ...keys("Home", "End"), action: "edge" },
  { group: "Move", keys: "Ctrl+Home, Ctrl+End", does: "First or last cell of the list", ...keys("Ctrl+End", "Ctrl+Home"), action: "edge" },
  { group: "Move", keys: "PageUp, PageDown", does: "Move up or down by a screenful of rows", ...keys("PageDown", "PageUp"), action: "page" },
  { group: "Move", keys: "Alt+Left", does: "Back from a list or record inside a row to the list it is in (also the mouse's back button and the Back button)", ...keys("Alt+ArrowLeft"), action: "back" },
  { group: "Select", keys: "Shift+Arrow keys", does: "Extend the selection from where it started",
    ...keys("Shift+ArrowDown", "Shift+ArrowUp", "Shift+ArrowLeft", "Shift+ArrowRight"), action: "move" },
  { group: "Select", keys: "Shift+Home, Shift+End", does: "Extend the selection to the first or last column", ...keys("Shift+Home", "Shift+End"), action: "edge" },
  { group: "Select", keys: "Shift+PageUp, Shift+PageDown", does: "Extend the selection by a screenful", ...keys("Shift+PageUp", "Shift+PageDown"), action: "page" },
  { group: "Select", keys: "Ctrl+Shift+Arrow keys, Ctrl+Shift+Home, Ctrl+Shift+End", does: "Extend the selection to the edge",
    ...keys("Ctrl+Shift+End", "Ctrl+Shift+Home", "Ctrl+Shift+ArrowDown", "Ctrl+Shift+ArrowUp", "Ctrl+Shift+ArrowLeft", "Ctrl+Shift+ArrowRight"), action: "edge" },
  { group: "Select", keys: "Shift+Space", does: "Select the whole row (lists only)", ...keys("Shift+Space"), action: "selectRow" },
  { group: "Select", keys: "Ctrl+Space", does: "Select the whole column (lists only)", ...keys("Ctrl+Space"), action: "selectCol" },
  { group: "Select", keys: "Ctrl+A", does: "Select every row (lists only)", ...keys("Ctrl+A"), action: "selectAll" },
  { group: "Edit", keys: "Enter", does: "Edit the active cell", ...keys("Enter"), action: "edit" },
  { group: "Edit", keys: "Double-click", does: "On a cell, a row number or a tile: open the row in the record editor (also Open editor in the context menu). In the map inspector and in a plain list of values: edit the cell" },
  { group: "Edit", keys: "F2", does: "Edit the active cell", ...keys("F2"), action: "edit" },
  { group: "Edit", keys: "Any character", does: "Start editing with that character replacing the value", ...keys("q"), action: "edit" },
  { group: "Edit", keys: "Space", does: "Switch a yes/no cell; on any other cell it does nothing", ...keys("Space"), action: "toggle" },
  { group: "Edit", keys: "Enter", does: "In the cell editor: save the value and move down. Ctrl or Alt with it does the same. Nothing happens while a number is invalid", ...keys("Enter"), action: "commit", editor: { multiline: false } },
  { group: "Edit", keys: "Shift+Enter", does: "In the cell editor of a number: save the value and move up", ...keys("Shift+Enter"), action: "commit", editor: { multiline: false } },
  { group: "Edit", keys: "Shift+Enter", does: "In the cell editor of any text cell: a new line (a one-line box becomes a text area)", ...keys("Shift+Enter"), action: "newline", editor: { multiline: true } },
  { group: "Edit", keys: "Tab, Shift+Tab", does: "In the cell editor: save the value and move right or left. In a cell of several numbers, Tab first moves between the value boxes and saves only from the last (Shift+Tab from the first). Nothing happens while a number is invalid", ...keys("Tab", "Shift+Tab"), action: "commit", editor: { multiline: false } },
  { group: "Edit", keys: "Escape", does: "In the cell editor: drop the typing", ...keys("Escape", "Shift+Escape"), action: "cancel", editor: { multiline: false } },
  { group: "Edit", keys: "Backspace", does: "Clear the selected cells to their empty value; key, read-only, list and fixed-length cells are skipped", ...keys("Backspace"), action: "clear" },
  { group: "Rows", keys: "Insert", does: "Add a row after the active row (at the end where rows are numbered by position, or with none active). Refused in a read-only file, a fixed-length list or a list whose key cannot be set", ...keys("Insert"), action: "insert" },
  { group: "Rows", keys: "Delete", does: "With whole rows selected: delete them (refused in a read-only file, a fixed-length list and a list numbered by position). With other selections: clear the cells like Backspace", ...keys("Delete"), action: "delete" },
  { group: "Rows", keys: "Shift+Delete", does: "With whole rows selected: clear every shown column except the key fields, as one undo step. With other selections, or when only the key is shown, or the key is unknown: a message says why. Read-only files are refused", ...keys("Shift+Delete"), action: "erase" },
  { group: "Copy and paste", keys: "Ctrl+C", does: "Copy the selected cells", ...keys("Ctrl+C"), action: "copy" },
  { group: "Copy and paste", keys: "Ctrl+X", does: "Copy the selected cells, then clear them", ...keys("Ctrl+X"), action: "cut" },
  { group: "Copy and paste", keys: "Ctrl+V", does: "Paste. Copied records over whole rows replace those rows; records over any other selection are refused with a message. Any other text pastes as cells at the active cell or over the selected block. Works with the grid focused" },
  { group: "Copy and paste", keys: "Ctrl+Shift+V", does: "Paste copied records as new rows (where Insert would add one); other text is not pasted, and a message says why", ...keys("Ctrl+Shift+V"), action: "pasteNew" },
  { group: "Find", keys: "Ctrl+K", does: "Find: a screen, a table, or an item, monster, NPC, quest, skill or set by name, from any screen. Up, Down and Enter choose, Escape closes. Not from a cell editor or while a form is open" },
  { group: "Find", keys: "Ctrl+E", does: "Quick edit: the tables edited most, from any screen while a client is open" },
  { group: "Find", keys: "Ctrl+F", does: "Go to the filter box", ...keys("Ctrl+F"), action: "find" },
  { group: "Find", keys: "Ctrl+Shift+F", does: "Find a property of the selected row: the search in Properties (its Find button)" },
  { group: "Find", keys: "Ctrl+H", does: "Find and replace in a text column: in the selected rows when more than one is selected, else in every row the list shows. What would change is shown first; one undo step", ...keys("Ctrl+H"), action: "replace" },
  { group: "Find", keys: "F3, Ctrl+G", does: "Next row that matches the filter (also from the filter box)", ...keys("F3", "Ctrl+G"), action: "findNext" },
  { group: "Find", keys: "Shift+F3, Ctrl+Shift+G", does: "Previous row that matches the filter (also from the filter box)", ...keys("Shift+F3", "Ctrl+Shift+G"), action: "findNext" },
  { group: "Panels and pickers", keys: "F1", does: "Show this list, from the grid, the toolbar, the filter box or a drop-down; not from a cell editor or while another panel is open", ...keys("F1"), action: "shortcuts" },
  { group: "Panels and pickers", keys: "Alt+Enter", does: "Open the record panel on the active row (lists only)." + NOT_INSPECTOR, ...keys("Alt+Enter"), action: "inspect" },
  { group: "Panels and pickers", keys: "Up, Down, Home, End", does: "In the record panel: the previous or next value, the first or last." + NOT_INSPECTOR },
  { group: "Panels and pickers", keys: "F2, Enter", does: "In the record panel: edit the value." + NOT_INSPECTOR },
  { group: "Panels and pickers", keys: "Escape", does: "In the record panel: back to the grid (in its value editor: drop the typing)." + NOT_INSPECTOR },
  { group: "Panels and pickers", keys: "F4, Alt+Down", does: "On an icon or reference column: pick an icon, or a referenced row by name; on any other column a message says so (also in the record panel)", ...keys("F4", "Alt+ArrowDown"), action: "pick" },
  { group: "Panels and pickers", keys: "F6", does: "Open what the active row draws: items (weapons, shields, armour, costumes, cloaks, pets, mounts, wings), monsters and NPCs; for others a message says why", ...keys("F6"), action: "model" },
  { group: "Panels and pickers", keys: "Up, Down", does: "In the id picker: the previous or next match. In the icon picker: up or down a row of icons" },
  { group: "Panels and pickers", keys: "Left, Right", does: "In the icon picker, outside its search box: the previous or next icon" },
  { group: "Panels and pickers", keys: "Enter", does: "In a picker: choose the highlighted entry (with a search typed, only one of its matches)" },
  { group: "Panels and pickers", keys: "Escape", does: "Close a picker without choosing" },
  { group: "Menus and dialogs", keys: "Alt+., Menu key, Shift+F10", does: "Open the actions of the row in front: the context menu of the active cell, or of the focused column header", ...keys("ContextMenu", "Shift+F10", "Shift+ContextMenu", "Alt+."), action: "menu" },
  { group: "Menus and dialogs", keys: "Up, Down", does: "In a context menu: the previous or next item, wrapping round" },
  { group: "Menus and dialogs", keys: "Home, End", does: "In a context menu: the first or last item" },
  { group: "Menus and dialogs", keys: "Enter, Space", does: "In a context menu: run the item" },
  { group: "Menus and dialogs", keys: "Escape, Tab", does: "In a context menu: close it" },
  { group: "Menus and dialogs", keys: "Alt+Up, Alt+Down", does: "In the Columns menu: move the focused column up or down" },
  { group: "Menus and dialogs", keys: "Enter", does: "In the Columns menu's width box: apply the width. In the Add a filter popover: add the filter" },
  { group: "Menus and dialogs", keys: "Escape", does: "Close More, About this list, the Columns menu, the Views menu, the Add a filter popover, and every dialog (export, import, batch edit, this list)" },
  { group: "Record editor", keys: "Ctrl+Enter", does: "Apply the changes as one undo step and close. With a value that cannot be stored: nothing is written, and a message names it" },
  { group: "Record editor", keys: "Ctrl+PageUp, Ctrl+PageDown", does: "The previous or next row of the filter and sort shown; with changes it asks first" },
  { group: "Record editor", keys: "Up, Down", does: "In a whole number: one more or less, with Shift ten" },
  { group: "Record editor", keys: "Escape", does: "Close; with changes it asks first" },
  { group: "Record editor", keys: "Alt+U", does: "What uses the record, what it uses and what a change reaches, over the form: the form stays as it is" },
  { group: "Record editor", keys: "Ctrl+K", does: "Find; the form closes first, and with changes it asks first" },
  { group: "Tile view", keys: "Arrow keys", does: "Move over the tiles: left or right by one, up or down by a row of tiles. Shift extends the selection" },
  { group: "Tile view", keys: "Home, End", does: "First or last tile of its row" },
  { group: "Tile view", keys: "Ctrl+Home, Ctrl+End, Ctrl+Up, Ctrl+Down", does: "First or last tile of the list. Ctrl+Left, Ctrl+Right: first or last tile of its row" },
  { group: "Tile view", keys: "PageUp, PageDown", does: "Up or down by a screenful of tiles" },
  { group: "Tile view", keys: "Tab, Shift+Tab", does: "Next or previous tile; past the first or last the focus leaves the grid" },
  { group: "Tile view", keys: "Enter, F2", does: "Switch to the grid on that row" },
  { group: "Tile view", keys: "Typing, Space, Ctrl+Space", does: "Do nothing; Shift+Space selects the active tile only" },
  { group: "Tile view", keys: "Delete", does: "Always removes the selected rows (refused where Delete on rows is); Shift+Delete erases them as in the grid" },
  { group: "Save and history", keys: "Ctrl+Z", does: "Undo the last change." + " In the map inspector: its own undo", ...keys("Ctrl+Z"), action: "undo" },
  { group: "Save and history", keys: "Ctrl+Shift+Z, Ctrl+Y", does: "Redo. In the map inspector: its own redo", ...keys("Ctrl+Y", "Ctrl+Shift+Z"), action: "redo" },
  { group: "Save and history", keys: "Ctrl+S", does: "Save to the client's change list, or save the file. In the map inspector: its own save", ...keys("Ctrl+S"), action: "save" },
  { group: "Save and history", keys: "Ctrl+Shift+S", does: "Save all: every open document with unsaved work, one after another, each as its own Save does. Works anywhere in the studio" },
  { group: "Save and history", keys: "Alt, Shift with these keys", does: "Alt held with a Ctrl key above changes nothing (Windows sends AltGr as Ctrl+Alt; other characters are typed). Shift held changes nothing for Ctrl+A, C, X, Y and Space, nor for F1, F2, F4, F6, Insert, Backspace and the menu key" },
];

const ORDER: Shortcut["group"][] = ["Move", "Select", "Edit", "Rows", "Copy and paste", "Find", "Panels and pickers", "Menus and dialogs", "Record editor", "Tile view", "Save and history"];

export function shortcutGroups(): { group: Shortcut["group"]; items: Shortcut[] }[] {
  return ORDER.map((group) => ({ group, items: SHORTCUTS.filter((s) => s.group === group) })).filter((g) => g.items.length > 0);
}
