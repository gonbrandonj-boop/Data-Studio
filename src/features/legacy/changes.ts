// The change list's rules: what an import asks and keeps, why Save cannot run and its question, a
// rename's warning, the one item Rename and Replace work on, and the open folder found again after a save. Pure: no
// React, no Tauri.
import type { ChangeRow, ClientChanges, ImportPlan } from "../../lib/legacy/editApi";
import type { FolderNode } from "../../lib/legacy/openApi";
import type { Confirm, Tab } from "../../stores/app";
import type { Item, Selection } from "./tree.ts";
import { keyOf, pathTo } from "./tree.ts";
import { formatBytes, formatCount } from "../../lib/format.ts";

/** How many files left out are named. */
const NAMED = 5;

const counted = (n: number, word: string) => `${formatCount(n)} ${word}${n === 1 ? "" : "s"}`;

/** A rename's warning. */
export const RENAME_NOTE =
  "Tables and other files that name it keep its old name: the game looks for that name until they are changed too.";

/** The files an import leaves as the client has them: those of a name the client has that the user said not to replace
 *  (`replace[from]` false). Every other one is replaced. */
export const keptOf = (plan: ImportPlan, replace: Record<string, boolean>): string[] =>
  plan.files.filter((f) => f.replaces && replace[f.from] === false).map((f) => f.from);

/** The import's one question: "3 files into Data: 2 replace files of the same name; Data\Effect is there already: its
 *  contents are merged." */
export function importText(plan: ImportPlan, replace: Record<string, boolean>): string {
  const kept = keptOf(plan, replace).length;
  const going = plan.files.length - kept;
  const replacing = plan.files.filter((f) => f.replaces).length - kept;
  const parts = [
    replacing ? `${formatCount(replacing)} replace${replacing === 1 ? "s a file" : " files"} of the same name` : "",
    kept ? `${formatCount(kept)} ${kept === 1 ? "is" : "are"} kept as the client has ${kept === 1 ? "it" : "them"}` : "",
    ...plan.merges.map((m) => `${m} is there already: its contents are merged`),
  ].filter(Boolean);
  const what = [going || !plan.empty.length ? counted(going, "file") : "", plan.empty.length ? counted(plan.empty.length, "empty folder") : ""];
  return `${what.filter(Boolean).join(" and ")} into ${plan.folder}${parts.length ? `: ${parts.join("; ")}` : ""}.`;
}

/** The files a folder's import leaves out, in words; null when there are none. */
export function leftOutNote(plan: ImportPlan): string | null {
  if (!plan.leftOut) return null;
  const named = plan.leftOutNames.slice(0, NAMED).join(", ");
  const more = plan.leftOut > NAMED ? ` and ${formatCount(plan.leftOut - NAMED)} more` : "";
  return `${counted(plan.leftOut, "file")} ${plan.leftOut === 1 ? "is" : "are"} left out: a name the game cannot read, a link out of the folder, or the studio's own file (${named}${more}).`;
}

/** Why Save cannot run now, or null; `openFiles`: the client's files open in tabs; `extracted`: an extracted folder's
 *  view. */
export function saveWhy(view: ClientChanges | undefined, openFiles: number, extracted = false): string | null {
  if (!view) return "The change list is being read";
  if (!view.rows.length) return "There are no changes to save";
  const lost = view.rows.filter((r) => r.lost).length;
  if (lost) return `${counted(lost, "change")} no longer find${lost === 1 ? "s its file" : " their files"} or folder${lost === 1 ? "" : "s"} in ${extracted ? "the folder" : "data.sah"}: undo ${lost === 1 ? "it" : "them"} first`;
  if (openFiles) return `Close this client's ${counted(openFiles, "file")} open in tabs first: a save numbers its files anew`;
  return null;
}

/** Save's question; `at` names the index kept from before; `extracted`: an extracted folder's view. */
export const saveText = (view: ClientChanges, at: string, extracted = false): string =>
  extracted
    ? `${counted(view.rows.length, "change")} ${view.rows.length === 1 ? "goes" : "go"} into the folder. Each file Save replaces or removes is kept first in the studio's own folder for it, under “Kept files…”. Close the game and other programs using these files first.`
    : `${counted(view.rows.length, "change")} ${view.rows.length === 1 ? "goes" : "go"} into data.sah and data.saf. data.saf grows by up to ${formatBytes(view.bytes)} at its end; data.sah is written anew, and the one from before is kept beside it as data.sah.before-${at}. Close the game and the old tools on this client first.`;

