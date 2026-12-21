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
  /** The tab in front has details to show (a table, or a client on its files). */
  details: boolean;
  /** Why the tab in front cannot go beside the others; null when it can. */
  besideWhy: string | null;
  /** The window shows two areas. */
  two: boolean;
}

export interface CommandDef {
  id: string;
  label: string;
  /** Other words people call it by; a shortcut is found by its keys too. */
  synonyms: readonly string[];
  scope: CommandScope;
  /** Why it cannot run now, in words for the user; null when it can. */
  why: (at: At) => string | null;
}

const always = () => null;
const ofTable = (at: At) => (at.front === "table" ? null : "This is of a table: bring one to the front first");
const ofClient = (at: At) => (at.client ? null : at.clients === 0 ? "Open a client first" : "Several clients are open: bring one to the front first");

export const COMMANDS = [
  { id: "open.client", label: "Open a client archive", synonyms: ["sah", "saf", "data.sah", "game", "client"], scope: "Studio", why: always },
  { id: "open.folder", label: "Open an extracted folder", synonyms: ["directory", "unpacked", "data folder"], scope: "Studio", why: always },
  { id: "open.table", label: "Open a table file", synonyms: ["sdata", "csv", "file"], scope: "Studio", why: always },
  { id: "open.picture", label: "Open a picture", synonyms: ["dds", "tga", "png", "image", "texture"], scope: "Studio", why: always },
  { id: "go.home", label: "Go to Home", synonyms: ["start", "welcome", "recent"], scope: "Studio", why: always },
  { id: "go.settings", label: "Open Settings", synonyms: ["preferences", "options", "auto-save", "history", "live guard"], scope: "Studio", why: always },
  { id: "review.changes", label: "Review changes", synonyms: ["unsaved", "diff", "changed", "what changed", "before and after"], scope: "Studio", why: (at) => (at.unsaved > 0 ? null : "Nothing is changed since the last save") },
  { id: "view.problems", label: "Show problems of this table", synonyms: ["validate", "check", "errors", "issues", "warnings"], scope: "Table", why: ofTable },
  { id: "view.references", label: "Show what this row names", synonyms: ["references", "links", "refers", "go to"], scope: "Table", why: ofTable },
  { id: "view.details", label: "Show or hide Details", synonyms: ["drawer", "properties", "inspector", "panel", "ctrl+alt+b"], scope: "View", why: (at) => (at.details ? null : "Nothing in front has details: bring a table or a client's files to the front") },
  { id: "view.sidebar", label: "Collapse or expand the sidebar", synonyms: ["rail", "icons", "menu", "ctrl+b"], scope: "View", why: always },
  { id: "view.theme", label: "Switch between light and dark", synonyms: ["theme", "colors", "night", "day"], scope: "View", why: always },
  { id: "view.beside", label: "Compare: show this tab beside the others", synonyms: ["compare", "split", "side by side", "two tabs", "second area", "ctrl+\\"], scope: "View", why: (at) => at.besideWhy },
  { id: "view.one", label: "One area again", synonyms: ["single", "unsplit", "join areas", "end compare"], scope: "View", why: (at) => (at.two ? null : "The window shows one area already") },
  { id: "view.reset", label: "Reset layout", synonyms: ["default layout", "restore layout", "panels"], scope: "View", why: always },
  { id: "client.files", label: "Go to this client's files", synonyms: ["client folder", "archive", "tables", "maps"], scope: "Client", why: ofClient },
  { id: "client.server", label: "Go to this client's server files", synonyms: ["server", "link", "ps_game", "server folder"], scope: "Client", why: ofClient },
  { id: "client.databases", label: "Go to this client's databases", synonyms: ["database", "db", "sql", "mssql", "postgres", "sqlite"], scope: "Client", why: ofClient },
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
