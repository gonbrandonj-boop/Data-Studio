// The rows of the old server's Data folder, as the Client folder's tree shows a folder: the open
// folder's folders, then its files; or, while a name or a type is asked for, every match in all its folders, each with
// its folder. Pure: no React, no Tauri.
import type { Opens, ServerFiles } from "../../lib/legacy/serverApi.ts";

export type ServerSort = "name" | "size" | "type";

export interface ServerRow {
  /** Its path in the folder. */
  path: string;
  name: string;
  /** The folder it is in, "" for the top. */
  folder: string;
  /** Lower case, "" for none. */
  extension: string;
  size: number;
  /** null for a folder. */
  opens: Opens | null;
}

/** The folder `path` is in, "" for the top. */
export const parentOf = (path: string): string => path.slice(0, Math.max(0, path.lastIndexOf("\\")));

const nameOf = (path: string): string => path.slice(path.lastIndexOf("\\") + 1);

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

const row = (path: string, size: number, opens: Opens | null): ServerRow => {
  const name = nameOf(path);
  return { path, name, folder: parentOf(path), extension: opens ? extensionOf(name) : "", size, opens };
};

/** Every folder and file, as rows. */
export const allRows = (list: ServerFiles): ServerRow[] => [...list.folders.map((f) => row(f, 0, null)), ...list.files.map((f) => row(f.path, f.size, f.opens))];

/** The files' extensions with their counts, most first, for the type filter. */
export function extensionsOf(list: ServerFiles): [string, number][] {
  const counts = new Map<string, number>();
  for (const f of list.files) {
    const e = extensionOf(nameOf(f.path));
    if (e) counts.set(e, (counts.get(e) ?? 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
}

const byName = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" });

/** The rows shown: the folder `at`'s own, or, when `find` or `type` (an extension) is given, every match in all
 *  folders; folders first, then sorted by `sort`, reversed when `descending`. A type filter shows files only. */
export function rowsOf(rows: ServerRow[], at: string, find: string, type: string | null, sort: ServerSort, descending: boolean): ServerRow[] {
  const words = find.trim().toLowerCase();
  const shown = rows.filter((r) => {
    if (type !== null) return r.opens !== null && r.extension === type && (!words || r.path.toLowerCase().includes(words));
    return words ? r.path.toLowerCase().includes(words) : r.folder.toLowerCase() === at.toLowerCase();
  });
  const order = (a: ServerRow, b: ServerRow) =>
    sort === "size" ? a.size - b.size || byName(a.path, b.path) : sort === "type" ? byName(a.extension, b.extension) || byName(a.path, b.path) : byName(a.name, b.name) || byName(a.path, b.path);
  return shown.sort((a, b) => Number(a.opens !== null) - Number(b.opens !== null) || (descending ? order(b, a) : order(a, b)));
}

/** What a double-click on a file does, in words. */
export const OPENS_WORDS: Record<Opens, string> = {
  map: "Double-click opens it in the Server maps editor",
  table: "Double-click opens it as a table, through the built-in layout",
  text: "Double-click opens it in the text editor",
  hex: "No editor here reads it: double-click shows its bytes in hex, kept as they are",
};
