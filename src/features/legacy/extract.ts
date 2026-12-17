// The extract dialog's rules: what is selected goes as folders and files, the dialog's first choice,
// and its words. Pure: no React, no Tauri.
import type { Item, Selection } from "./tree.ts";
import { keyOf } from "./tree.ts";
import { formatCount } from "../../lib/format.ts";

/** The selected entries and folders (each folder with all it holds). */
export interface Chosen {
  files: number[];
  folders: number[];
}

/** How many copies left out are named. */
const NAMED = 5;

const counted = (n: number, word: string) => `${formatCount(n)} ${word}${n === 1 ? "" : "s"}`;

/** The selected items of the open folder, as entries and folders, in the list's order. */
export function chosenOf(items: Item[], sel: Selection): Chosen {
  const picked = items.filter((i) => sel.keys.has(keyOf(i)));
  return {
    files: picked.flatMap((i) => (i.kind === "f" ? [i.row.index] : [])),
    folders: picked.flatMap((i) => (i.kind === "d" ? [i.node] : [])),
  };
}

/** The dialog opens on what is selected (all when nothing is), and never decrypts unless asked. */
export const firstChoice = (chosen: Chosen): { scope: "all" | "selected"; decrypt: boolean } => ({
  scope: chosen.files.length + chosen.folders.length > 0 ? "selected" : "all",
  decrypt: false,
});

/** "2 files and 1 folder with all it holds". */
export function scopeText(chosen: Chosen): string {
  const { files, folders } = chosen;
  const parts = [files.length ? counted(files.length, "file") : "", folders.length ? counted(folders.length, "folder") : ""].filter(Boolean);
  const holds = folders.length === 0 ? "" : folders.length === 1 ? " with all it holds" : " with all they hold";
  return parts.join(" and ") + holds;
}

/** "1,234 of 24,633 files (5%)", from the job's progress. */
export function progressText(job: { done: number; total: number } | undefined): string {
  if (!job?.total) return "Starting…";
  return `${formatCount(job.done)} of ${formatCount(job.total)} files (${Math.floor((job.done / job.total) * 100)}%)`;
}

/** The earlier copies of a path held twice, which are not written; null when there are none. */
export function leftOutText(names: string[]): string | null {
  if (names.length === 0) return null;
  const more = names.length > NAMED ? ` and ${formatCount(names.length - NAMED)} more` : "";
  return `Left out, as the game reads a later copy of the same path: ${names.slice(0, NAMED).join(", ")}${more}`;
}

/** The local date and time an extraction's folder is named by: `2026-12-11 14.05.33` (a file name holds no `:`). */
export function localStamp(d: Date): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}.${two(d.getMinutes())}.${two(d.getSeconds())}`;
}
