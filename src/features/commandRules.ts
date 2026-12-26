// The studio's commands as Find (Ctrl+K) lists them: each with an id, a label, other words it is found by, what it
// is about, and whether it can run now, with the reason when it cannot. Pure: commands.ts gives each its handler and
// reads `At` from the app. No command here writes a file or sends anything by itself: what does is reviewed where it
// is shown (Review changes, Save all's list).

/** What a command is about, shown beside it. */
export type CommandScope = "Studio" | "View" | "Table" | "Client";

/** What is in front when a command is asked for. */
export interface At {
  /** The kind of the tab in front. */
  front: "home" | "client" | "table" | "other";
  /** A client a command about "this client" speaks of: the one in front, or the only one open. */
  client: boolean;
  /** Clients open. */
  clients: number;
  /** Tabs and tables holding unsaved work. */
  unsaved: number;
  /** Changes saved and waiting in the open clients' change lists: not in a client's files yet. */
  waiting: number;
  /** The tab in front has details to show (a table, or a client on its files). */
  details: boolean;
  /** Why the tab in front cannot go beside the others; null when it can. */
  besideWhy: string | null;
  /** The window shows two areas. */
  two: boolean;
  /** The window is too narrow for two areas. */
  narrow: boolean;
  /** Tabs, besides the one in front, that can stand in an area of their own (a table, a file, a model). */
  movable: number;
  /** Tabs open, Home among them. */
  tabs: number;
  /** There is a place to go back to, and one to go forward to (lib/back.ts). */
  back: boolean;
  forward: boolean;
  /** Why no closed tab can be opened again; null when one can (stores/app.ts `reopenTab`). */
  reopenWhy: string | null;
}

export interface CommandDef {
  id: string;
  label: string;
  /** Other words people call it by; a shortcut is found by its keys too. */
  synonyms: readonly string[];
  scope: CommandScope;
  /** The menu of the title line it is in: every command has its place there, as it has in Find. */
  menu: MenuName;
  /** Commands of one menu with the same number stand together, a line between the numbers; left out: 1. */
  group?: number;
  /** The keys that run it, as the menu and Find show them; left out: it has none. */
  keys?: string;
  /** Why it cannot run now, in words for the user; null when it can. */
  why: (at: At) => string | null;
}

/** The menus of the title line, in their order. */
export const MENUS = ["File", "Edit", "View", "Go", "Tools", "Window", "Help"] as const;
export type MenuName = (typeof MENUS)[number];

/** A menu's commands in the order they are listed, each with whether a line stands above it. */
export function menuOf<C extends Pick<CommandDef, "menu" | "group">>(menu: MenuName, all: readonly C[]): { command: C; line: boolean }[] {
  const own = all.filter((c) => c.menu === menu).map((c, at) => ({ c, at }));
  own.sort((a, b) => (a.c.group ?? 1) - (b.c.group ?? 1) || a.at - b.at);
  return own.map(({ c }, i) => ({ command: c, line: i > 0 && (own[i - 1]!.c.group ?? 1) !== (c.group ?? 1) }));
}

const always = () => null;
const ofTable = (at: At) => (at.front === "table" ? null : "This is of a table: bring one to the front first");
const ofDetails = (at: At) => (at.details ? null : "Nothing in front has details: bring a table or a client's files to the front");
const moreTabs = (at: At) => (at.tabs > 1 ? null : "One tab is open");
const WORDS = ["", "one", "two", "three", "four"];
/** Why the open tabs cannot be arranged in `areas` areas: the window's width first, then how many documents there are. */
const inAreas = (areas: number) => (at: At) =>
  at.narrow
    ? "The window is too narrow for two tabs side by side: make it wider first"
    : at.movable >= areas - 1
      ? null
      : `${areas === 2 ? "Two" : areas === 3 ? "Three" : "Four"} areas show ${WORDS[areas]} documents, and ${at.movable === 0 ? "nothing else is open that can stand beside this tab" : `only ${WORDS[at.movable + 1]} are open`}: open ${areas - 1 - at.movable === 1 ? "another table, file or model" : `${WORDS[areas - 1 - at.movable]} more tables, files or models`} first`;
const ofClient = (at: At) => (at.client ? null : at.clients === 0 ? "Open a client first" : "Several clients are open: bring one to the front first");

