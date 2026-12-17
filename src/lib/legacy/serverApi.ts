// The old server's Data folder linked to a client: its files and folders, nothing above
// it, and one of its maps or tables made ready to open as a table file. Its texts open through `textApi` (`{ server }`).

import { invoke } from "@tauri-apps/api/core";

/** How a file opens: a .svmap in the Server maps editor, an .SData through the built-in layout, the text kinds in the
 *  text editor, the rest in hex only. */
export type Opens = "map" | "table" | "text" | "hex";

interface ServerFile {
  /** Its path in the folder, `\` between folders. */
  path: string;
  size: number;
  opens: Opens;
}

export interface ServerFiles {
  /** The Data folder, as Windows names it. */
  folder: string;
  folders: string[];
  files: ServerFile[];
  /** Files a studio save left when it did not finish (`.studio-save-<n>.tmp`, `<file>.partial`): named, never removed. */
  leftovers: string[];
  /** Folders below the top that could not be read, each with why: left out with all they hold. */
  unread: string[];
}

export const serverApi = {
  files: (id: number) => invoke<ServerFiles>("legacy_server_files", { id }),
  /** The full path to open as a table file; refused for a file outside the folder. */
  table: (id: number, path: string) => invoke<string>("legacy_server_table", { id, path }),
};
