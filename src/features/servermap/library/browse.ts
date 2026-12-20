// The Content Browser's own rules over the library's items (library.ts): the folders below a kind's folder that the
// items are in, the rows of the open map that name each item, the figures of a kind, and how the items are shown.
// Pure: no imports but types, so the tests run it.

import type { WorldDoc } from "../../world/mapModel";
import type { Item, Kind } from "./library";

/** Pictures in a grid, or one line for each item with what is known of it. */
export type View = "grid" | "list";
export const VIEWS: readonly View[] = ["grid", "list"];
export const VIEW_KEY = "studio.world.browser.view";
/** The view kept under `VIEW_KEY` for a panel (`text` is the store's, and may hold anything); a grid when none is. */
export function viewOf(text: string | null, panel: string): View {
  try {
    const all: unknown = text === null ? null : JSON.parse(text);
    const v = all && typeof all === "object" ? (all as Record<string, unknown>)[panel] : null;
    return v === "list" ? "list" : "grid";
  } catch {
    return "grid";
  }
}
/** The store's text with `panel` shown as `view`. */
export function viewKept(text: string | null, panel: string, view: View): string {
  let all: Record<string, unknown> = {};
  try {
    const was: unknown = text === null ? null : JSON.parse(text);
    if (was && typeof was === "object" && !Array.isArray(was)) all = { ...(was as Record<string, unknown>) };
  } catch {
    // Not kept as it should be: kept anew.
  }
  return JSON.stringify({ ...all, [panel]: view });
}

// ---- folders -----------------------------------------------------------------------------------------------------------

/** A name's parts: the client writes a file below its kind's folder with either slash. */
const parts = (name: string) => name.split(/[\\/]/).filter(Boolean);
/** The folder an item is in below its kind's folder, with backslashes; "" at the top. */
export const folderOf = (name: string): string => parts(name).slice(0, -1).join("\\");
/** An item's own name, without its folder. */
export const leafOf = (name: string): string => parts(name).at(-1) ?? name;
/** Whether folder `folder` is `at` or below it; the client does not tell the case of letters. */
const within = (folder: string, at: string) => {
  const f = folder.toLowerCase(), a = at.toLowerCase();
  return a === "" || f === a || f.startsWith(`${a}\\`);
};

export interface FolderLine { path: string; name: string; count: number }

/** The folders directly below `at` that hold items, each with how many items are in it or below it, by name. */
export function foldersBelow(items: readonly Item[], at: string): FolderLine[] {
  const depth = at === "" ? 0 : parts(at).length, found = new Map<string, FolderLine>();
  for (const i of items) {
    const folder = folderOf(i.name);
    if (folder === "" || !within(folder, at)) continue;
    const next = parts(folder)[depth];
    if (next === undefined) continue;
    const path = [...parts(folder).slice(0, depth), next].join("\\"), key = path.toLowerCase(), line = found.get(key);
    if (line) line.count++;
    else found.set(key, { path, name: next, count: 1 });
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** The items of folder `at`: with `deep`, those below it too. `null`: every folder (the whole kind). */
export function inFolder(items: readonly Item[], at: string | null, deep = false): Item[] {
  if (at === null) return [...items];
  const a = at.toLowerCase();
  return items.filter((i) => (deep ? within(folderOf(i.name), at) : folderOf(i.name).toLowerCase() === a));
}

/** The way to folder `at` from the top: each folder on it, the top first (its path is ""). */
export function crumbs(top: string, at: string): { path: string; name: string }[] {
  const p = parts(at);
  return [{ path: "", name: top }, ...p.map((name, n) => ({ path: p.slice(0, n + 1).join("\\"), name }))];
}

// ---- use on this map ----------------------------------------------------------------------------------------------------

/** The file each row of `kind`'s list names on the open map, by the row's number as the page shows it (an effect: its
 *  sequence number); undefined for a row whose number is outside its list's names. */
export function fileNames(doc: WorldDoc, kind: Pick<Kind, "list">): (string | undefined)[] {
  const k = /^place([0-6])$/.exec(kind.list)?.[1];
  if (k !== undefined) {
    const list = doc.placements[Number(k)];
    return (list?.rows ?? []).map((r) => list!.names[r.index]);
  }
  if (kind.list === "objects") return doc.objects.map((o) => o.model);
  if (kind.list === "music") return doc.musicZones.map((z) => doc.musicAssets[z.asset]);
  if (kind.list === "sounds") return doc.sounds.map((s) => doc.soundAssets[s.asset]);
  return doc.effects.map((e) => String(e.sequence));
}

/** How many rows of the open map name each of a kind's items, by the item's name in lower case (an effect: its
 *  sequence number). A row whose number is outside its list's names names none. */
export function rowsHere(doc: WorldDoc, kind: Pick<Kind, "list">): Map<string, number> {
  const out = new Map<string, number>();
  for (const name of fileNames(doc, kind)) if (name) out.set(name.toLowerCase(), (out.get(name.toLowerCase()) ?? 0) + 1);
  return out;
}

/** The rows of the open map that name `name` in `kind`'s list, as the page's layer and row numbers. */
export function rowsNaming(doc: WorldDoc, kind: Pick<Kind, "list" | "layer">, name: string): { layer: string; row: number }[] {
  const want = name.toLowerCase(), out: { layer: string; row: number }[] = [];
  fileNames(doc, kind).forEach((named, row) => {
    if (named !== undefined && named.toLowerCase() === want) out.push({ layer: kind.layer, row });
  });
  return out;
}

/** The files `kind`'s rows name on the open map, each as the map spells it with its rows, the most rows first. */
export function namedHere(doc: WorldDoc, kind: Pick<Kind, "list">): { name: string; rows: number }[] {
  const by = new Map<string, { name: string; rows: number }>();
  for (const name of fileNames(doc, kind)) {
    if (!name) continue;
    const was = by.get(name.toLowerCase());
    if (was) was.rows++;
    else by.set(name.toLowerCase(), { name, rows: 1 });
  }
  return [...by.values()].sort((a, b) => b.rows - a.rows || a.name.localeCompare(b.name));
}

// ---- figures -----------------------------------------------------------------------------------------------------------

export interface Stats {
  /** The kind's items in the client. */
  files: number;
  /** Those this map names, and the rows that name them. */
  here: number;
  rows: number;
  /** Those no map of the client names; null while the maps are not counted (or are not, for the kind). */
  unused: number | null;
  /** Rows of this map that name something the client does not have. */
  strays: number;
  /** The most placed on this map: an item's label and its rows, the most first. */
  top: [label: string, rows: number][];
}

/** The most of `Stats.top`. */
export const TOP_MOST = 8;

/** A kind's figures: `counts` is `rowsHere` of the open map. */
export function statsOf(items: readonly Item[], counts: ReadonlyMap<string, number>): Stats {
  const known = new Set(items.map((i) => i.name.toLowerCase()));
  let here = 0, rows = 0, strays = 0;
  for (const [name, n] of counts) {
    if (known.has(name)) (here++, (rows += n));
    else strays += n;
  }
  const counted = items.some((i) => i.maps !== null);
  const top = items
    .map((i): [string, number] => [i.label, counts.get(i.name.toLowerCase()) ?? 0])
    .filter(([, n]) => n > 0)
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .slice(0, TOP_MOST);
  return { files: items.length, here, rows, unused: counted ? items.filter((i) => i.maps === 0).length : null, strays, top };
}
