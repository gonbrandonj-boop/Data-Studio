// The change list of an old client opened directly: imports, replacements, renames, deletes and new
// folders, each kept at once in the client's place, with its own copy of every new file, until a save puts them into
// data.sah and data.saf. Every change names the files and folders of the index its view shows (`seen`).

import { invoke } from "@tauri-apps/api/core";
import type { ViewSaved } from "./iconPicture";
import { create } from "zustand";
import type { ArchiveView, IconCell } from "../api";
import { useChanges } from "./changeLists";
import { useApp } from "../../stores/app";
import { openOver } from "../../features/legacy/changes";
import { iconChanges } from "../../features/table/atlases";
import { useIconChanges } from "../../features/table/iconSource";

type ChangeKind = "add" | "replace" | "renameFile" | "renameFolder" | "deleteFile" | "deleteFolder" | "createFolder";

export interface ChangeRow {
  id: number;
  kind: ChangeKind;
  text: string;
  /** Why it no longer finds its file or folder in data.sah: the save waits until it is undone. */
  lost: string | null;
  /** What else its Undo takes back: earlier changes its group took the place of; Undo asks first. */
  also?: string | null;
  /** Saved with the linked server's file as one paired save; Undo asks first. */
  paired?: { server: string; kept: string } | null;
}

export interface ClientChanges {
  archiveId: number;
  /** The index the list's entries are numbered by: the client's as it is open. */
  indexSha256: string;
  rows: ChangeRow[];
  /** Why the last save was refused, or what finding the list again in another index did. */
  refused: string | null;
  /** What a save that ended before it finished left beside the client. */
  leftovers: string[];
  /** The bytes of the new files the list holds. */
  bytes: number;
  /** What the change just made did beyond itself: the earlier changes it took the place of. */
  note: string | null;
  /** The entries the change just made gives new bytes (a Replace, an Import over a file the client has). */
  replaced: number[];
}

interface ImportFile {
  from: string;
  /** Where it goes, below Data. */
  path: string;
  /** A file of that name is in the client: it is replaced unless the user says not to. */
  replaces: boolean;
}

export interface ImportPlan {
  folder: string;
  files: ImportFile[];
  /** Imported folders the client has already: their contents are merged. */
  merges: string[];
  /** Imported folders that hold no file: each is made, empty. */
  empty: string[];
  leftOut: number;
  leftOutNames: string[];
  /** New files Episode 8's game could not tell from another one, each in words. */
  alike: string[];
  /** What the plan was made of: the import refuses when the chosen files differ from it by then. */
  token: string;
}

interface SaveOutcome {
  saved: boolean;
  message: string;
  /** The client as it is open now; null when it did not open again. */
  archive: ArchiveView | null;
  changes: ClientChanges | null;
}

/** What replacing one icon of a sheet did (icon_sheet.rs): the change list, the sheet, the icon's size there and what
 *  the sheet's form dropped of the picture. */
export interface IconReplaced {
  client: ClientChanges;
  sheet: string;
  width: number;
  height: number;
  notes: string[];
}

/** A file (its entry) or a folder (its place in the tree). */
type Target = { file: number } | { folder: number };

