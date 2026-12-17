// The client tree's rules: the open folder's items, selection with Ctrl, Shift and Ctrl+A, the
// folder Backspace goes to, and offsets and sizes in hex as the old tools show them. Pure: no React, no Tauri.
import type { ClientRow, FolderNode } from "../../lib/legacy/openApi";
import { formatCount } from "../../lib/format.ts";
import { clientPath, clientPaths } from "./clients.ts";

/** One item of the open folder: a folder (its place in the tree) or a file. */
export type Item = { kind: "d"; node: number } | { kind: "f"; row: ClientRow };
/** The selected items' keys ([`keyOf`]), and the item a Shift-click selects from. */
export interface Selection {
  keys: Set<string>;
  anchor: number | null;
}

export const keyOf = (item: Item): string => (item.kind === "d" ? `d${item.node}` : `f${item.row.index}`);

/** `0x` and at least eight upper-case digits. */
export const hex = (n: number): string => `0x${n.toString(16).toUpperCase().padStart(8, "0")}`;

/** The folders directly in `folder`, in the index's order. */
const childrenOf = (nodes: FolderNode[], folder: number): number[] => nodes.flatMap((n, i) => (n.parent === folder ? [i] : []));

/** The open folder's items: its folders first, then its files (`rows`). */
export const itemsOf = (nodes: FolderNode[], folder: number, rows: ClientRow[]): Item[] => [
  ...childrenOf(nodes, folder).map((node): Item => ({ kind: "d", node })),
  ...rows.map((row): Item => ({ kind: "f", row })),
];

/** Where Backspace goes: the parent folder; Data stays. */
export const parentOf = (nodes: FolderNode[], folder: number): number => nodes[folder]?.parent ?? folder;

/** The folders from Data down to `folder`. */
export function pathTo(nodes: FolderNode[], folder: number): number[] {
  const path: number[] = [];
  for (let at: number | null | undefined = folder; at !== null && at !== undefined && nodes[at]; at = nodes[at]!.parent) path.unshift(at);
  return path;
}

export const pathText = (nodes: FolderNode[], folder: number): string => pathTo(nodes, folder).map((i) => nodes[i]!.name).join("\\");

/** A click on item `at`: it alone; with Ctrl, added or taken away; with Shift, the items from the anchor to it (added to
 *  the selection with Ctrl too). */
export function click(sel: Selection, items: Item[], at: number, ctrl: boolean, shift: boolean): Selection {
  const item = items[at];
  if (!item) return sel;
  if (shift && sel.anchor !== null) {
    const [a, b] = sel.anchor < at ? [sel.anchor, at] : [at, sel.anchor];
    const keys = new Set(ctrl ? sel.keys : []);
    for (const i of items.slice(a, b + 1)) keys.add(keyOf(i));
    return { keys, anchor: sel.anchor };
  }
  const key = keyOf(item);
  if (!ctrl) return { keys: new Set([key]), anchor: at };
  const keys = new Set(sel.keys);
  if (keys.has(key)) keys.delete(key);
  else keys.add(key);
  return { keys, anchor: at };
}

/** Ctrl+A: every item of the open folder. */
export const all = (items: Item[]): Selection => ({ keys: new Set(items.map(keyOf)), anchor: items.length ? 0 : null });

const counted = (n: number, word: string) => `${formatCount(n)} ${word}${n === 1 ? "" : "s"}`;

/** The status line: one file's offset and size in hex; one folder's counts; several, counted; none, the open folder.
 *  `offsets` false: an extracted folder's file has no offset (its stand-in is not shown). */
export function statusOf(nodes: FolderNode[], folder: number, items: Item[], sel: Selection, offsets = true): string {
  const chosen = items.filter((i) => sel.keys.has(keyOf(i)));
  const folderText = (n: FolderNode) => `${counted(n.folders, "folder")}, ${counted(n.files, "file")}`;
  const here = nodes[folder];
  if (chosen.length === 0) return here ? `${pathText(nodes, folder)} · ${folderText(here)}` : "";
  const [one] = chosen;
  if (chosen.length === 1 && one?.kind === "f")
    return [one.row.name, offsets && `offset ${hex(one.row.offset)}`, `size ${hex(one.row.size)} (${counted(one.row.size, "byte")})`, one.row.mark].filter(Boolean).join(" · ");
  if (chosen.length === 1 && one?.kind === "d") return `${nodes[one.node]!.name} · ${folderText(nodes[one.node]!)}`;
  const files = chosen.flatMap((i) => (i.kind === "f" ? [i.row] : []));
  const folders = chosen.length - files.length;
  const bytes = files.reduce((n, r) => n + r.size, 0);
  const parts = [folders ? counted(folders, "folder") : "", files.length ? counted(files.length, "file") : "", `${hex(bytes)} bytes (${formatCount(bytes)})`];
  return `${formatCount(chosen.length)} selected: ${parts.filter(Boolean).join(", ")}`;
}

/** Each folder's files, its own and all its folders'. Folders come before their own, so one pass from the end
 *  adds each total into its parent's. */
export function totalsOf(nodes: FolderNode[]): number[] {
  const totals = nodes.map((n) => n.files);
  for (let i = nodes.length - 1; i > 0; i--) {
    const parent = nodes[i]!.parent;
    if (parent !== null) totals[parent]! += totals[i]!;
  }
  return totals;
}

/** Whether the dropped `path` is a folder an old client's files were extracted to: one named `Data`, as each is. */
export const isDataFolder = (path: string): boolean => /(^|[\\/])data[\\/]?$/i.test(path);

/** Where files dropped on the window go first: each old client opens, one per folder; with none among them
 *  and nothing being typed or answered (`busy`), the rest go to the client view in front (`front`, its archive id), which
 *  links or imports what it takes. `view` null: they go on as on any other page. */
export function dropRoute(paths: string[], front: number | null, busy: boolean): { clients: string[]; others: string[]; view: number | null } {
  const clients = clientPaths(paths);
  return { clients, others: paths.filter((p) => !clientPath([p])), view: clients.length || busy ? null : front };
}

/** What the client's view did not take: folders named Data open as extracted folders; the rest open as tables
 *  or are named as left out. */
export function afterView(rest: string[]): { folders: string[]; left: string[] } {
  const folders = rest.filter(isDataFolder);
  return { folders, left: rest.filter((p) => !folders.includes(p)) };
}

/** What Enter or a double-click says on a file no viewer opens; null when one does (`hint` is the editor's tooltip). */
export const noViewer = (name: string, hint: string | undefined): string | null =>
  hint ? null : `No viewer opens ${name} yet; the inspector beside the list shows its bytes.`;
