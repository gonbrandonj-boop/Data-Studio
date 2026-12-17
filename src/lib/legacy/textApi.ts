// The text editor and hex view of an old client's files: a file in data.saf (its entry)
// or one beside data.sah (its name, the "Client folder"). A file in data.saf saves into the change list; one beside
// data.sah is written in place, the old one kept in the client's place first.

import { invoke } from "@tauri-apps/api/core";
import type { ClientChanges } from "./editApi";

/** A file in data.saf, or one beside data.sah, or one of the old server's Data folder linked to the client (its full
 *  path). */
export type TextAt = { entry: number } | { root: string } | { server: string };

/** A file beside data.sah. */
export interface RootFile {
  name: string;
  size: number;
  /** It opens as text; every file opens in hex. */
  text: boolean;
}

export interface TextFile {
  /** Its path in words: `Data\…` or the name beside data.sah. */
  name: string;
  text: string;
  /** Its encoding in words: a byte order mark's, else the code page's. */
  encoding: string;
  /** The client's code page it was read with (its label): a save after the client's code page changed is refused. */
  page: string;
  /** Why it opens read only; null when it can be saved. */
  readOnly: string | null;
  /** The bytes shown: a save of a file that changed since is refused. */
  sha256: string;
  /** The index the client showed: a save into the change list from another is refused. */
  seen: string;
  /** It shows its copy in the change list, not the client's file. */
  staged: boolean;
  size: number;
}

/** What a tab showed of its file; a save over anything else is refused (the encoding and code page
 *  too). */
export type Shown = Pick<TextFile, "seen" | "sha256" | "encoding" | "page">;

interface TextSaved {
  /** The bytes now: the file as saved. */
  sha256: string;
  message: string;
  /** The change list, for a file in data.saf. */
  changes: ClientChanges | null;
}

interface HexPage {
  size: number;
  offset: number;
  /** The page's bytes as hex digits. */
  hex: string;
}

export const textApi = {
  rootFiles: (id: number) => invoke<RootFile[]>("legacy_root_files", { id }),
  open: (id: number, file: TextAt) => invoke<TextFile>("legacy_text_open", { id, file }),
  save: (id: number, file: TextAt, shown: Shown, text: string, stamp: string) => invoke<TextSaved>("legacy_text_save", { id, file, shown, text, stamp }),
  hexPage: (id: number, file: TextAt, offset: number) => invoke<HexPage>("legacy_hex_page", { id, file, offset }),
};