/** The names from Data down to `folder`. */
export const namesTo = (nodes: FolderNode[], folder: number): string[] => pathTo(nodes, folder).map((i) => nodes[i]!.name);

/** The folder whose names from Data down are `names`, else Data: at each step the later of those of exactly that name,
 *  else the later of those the game folds alike, as the back end finds a file (`find_file`). */
export function findFolder(nodes: FolderNode[], names: string[]): number {
  const fold = (s: string) => s.replace(/[a-z]/g, (c) => c.toUpperCase());
  let at = 0;
  for (const name of names.slice(1)) {
    const children = nodes.flatMap((n, i) => (n.parent === at ? [i] : []));
    const next = children.findLast((i) => nodes[i]!.name === name) ?? children.findLast((i) => fold(nodes[i]!.name) === fold(name));
    if (next === undefined) return 0;
    at = next;
  }
  return at;
}

/** The one item selected, for Rename and Replace; null unless exactly one is. */
export function oneTarget(nodes: FolderNode[], items: Item[], sel: Selection): { file: number; name: string } | { folder: number; name: string } | null {
  if (sel.keys.size !== 1) return null;
  const item = items.find((i) => sel.keys.has(keyOf(i)));
  if (!item) return null;
  return item.kind === "f" ? { file: item.row.index, name: item.row.name } : { folder: item.node, name: nodes[item.node]?.name ?? "" };
}

/** The index hash the tree's actions carry: the one its folders and files were read from, and only while that is the
 *  client's index; null (no action runs) while the tree is read again after a save, or when that read failed. */
export const editSeen = (treeSha: string | null, sha: string): string | null => (treeSha !== null && treeSha === sha ? treeSha : null);

/** Whether an ask from the Client root's menu or a drop can run now: never while the tree is read again (`seen`
 *  null), and Save only once the change list is read. */
export const askRuns = (action: "importFiles" | "importFolder" | "save" | "drop", view: ClientChanges | undefined, seen: string | null): boolean =>
  seen !== null && (action !== "save" || view !== undefined);

/** I-a: the hash the tree's actions carry, and why they are off. They run only once the tree (`treeSha`)
 *  and the open folder's listing (`listed`) were both read from the client's index `sha`: old rows never go out with a
 *  new hash. A read that failed (`failed`) keeps every action off, and says so. */
export function treeEdits(treeSha: string | null, listed: { folder: number; sha: string } | null, folder: number, sha: string, failed: string | null): { seen: string | null; why: string | null } {
  const seen = editSeen(treeSha, sha);
  if (seen !== null && listed?.folder === folder && listed.sha === sha) return { seen, why: null };
  if (failed) return { seen: null, why: `The client's folders could not be read (${failed}): nothing is changed until they are. Open the client again` };
  return { seen: null, why: seen === null ? "The client's folders are being read again after its index changed: wait until they show" : "The folder's files are being read: wait until they show" };
}

/** The tabs open on files of client `archiveId` that a change gave new bytes (`replaced`): shown anew
 *  at once when nothing is typed in them, else asked first (`pending`: the tabs holding typing not saved). */
export function openOver<T extends Pick<Tab, "key" | "archiveId" | "asset" | "gone">>(tabs: T[], archiveId: number, replaced: number[], pending: Readonly<Record<string, string>>): { reload: T[]; ask: T[] } {
  // A tab whose file is gone shows no file, whatever is at its old place now.
  const over = tabs.filter((t) => t.archiveId === archiveId && t.asset !== undefined && !t.gone && replaced.includes(t.asset.entry));
  return { reload: over.filter((t) => !pending[t.key]), ask: over.filter((t) => pending[t.key]) };
}

/** The Undo of a change saved with the linked server's file as one paired save asks first,
 *  naming that file and its kept copy: both files back, or the client's only. Null for any other change. */
export function pairedUndoAsk(row: ChangeRow, run: (paired?: "both" | "client") => void): Confirm | null {
  const p = row.paired;
  if (!p) return null;
  const group = row.also ? ` Undo also takes back every file saved with this change as one change, and ${row.also}.` : "";
  return {
    title: "Undo a paired save?",
    text: `This change was saved with the server's ${p.server} as one paired save. Undo both also puts that file back as it was, from its kept copy ${p.kept}, if it still holds what the save wrote. Undo the client only leaves it as saved.${group}`,
    yes: "Undo both",
    onYes: () => run("both"),
    also: { label: "Undo the client only", onClick: () => run("client") },
  };
}