export const COMMANDS = [
  { id: "open.client", label: "Open a client archive", synonyms: ["sah", "saf", "data.sah", "game", "client"], scope: "Studio", menu: "File", why: always },
  { id: "open.folder", label: "Open an extracted folder", synonyms: ["directory", "unpacked", "data folder"], scope: "Studio", menu: "File", why: always },
  { id: "open.table", label: "Open a table file", synonyms: ["sdata", "csv", "file"], scope: "Studio", menu: "File", why: always },
  { id: "open.picture", label: "Open a picture", synonyms: ["dds", "tga", "png", "image", "texture"], scope: "Studio", menu: "File", why: always },
  { id: "scene.new", label: "New 3D scene", synonyms: ["model", "mesh", "3d", "build a model", "box", "sphere", "empty scene"], scope: "Studio", menu: "File", why: always },
  { id: "scene.open", label: "Open a 3D project", synonyms: ["shmodel", "model project", "scene", "3d"], scope: "Studio", menu: "File", why: always },
  { id: "save.all", label: "Save all", synonyms: ["save everything", "write", "ctrl+shift+s"], scope: "Studio", menu: "File", group: 2, keys: "Ctrl+Shift+S", why: (at) => (at.unsaved > 0 ? null : "Nothing is unsaved") },
  { id: "tab.close", label: "Close this tab", synonyms: ["close document", "close editor"], scope: "View", menu: "File", group: 3, why: (at) => (at.front === "home" ? "Home stays open" : null) },
  { id: "app.exit", label: "Exit Data Studio", synonyms: ["quit", "close the studio", "close window"], scope: "Studio", menu: "File", group: 4, why: always },
  { id: "find.open", label: "Find a command, a file or a record", synonyms: ["search", "command palette", "go to", "ctrl+k"], scope: "Studio", menu: "Edit", keys: "Ctrl+K", why: always },
  { id: "quick.open", label: "Quick edit a record", synonyms: ["item", "monster", "skill", "edit by number", "ctrl+e"], scope: "Studio", menu: "Edit", keys: "Ctrl+E", why: always },
  { id: "review.changes", label: "Review changes", synonyms: ["unsaved", "diff", "changed", "what changed", "before and after"], scope: "Studio", menu: "Edit", group: 2, why: (at) => (at.unsaved > 0 ? null : "Nothing is changed since the last save") },
  { id: "review.all", label: "Review all changes, in every table and client", synonyms: ["review everything", "multi table", "all unsaved", "before and after", "save selected"], scope: "Studio", menu: "Edit", group: 2, why: (at) => (at.unsaved > 0 || at.waiting > 0 ? null : "Nothing is changed since the last save, and no change list holds anything") },
  { id: "go.back", label: "Go back to where you were", synonyms: ["previous place", "return", "history", "alt+left"], scope: "Studio", menu: "Go", keys: "Alt+Left", why: (at) => (at.back ? null : "There is nowhere to go back to yet: Find and the links in a table take you somewhere first") },
  { id: "go.forward", label: "Go forward again", synonyms: ["next place", "redo jump", "alt+right"], scope: "Studio", menu: "Go", keys: "Alt+Right", why: (at) => (at.forward ? null : "There is nowhere to go forward to: this is the newest place") },
  { id: "go.home", label: "Go to Home", synonyms: ["start", "welcome", "recent"], scope: "Studio", menu: "Go", why: always },
  { id: "go.records", label: "Record editors: show or hide the Records list", synonyms: ["records", "editors", "quests", "skills", "npc shops", "drop grades", "item mall", "equipment sets", "blessings", "guild houses", "languages", "ctrl+alt+d"], scope: "Studio", menu: "Go", keys: "Ctrl+Alt+D", why: always },
  { id: "go.lineup", label: "Lineup: the selected rows side by side, each with its model and its numbers", synonyms: ["lineup", "line up", "side by side", "models beside each other", "four", "stat bars"], scope: "Table", menu: "Go", why: (at) => (at.front === "table" ? null : "Lineup is of a table's rows: open the items or the monsters of a client and select rows") },
  { id: "file.show", label: "Show this table's file in its client's Files", synonyms: ["reveal", "content browser", "where is this file", "folder", "locate", "ctrl+alt+r"], scope: "Table", menu: "Go", keys: "Ctrl+Alt+R", why: ofTable },
  { id: "go.settings", label: "Open Settings", synonyms: ["preferences", "options", "auto-save", "history", "live guard"], scope: "Studio", menu: "Go", why: always },
  { id: "view.details", label: "Show or hide Details", synonyms: ["drawer", "properties", "inspector", "panel", "ctrl+alt+b"], scope: "View", menu: "View", keys: "Ctrl+Alt+B", why: ofDetails },
  // Where Details stands (features/drawer/place.ts). Each shows it there; the one it stands at is marked.
  { id: "details.right", label: "Details at the right", synonyms: ["dock right", "panel right", "inspector right", "move details"], scope: "View", menu: "View", group: 1.5, why: ofDetails },
  { id: "details.left", label: "Details at the left", synonyms: ["dock left", "panel left", "inspector left", "move details"], scope: "View", menu: "View", group: 1.5, why: ofDetails },
  { id: "details.below", label: "Details under the areas", synonyms: ["dock bottom", "dock below", "panel bottom", "inspector below", "move details"], scope: "View", menu: "View", group: 1.5, why: ofDetails },
  { id: "details.float", label: "Details as a floating panel", synonyms: ["float", "undock", "detach", "window", "move details"], scope: "View", menu: "View", group: 1.5, why: ofDetails },
  { id: "details.fold", label: "Fold Details to a strip of names", synonyms: ["collapse", "minimize", "strip", "unfold", "expand details"], scope: "View", menu: "View", group: 1.5, why: ofDetails },
  { id: "view.sidebar", label: "Show or hide the Clients list", synonyms: ["sidebar", "rail", "clients", "collapse", "expand", "ctrl+b"], scope: "View", menu: "View", keys: "Ctrl+B", why: always },
  { id: "view.surface", label: "Maximize the editing surface, or bring the panels back", synonyms: ["full", "focus", "zen", "hide panels", "distraction", "f11"], scope: "View", menu: "View", keys: "F11", why: always },
  { id: "view.output", label: "Show or hide Output", synonyms: ["log", "messages", "console"], scope: "View", menu: "View", why: always },
  { id: "view.jobs", label: "Show or hide Jobs", synonyms: ["progress", "running", "tasks"], scope: "View", menu: "View", why: always },
  { id: "view.shelf", label: "Show or hide the Shelf: the items of the client in front as pictures", synonyms: ["shelf", "equipment", "icons", "pictures", "tiles", "find equipment"], scope: "View", menu: "View", why: always },
  { id: "view.messages", label: "Show or hide Messages: everything the studio said", synonyms: ["notifications", "toasts", "said", "read again", "missed", "warnings", "errors"], scope: "View", menu: "View", why: always },
  { id: "review.checkpoints", label: "Checkpoints: keep the open tables under a name, or put one back", synonyms: ["checkpoint", "snapshot", "restore", "named", "keep", "version", "backup", "put back", "draft"], scope: "Studio", menu: "Edit", group: 2, why: always },
  { id: "table.history", label: "History of this table: named snapshots", synonyms: ["snapshot", "restore", "version", "checkpoint", "put back", "backup"], scope: "Table", menu: "Edit", group: 2, why: ofTable },
  { id: "view.problems", label: "Show problems of this table", synonyms: ["validate", "check", "errors", "issues", "warnings"], scope: "Table", menu: "View", group: 2, why: ofTable },
  { id: "view.references", label: "Show what this row names", synonyms: ["references", "links", "refers", "go to"], scope: "Table", menu: "View", group: 2, why: ofTable },
  { id: "record.pin", label: "Pin or unpin the selected item's game stats, to read other items against them", synonyms: ["pin stats", "unpin", "repin", "stats against", "reference item", "tooltip", "alt+r"], scope: "Table", menu: "View", group: 2, keys: "Alt+R", why: ofTable },
  { id: "row.star", label: "Pin or unpin the selected row: pinned rows are in Quick Edit and under the toolbar's star", synonyms: ["star", "favorite", "favourite", "pin row", "unpin row", "bookmark"], scope: "Table", menu: "View", group: 2, why: ofTable },
  { id: "record.find", label: "Find a property of the selected row", synonyms: ["find field", "filter fields", "property search", "properties", "ctrl+shift+f"], scope: "Table", menu: "View", group: 2, keys: "Ctrl+Shift+F", why: ofTable },
  { id: "record.tools", label: "Quick tools of the selected row: its links, editor, grid, history and more around its name", synonyms: ["quick tools", "wheel", "radial", "row tools", "q"], scope: "Table", menu: "View", group: 2, why: ofTable },
  { id: "record.try", label: "Try a value on the selected row before editing it", synonyms: ["try edit", "trial", "what if", "preview a change", "test a value"], scope: "Table", menu: "View", group: 2, why: ofTable },
  { id: "record.pair", label: "Compare models: the selected row beside another, their cameras linked", synonyms: ["compare models", "pair", "two models", "side by side", "a and b", "linked cameras", "same scale", "c"], scope: "Table", menu: "Tools", group: 2, why: ofTable },
  { id: "record.values", label: "Compare values: the selected row beside another, to give it values of the other after a review", synonyms: ["compare values", "copy values", "borrow values", "take values", "reference record", "wipe", "shift+v"], scope: "Table", menu: "Tools", group: 2, why: ofTable },
  { id: "record.adjust", label: "Balance by level: change one number of the rows of a kind along a curve", synonyms: ["adjust", "balance", "progression", "curve", "scale by level", "rebalance"], scope: "Table", menu: "View", group: 2, why: ofTable },
  { id: "view.beside", label: "Compare: show this tab beside the others", synonyms: ["compare", "split", "side by side", "two tabs", "second area", "ctrl+\\"], scope: "View", menu: "View", group: 3, keys: "Ctrl+\\", why: (at) => at.besideWhy },
  { id: "view.one", label: "One area again", synonyms: ["single", "unsplit", "join areas", "end compare"], scope: "View", menu: "View", group: 3, why: (at) => (at.two ? null : "The window shows one area already") },
  { id: "view.columns", label: "Two areas, side by side", synonyms: ["layout", "panes", "split right", "columns", "vertical split", "2"], scope: "View", menu: "View", group: 3, why: inAreas(2) },
  { id: "view.rows", label: "Two areas, one above the other", synonyms: ["layout", "panes", "stacked", "split down", "rows", "horizontal split", "2"], scope: "View", menu: "View", group: 3, why: inAreas(2) },
  { id: "view.three", label: "Three areas", synonyms: ["layout", "panes", "three panes", "3"], scope: "View", menu: "View", group: 3, why: inAreas(3) },
  { id: "view.four", label: "Four areas", synonyms: ["layout", "panes", "four panes", "grid", "quad", "4"], scope: "View", menu: "View", group: 3, why: inAreas(4) },
  { id: "view.layouts", label: "Workspace layouts…", synonyms: ["layout", "panes", "named layouts", "presets", "arrange", "save layout", "equalize"], scope: "View", menu: "View", group: 3, why: always },
  { id: "view.reset", label: "Reset layout", synonyms: ["default layout", "restore layout", "panels"], scope: "View", menu: "View", group: 3, why: always },
  { id: "view.theme", label: "Switch between light and dark", synonyms: ["theme", "colors", "night", "day"], scope: "View", menu: "View", group: 4, why: always },
  { id: "view.design", label: "Show the design sample", synonyms: ["design system", "tokens", "colors", "colours", "components", "style", "type"], scope: "View", menu: "View", group: 4, why: always },
  { id: "client.files", label: "Go to this client's files", synonyms: ["client folder", "archive", "tables", "maps"], scope: "Client", menu: "Go", group: 2, why: ofClient },
  { id: "client.server", label: "Go to this client's server files", synonyms: ["server", "link", "ps_game", "server folder"], scope: "Client", menu: "Go", group: 2, why: ofClient },
  { id: "client.databases", label: "Go to this client's databases", synonyms: ["database", "db", "sql", "mssql", "postgres", "sqlite"], scope: "Client", menu: "Go", group: 2, why: ofClient },
  { id: "client.guided", label: "Try a guided edit on an item of this client", synonyms: ["first edit", "guided", "try an edit", "walkthrough", "tutorial", "learn", "sample"], scope: "Client", menu: "Tools", group: 2, why: ofClient },
  { id: "client.repair", label: "Repair references of this client", synonyms: ["broken links", "missing", "dependencies", "repoint", "bulk repair", "fix ids"], scope: "Client", menu: "Tools", group: 2, why: ofClient },
  { id: "tools.sdata", label: "Encrypt or decrypt an SData", synonyms: ["sdata tool", "decrypt", "encrypt", "seed"], scope: "Studio", menu: "Tools", why: always },
  { id: "tools.windows", label: "Open .sah and .patch from Windows", synonyms: ["file association", "double click", "explorer"], scope: "Studio", menu: "Tools", why: always },
  { id: "tab.next", label: "Next tab", synonyms: ["following document", "right tab"], scope: "View", menu: "Window", why: moreTabs },
  { id: "tab.previous", label: "Previous tab", synonyms: ["earlier document", "left tab"], scope: "View", menu: "Window", why: moreTabs },
  { id: "tab.recent", label: "The tab used before this one", synonyms: ["last used", "recent tab", "switch back", "most recent", "ctrl+tab"], scope: "View", menu: "Window", keys: "Ctrl+Tab", why: moreTabs },
  { id: "tab.list", label: "Open documents…", synonyms: ["tab list", "find a tab", "switch document", "search tabs", "all tabs"], scope: "View", menu: "Window", why: always },
  { id: "tab.pin", label: "Pin this tab, or let it go", synonyms: ["pinned", "unpin", "keep tab", "stick"], scope: "View", menu: "Window", why: (at) => (at.front === "home" ? "Home stays first already: bring another tab to the front" : null) },
  { id: "tab.reopen", label: "Open the closed tab again", synonyms: ["reopen", "restore tab", "undo close", "closed tab", "ctrl+shift+t"], scope: "View", menu: "Window", keys: "Ctrl+Shift+T", why: (at) => at.reopenWhy },
  { id: "layout.edit", label: "Layout: Edit", synonyms: ["preset", "workspace", "properties beside"], scope: "View", menu: "Window", group: 3, why: always },
  { id: "layout.review", label: "Layout: Review", synonyms: ["preset", "workspace", "changes beside"], scope: "View", menu: "Window", group: 3, why: always },
  { id: "layout.art", label: "Layout: Art", synonyms: ["preset", "workspace", "model", "texture", "picture"], scope: "View", menu: "Window", group: 3, why: inAreas(2) },
  { id: "layout.database", label: "Layout: Database", synonyms: ["preset", "workspace", "two tables", "stacked"], scope: "View", menu: "Window", group: 3, why: inAreas(2) },
  { id: "layout.compare", label: "Layout: Compare", synonyms: ["preset", "workspace", "halves"], scope: "View", menu: "Window", group: 3, why: inAreas(2) },
  { id: "window.minimize", label: "Minimize the window", synonyms: ["hide", "taskbar"], scope: "View", menu: "Window", group: 2, why: always },
  { id: "window.maximize", label: "Maximize or restore the window", synonyms: ["full screen", "fill the screen"], scope: "View", menu: "Window", group: 2, why: always },
  { id: "help.updates", label: "Check for updates", synonyms: ["new version", "upgrade", "download"], scope: "Studio", menu: "Help", why: always },
  { id: "help.feature", label: "Suggest a feature", synonyms: ["idea", "request", "feedback"], scope: "Studio", menu: "Help", group: 2, why: always },
  { id: "help.bug", label: "Report a bug", synonyms: ["problem", "issue", "feedback", "crash"], scope: "Studio", menu: "Help", group: 2, why: always },
  { id: "help.keys", label: "Keyboard shortcuts of the studio", synonyms: ["keys", "hotkeys", "shortcut list", "f1", "help"], scope: "Studio", menu: "Help", group: 3, keys: "F1", why: always },
  { id: "help.about", label: "About Data Studio", synonyms: ["version", "licence", "license", "credits"], scope: "Studio", menu: "Help", group: 3, why: always },
] as const satisfies readonly CommandDef[];

