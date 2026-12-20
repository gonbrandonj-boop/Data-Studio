// The commands that open an old client directly, without a project, extract its files and open
// a folder of them.

import { invoke } from "@tauri-apps/api/core";
import type { ArchiveView, CutOff, FormatCategory, KeptFile } from "../api";
import type { ClientChanges } from "./editApi";

/** A client's format profile: the named rules its files are read and written by, and its rule for each format the
 *  two profiles read differently. */
export interface ClientProfile {
  id: "ep4-6" | "ep8";
  name: string;
  differences: { format: string; rule: string }[];
}

/** What the client tree's header shows of an opened client (`ArchiveView.client`). */
export interface ClientFacts {
  /** Its place's id: the name of its work folder in the local profile. */
  place: string;
  /** Its folder's name, which names its tabs. */
  name: string;
  /** The number after `SAH`: 0 in EP4 to EP6, 1 in EP8. */
  version: number;
  /** Its format profile; `null` when its index holds a number no known client has. */
  profile: ClientProfile | null;
  /** The game's EP8 mode its names were keyed with, when they were. */
  keyed: number | null;
  files: number;
  folders: number;
  safBytes: number;
  /** The SHA-256 of data.sah as read when it opened: every view shows that reading. Of an extracted folder, of its
   *  listing. */
  indexSha256: string;
  /** An extracted folder shown as its client: no data.sah, data.saf or offsets; `safBytes` is its files'. */
  folder: boolean;
  /** What the header says of an extracted folder inside a client's folder. */
  note: string | null;
  /** The files an extracted folder's view leaves out, and the first of their names. */
  leftOut: number;
  leftOutNames: string[];
  /** Saves into the folder a studio ended while they wrote, put right as it opened. */
  cutOff: CutOff[];
  /** What a folder's first open says once of the listing Make patch counts its changes from. */
  baseTaken: string | null;
}

/** A client, or a folder of its extracted files, opened before; `gone` says why it does not open any more. */
export interface RecentPlace {
  id: string;
  kind: "client" | "folder";
  /** Its data.sah, or the folder. */
  path: string;
  /** Its folder's name. */
  name: string;
  openedMs: number;
  indexSha256: string;
  safBytes: number;
  gone: string | null;
}

/** One folder of a client's tree; the root (`Data`) comes first, every folder before its own folders. */
export interface FolderNode {
  parent: number | null;
  name: string;
  /** The name's bytes in hex when one is not plain ASCII or is a `?`. */
  nameBytes: string | null;
  folders: number;
  files: number;
  /** Its files are the entries `first` to `first + files - 1`. */
  first: number;
}

/** One file of a folder. */
export interface ClientRow {
  index: number;
  /** The file name, without its folder. */
  name: string;
  nameBytes: string | null;
  size: number;
  /** Where its bytes start in data.saf. */
  offset: number;
  extension: string;
  formatId: string;
  category: FormatCategory;
  /** Why the game does not read this file by its name, when it does not. */
  mark: string | null;
}

/** An extraction that started: its job, the new `Data` folder it writes, and the copies it leaves out. */
export interface Extracting {
  jobId: number;
  folder: string;
  /** The entries the job goes through. */
  files: number;
  leftOut: string[];
}

export const legacyApi = {
  /** Opens the client whose data.sah, data.saf or data.spk is `path` (or the one open there), and keeps it as a place. */
  open: (path: string) => invoke<ArchiveView>("legacy_open", { path }),
  places: () => invoke<RecentPlace[]>("legacy_places"),
  tree: (id: number) => invoke<FolderNode[]>("legacy_tree", { id }),
  folder: (id: number, folder: number) => invoke<ClientRow[]>("legacy_folder", { id, folder }),
  /** Extracts the client's `files` and `folders` (all of it when both are empty) into a new folder in `dest`, named by
   *  the local time `at` (`localStamp`). */
  extract: (id: number, files: number[], folders: number[], dest: string, decrypt: boolean, at: string) =>
    invoke<Extracting>("legacy_extract", { id, files, folders, dest, decrypt, at }),
  /** Opens a folder of extracted files in the client view, or the one open there; its work is kept in its
   *  place. */
  openFolder: (path: string, episode8?: boolean) => invoke<ArchiveView>("legacy_open_folder", { path, episode8: episode8 ?? null }),
  /** The open extracted folder `id` listed again as it is now, under the same id. */
  /** With `episode8`, the folder keeps that episode from now on. `follow`, the places of the files its
   *  tabs show; the answer has each one's place now, by its name, or null when it is gone. `notKept`: why the episode
   *  asked for was not kept, the folder listed again all the same. */
  refresh: (id: number, episode8: boolean | undefined, follow: number[]) =>
    invoke<{ archive: ArchiveView; follow: (number | null)[]; notKept: string | null }>("legacy_refresh", { id, episode8, follow }),
  /** The files the saves of the open extracted folder `id` replaced or removed, with `find` in their names. */
  kept: (id: number, find: string) => invoke<{ files: KeptFile[]; total: number; project: string }>("legacy_kept", { id, find }),
  /** The kept `file` put back into the open extracted folder `id`, as a change that waits for Save. */
  putBack: (id: number, seen: string, file: KeptFile) => invoke<ClientChanges>("legacy_put_back", { id, seen, file }),
};