export const editApi = {
  changes: (id: number) => invoke<ClientChanges>("legacy_changes", { id }),
  importPlan: (id: number, seen: string, folder: number, paths: string[]) => invoke<ImportPlan>("legacy_import_plan", { id, seen, folder, paths }),
  import: (id: number, seen: string, folder: number, paths: string[], skip: string[], token: string) => invoke<ClientChanges>("legacy_import", { id, seen, folder, paths, skip, token }),
  replace: (id: number, seen: string, entry: number, file: string) => invoke<ClientChanges>("legacy_replace", { id, seen, entry, file }),
  rename: (id: number, seen: string, target: Target, name: string) => invoke<ClientChanges>("legacy_rename", { id, seen, target, name }),
  delete: (id: number, seen: string, files: number[], folders: number[]) => invoke<ClientChanges>("legacy_delete", { id, seen, files, folders }),
  createFolder: (id: number, seen: string, folder: number, name: string) => invoke<ClientChanges>("legacy_create_folder", { id, seen, folder, name }),
  undo: (id: number, change: number, paired?: "both" | "client") => invoke<ClientChanges>("legacy_undo", { id, change, paired }),
  save: (id: number, seen: string, at: string) => invoke<SaveOutcome>("legacy_save", { id, seen, at }),
  /** One icon of its sheet replaced by the picture file `picture`: one Replace of the sheet in the change list. */
  iconReplace: (archiveId: number, cell: IconCell, picture: string, seen: string | null) => invoke<IconReplaced>("legacy_icon_replace", { archiveId, cell, picture, seen }),
  /** One icon replaced by a picture taken of a model: `rgba`, `side` pixels square. Kept as `iconReplace` keeps a file's. */
  iconFromView: (archiveId: number, cell: IconCell, side: number, rgba: Uint8ClampedArray, seen: string | null) =>
    invoke<IconReplaced>("legacy_icon_from_view", { archiveId, cell, side, rgba: Array.from(rgba), seen }),
  /** The sheet an icon is in as the client has it now, its change list's files among them: a PNG. */
  iconSheet: (archiveId: number, cell: Pick<IconCell, "file" | "fallback">) => invoke<ArrayBuffer>("legacy_icon_atlas", { archiveId, file: cell.file, fallback: cell.fallback }),
  /** A model's view, `side` pixels square and see-through around the model, written as a PNG to `file` (view_png.rs). */
  viewPng: (side: number, rgba: Uint8ClampedArray, file: string) => invoke<ViewSaved>("legacy_view_png", { side, rgba: Array.from(rgba), file }),
  /** One icon as it is now, written as a PNG to `file`; the PNG's size in bytes. */
  iconExport: (archiveId: number, cell: IconCell, file: string) => invoke<number>("legacy_icon_export", { archiveId, cell, file }),
};

/** Each open client's change list, by archive id (the store itself is in changeLists.ts, which startup may load). */
export { useChanges };
// The table's icons are read again when a change touches a file of the icon folder (an icon replaced, a sheet
// imported, either taken back).
useChanges.subscribe((lists) => useIconChanges.setState(Object.fromEntries(Object.entries(lists).map(([id, list]) => [id, iconChanges(list?.rows)])), true));

/** Keeps a change's answer as its client's list, and says what it did beyond itself; the tabs open on
 *  a file it gave new bytes show them, but `own`, the tab that made it and shows it already. */
export function keepChanges(view: ClientChanges, own?: string): void {
  useChanges.setState({ [view.archiveId]: view });
  if (view.note) useApp.getState().toast("info", view.note, "message");
  showAnew(view, own);
}

/** A tab open on a file the change gave new bytes shows them at once when nothing is typed in it; else the user is
 *  asked, one tab at a time, and a tab kept says that it shows the file from before. */
function showAnew(view: ClientChanges, own?: string): void {
  const { tabs, pending, reloadTab, toast, askConfirm } = useApp.getState();
  const { reload, ask } = openOver(tabs.filter((t) => t.key !== own), view.archiveId, view.replaced, pending);
  for (const t of reload) void reloadTab(t.key);
  if (reload.length) toast("info", `${reload.map((t) => t.title).join(", ")} ${reload.length === 1 ? "shows" : "show"} the new file from the change list now.`);
  const next = ([t, ...more]: typeof ask) =>
    t &&
    askConfirm({
      title: `Show the new ${t.title}?`,
      text: `${t.title} was replaced in the change list, and its tab holds typing that is not saved. Showing the new file there drops that typing; kept, the tab shows the file from before the Replace.`,
      yes: "Show the new file",
      onYes: () => {
        void reloadTab(t.key);
        next(more);
      },
      onNo: () => {
        toast("warn", `${t.title} still shows the file from before the Replace, with what was typed: close its tab and open the file again to see the new one.`, "message");
        next(more);
      },
    });
  next(ask);
}

/** What the Client root's menu, or a drop on the client's view, asks its tree to do. */
interface EditAsk {
  id: number;
  action: "importFiles" | "importFolder" | "save" | "drop";
  paths?: string[];
}

export const useEditAsk = create<{ asked: EditAsk | null }>(() => ({ asked: null }));
