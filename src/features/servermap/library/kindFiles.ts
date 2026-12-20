// Each kind's files of a client, below the kind's folder (library.ts KINDS): the Place panel's lists, and the files a
// paste from another map is checked against.

import { legacyApi, type ClientRow } from "../../../lib/legacy/openApi";
import { folderOf, foldersUnder } from "../../../lib/legacy/mapEditApi";
import { fileFits, type Kind } from "./library";

/** Each kind's files below its folder, read once for the client while the studio runs. shortcut: a file staged into
 *  the folder later is not listed until the studio starts again; read again on the client's change list if that bites. */
const filesOf = new Map<string, Promise<{ name: string; entry: number }[] | null>>();
export function kindFiles(archiveId: number, kind: Kind): Promise<{ name: string; entry: number }[] | null> {
  const key = `${archiveId}:${kind.folder}:${kind.source}`;
  let files = filesOf.get(key);
  if (!files) {
    files = (async () => {
      const nodes = await legacyApi.tree(archiveId), at = kind.folder ? folderOf(nodes, kind.folder) : null;
      if (at === null) return null;
      const folders = foldersUnder(nodes, at);
      const rows = await Promise.all(folders.map(async (f) => (await legacyApi.folder(archiveId, f.index)).map((r: ClientRow) => ({ row: r, name: f.path ? `${f.path}\\${r.name}` : r.name }))));
      return rows.flat().filter((r) => !r.row.mark && fileFits(r.row, kind.source)).map((r) => ({ name: r.name, entry: r.row.index }));
    })();
    files.catch(() => filesOf.delete(key));
    filesOf.set(key, files);
  }
  return files;
}

/** Reads `kind`'s files again at the next asking: a model was imported into its folder. */
export const forgetFiles = (archiveId: number, kind: Kind): void => void filesOf.delete(`${archiveId}:${kind.folder}:${kind.source}`);
