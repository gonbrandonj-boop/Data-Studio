// The legacy main view's rules: what each root's menu offers and why an item is off, how the
// Server root names its folder, where a drop on the view goes, and a connection in words. Pure: no React, no Tauri.
import type { Connection, ConnectionState, Setup } from "../../lib/legacy/setupApi.ts";

export type Root = "client" | "server" | "databases";
export type RootAction = "open" | "extract" | "rebuild" | "build" | "new" | "patch" | "choose" | "unlink" | "add" | "connect" | "disconnect"
  // The client's edits, run by its tree.
  | "importFiles" | "importFolder" | "save"
  // Patches.
  | "openPatch" | "applyPatches"
  // The client's tables page, reachable here when the window is too narrow for its leaf.
  | "tables"
  // Every map of the client and its linked server.
  | "maps"
  // The effect workspace: every effect file of the client, inspected and played.
  | "effects"
  // Check client, read only.
  | "check"
  // The links of its tables that lead nowhere.
  | "links" | "files" | "rules"
  // This client beside another.
  | "compare";
export interface RootItem {
  action: RootAction;
  label: string;
  /** Why it cannot run now, or null. */
  why: string | null;
}

export const STATE_LABEL: Record<ConnectionState, string> = { offline: "Offline", readOnly: "Read only", writing: "Writing" };
export const ENGINE_LABEL: Record<Connection["engine"], string> = { sqlServer: "SQL Server", postgres: "PostgreSQL", sqlite: "SQLite" };

const READING = "The client's setup is being read";
const NO_SERVER = "No server folder is linked to this client";
const UNREADABLE = "The client's setup cannot be read: it is left as it is";
const NOT_LINKED =
  "Nothing was linked: a server folder is linked by showing the Server root first and dropping it then, or with Choose… there. Files dropped while the Client root is shown are imported into its open folder.";
const ONE_FOLDER = "Nothing was linked: drop one folder, the old server's Data folder, while the Server root is shown.";
const CHOOSE = "Choose the old server's Data folder";
// The connections, each read only; Writing, switched on for one connection, never kept.
export const DATABASES_NOTE =
  `Each connection opens read only; Writing is switched on for one while it is open, and never kept. Its password is asked each time and never kept; Windows sign-in needs none. A database that is not the old server's${""} is refused before any row is read`;
const NO_CONNECTION = "No connection is kept with this client yet: Add… one";
const NONE_OPEN = "No connection of this client is open";

/** The items of `root`'s menu, in order; `unreadable`: the setup could not be read. */
export function rootItems(root: Root, setup: Setup | undefined, unreadable = false): RootItem[] {
  const item = (action: RootAction, label: string, why: string | null = null): RootItem => ({ action, label, why });
  switch (root) {
    case "client":
      return [
        item("open", "Open a client archive…"),
        item("extract", "Extract…"),
        item("rebuild", "Rebuild…"),
        item("build", "Build a client from a folder…"),
        item("new", "New empty client…"),
        item("patch", "Make patch…"),
        item("openPatch", "Open a patch…"),
        item("applyPatches", "Apply patches…"),
        item("importFiles", "Import files…"),
        item("importFolder", "Import folder…"),
        item("save", "Save changes…"),
        item("tables", "Tables"),
        item("maps", "Maps"),
        item("effects", "Effects"),
        item("check", "Check client…"),
        item("rules", "Check tables…"),
        item("links", "Check links…"),
        item("files", "Check files…"),
        item("compare", "Compare with another client…"),
      ];
    case "server":
      return [item("choose", "Choose…"), item("unlink", "Unlink", unreadable ? UNREADABLE : !setup ? READING : setup.server ? null : NO_SERVER)];
    case "databases": {
      const no = unreadable ? UNREADABLE : !setup ? READING : null;
      return [
        item("add", "Add…", no),
        item("connect", "Connect…", no ?? (setup!.connections.length ? null : NO_CONNECTION)),
        item("disconnect", "Disconnect", no ?? (setup!.connections.some((c) => c.state !== "offline") ? null : NONE_OPEN)),
      ];
    }
  }
}

/** What the Server root shows under it: the folder's name, its path or why it is gone in the tooltip. */
export function serverLeaf(setup: Setup | undefined): { text: string; title: string; gone: boolean } {
  if (!setup) return { text: "Reading…", title: READING, gone: false };
  const s = setup.server;
  if (!s) return { text: "None linked", title: NO_SERVER, gone: false };
  return { text: s.name, title: s.gone ?? s.path, gone: s.gone !== null };
}

/**
 * Where the `paths` dropped on a client's view go, its clients taken out; `tables` open as tables. `onServer`: its Server
 * root is the root shown. One other path then is the folder to link (it fills only an empty Server root); any
 * other path is not linked, in words when one looks like a folder, and goes on with the tables as before (the
 * warning). `open`: what opens as before.
 */
export function serverDrop(paths: string[], tables: string[], onServer: boolean): { link: string | null; open: string[]; note: string | null } {
  const [folder, ...more] = paths.filter((p) => !tables.includes(p));
  if (folder === undefined) return { link: null, open: paths, note: null };
  if (onServer && !more.length) return { link: folder, open: tables, note: null };
  if (onServer) return { link: null, open: paths, note: ONE_FOLDER };
  // shortcut: a path whose last part has no extension is taken for a folder (a drop gives no kind); ask the backend if
  // folders named with a dot matter.
  const folders = [folder, ...more].some((p) => !/\.[^.\\/]*$/.test(p));
  return { link: null, open: paths, note: folders ? NOT_LINKED : null };
}

/** The linked folder's path, unless it is `path` (Windows reads a path in any letter case). */
const other = (setup: Setup | undefined, path = ""): string | null => {
  const linked = setup?.server?.path;
  return linked && linked.toLowerCase() !== path.toLowerCase() ? linked : null;
};

/** Choose's picker title: it names the linked folder it replaces, one that cannot be seen now too. */
export const chooseTitle = (setup: Setup | undefined): string => {
  const linked = other(setup);
  return linked ? `${CHOOSE}: it replaces ${linked}` : CHOOSE;
};

/** The words once `path` is linked, naming the folder it replaced (`before`: the setup before). */
export const linkedText = (path: string, before: Setup | undefined): string => {
  const replaced = other(before, path);
  return `${path} is this client's server folder now${replaced ? `, in place of ${replaced}` : ""}`;
};

export const connectionText = (c: Connection): string =>
  c.engine === "sqlite" ? `${c.database} (SQLite)` : `${c.database} on ${c.host}:${c.port} (${ENGINE_LABEL[c.engine]}, ${c.user ? `user ${c.user}` : "Windows sign-in"})`;
