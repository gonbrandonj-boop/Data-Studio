// Check client's words: its progress, its sums and how much of a long group shows. Pure: no React,
// no Tauri.
import type { ClientCheck, Group } from "../../lib/legacy/checkApi.ts";
import type { AssetsSummary } from "../../lib/legacy/assetsApi.ts";
import { formatCount } from "../../lib/format.ts";

/** The most files of one group listed; the rest are counted. */
export const LISTED = 200;

/** "Checking 1,234 of 48,119 files (2%)". */
export function checkProgressText(job: { done: number; total: number } | undefined): string {
  if (!job?.total) return "Reading the client's index…";
  return `Checking ${formatCount(job.done)} of ${formatCount(job.total)} files (${Math.floor((job.done / job.total) * 100)}%)`;
}

const filesIn = (groups: Group[]) => groups.reduce((n, g) => n + g.files.length, 0);

/** "48,119 files: 47,500 fine, 30 flagged, 589 not checked" (a file may be flagged for two reasons). */
export function checkSums(check: ClientCheck): string {
  return `${formatCount(check.files)} files: ${formatCount(check.fine)} fine, ${formatCount(filesIn(check.flagged))} flagged, ${formatCount(filesIn(check.notChecked))} not checked`;
}

/** "4,543 file names stand in more than one folder; 353 of them have a file in a folder a map's files are read from",
 *  or null when no name does. They are not counted as flagged. */
export function sameNamesText(check: Pick<ClientCheck, "sameNames">): string | null {
  const { names, byMaps } = check.sameNames;
  if (names === 0) return null;
  return `${formatCount(names)} file ${names === 1 ? "name stands" : "names stand"} in more than one folder; ${formatCount(byMaps)} of them ${byMaps === 1 ? "has" : "have"} a file in a folder a map's files are read from`;
}

/** One folder the game reads a kind of file from, as the index found it in this client: `folder` as the readers name
 *  it, `spelled` as the client writes it (every spelling when it has more than one; "not in this client" when none). */
export interface FolderLine { folder: string; spelled: string; files: number; missing: boolean }

/** The index's folders, in its order. A folder the client spells in several ways lists each with its files. */
export function folderLines(index: Pick<AssetsSummary, "categories">): FolderLine[] {
  return index.categories.map((c) => ({
    folder: c.folder,
    spelled: c.spellings.length === 0 ? "not in this client" : c.spellings.length === 1 ? c.spellings[0]!.path : c.spellings.map((s) => `${s.path} (${formatCount(s.files)})`).join(", "),
    files: c.files,
    missing: c.spellings.length === 0,
  }));
}

/** "40,122 files; 32,960 of them in the 21 folders the game reads a map's and a creature's files from". */
export function foldersText(index: Pick<AssetsSummary, "files" | "categories">): string {
  const inFolders = index.categories.reduce((n, c) => n + c.files, 0);
  return `${formatCount(index.files)} files; ${formatCount(inFolders)} of them in the ${formatCount(index.categories.length)} folders the game reads a map's and a creature's files from`;
}

/** "and 1,234 more", for the files of `group` past [`LISTED`]; null when all show. */
export function moreText(group: Group): string | null {
  const more = group.files.length - LISTED;
  return more > 0 ? `and ${formatCount(more)} more` : null;
}