export type CommandId = (typeof COMMANDS)[number]["id"];

const words = (text: string): string[] => text.toLowerCase().split(/\s+/).filter(Boolean);
/** Whether a word of `name` starts with `word`. */
const startsWord = (name: string, word: string): boolean => (" " + name.toLowerCase()).includes(" " + word);

/** How well a command answers what was typed: 0, every word starts a word of its label; 1, the other words it is
 *  called by are needed too; null, not this one. Nothing typed answers every command. */
export function commandRank(c: Pick<CommandDef, "label" | "synonyms">, text: string): 0 | 1 | null {
  const typed = words(text);
  if (typed.every((w) => startsWord(c.label, w))) return 0;
  return typed.every((w) => startsWord(c.label, w) || c.synonyms.some((s) => startsWord(s, w))) ? 1 : null;
}

/** The commands `text` finds, those found by their label first, each kind in the list's own order. */
export function matchCommands<C extends Pick<CommandDef, "label" | "synonyms">>(text: string, all: readonly C[]): C[] {
  const ranked = all.flatMap((c) => {
    const rank = commandRank(c, text);
    return rank === null ? [] : [{ c, rank }];
  });
  return [...ranked.filter((r) => r.rank === 0), ...ranked.filter((r) => r.rank === 1)].map((r) => r.c);
}
