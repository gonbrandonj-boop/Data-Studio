// "Save a changed copy" of a data.spk (Rust `legacy/spk_copy.rs`): what a folder compared with it holds, in words,
// and what a save may be started with. Pure: no React, no Tauri.
import { formatBytes, formatCount } from "../format.ts";

export interface SpkFile { name: string; bytes: number; /** The size the data.spk's file has; absent for a file it does not have. */ was: number | null }
export interface SpkReview {
  folder: string;
  changed: number; changedBytes: number; changedLarge: number; changedShown: SpkFile[];
  added: number; addedBytes: number; addedLarge: number; addedShown: SpkFile[];
  same: number; absent: number; leftOut: number; pieceSize: number;
}
export interface Comparing { archiveId: number; done: number; total: number }

/** What a copy saved by the studio is, until one has run in the game. */
export const UNTRIED = "A data.spk saved by the studio has not been tried in the game yet. The original is never changed: keep it.";

const files = (n: number): string => `${formatCount(n)} ${n === 1 ? "file" : "files"}`;

/** The comparison in a sentence or two. */
export function summary(r: SpkReview): string {
  const known = r.changed + r.same;
  if (known === 0)
    return r.added === 0
      ? "This folder holds no file the studio can take."
      : `None of this folder's ${files(r.added)} is a file of this data.spk. Choose the folder that holds its files: the Data folder of an extraction, with Item, Character and the others in it.`;
  const parts = [
    `${files(r.changed)} of the folder ${r.changed === 1 ? "differs" : "differ"} from the data.spk`,
    `${formatCount(r.same)} ${r.same === 1 ? "is" : "are"} the same`,
    r.added > 0 && `${formatCount(r.added)} ${r.added === 1 ? "is" : "are"} not in it`,
  ].filter(Boolean);
  const stay = r.absent > 0 ? ` ${files(r.absent)} of the data.spk ${r.absent === 1 ? "is" : "are"} not in the folder and ${r.absent === 1 ? "stays" : "stay"} as ${r.absent === 1 ? "it is" : "they are"}.` : "";
  const out = r.leftOut > 0 ? ` ${files(r.leftOut)} of the folder ${r.leftOut === 1 ? "is" : "are"} never taken (keys, temporary files, names the game cannot ask for).` : "";
  return `${parts.join(", ")}.${stay}${out}`;
}

/** How many of the files a save would take may pack above the piece size. */
export const largeOf = (r: SpkReview, addNew: boolean): number => r.changedLarge + (addNew ? r.addedLarge : 0);

/** What is said of files that may pack above the piece size, before the user agrees to keep them in one piece. */
export function largeWords(count: number, pieceSize: number): string {
  return `${files(count)} ${count === 1 ? "is" : "are"} larger than ${formatBytes(pieceSize)} and may still be after packing. The game's own packer cuts such a file in pieces; the studio cannot make pieces, because how the game unlocks one is not known, and keeps the file in one piece instead. This is the part most in need of a try in the game.`;
}

/** Why a save cannot start now, or nothing when it can. */
export function blocked(r: SpkReview | null, dest: string | null, addNew: boolean, wholeOk: boolean): string | null {
  if (!r) return "Compare a folder first";
  const taken = r.changed + (addNew ? r.added : 0);
  if (taken === 0) return r.added > 0 ? "No file differs. Tick the box to add the files the data.spk does not have" : "No file of the folder differs from the data.spk";
  if (largeOf(r, addNew) > 0 && !wholeOk) return "Agree to keep the large files in one piece, or take them out of the folder";
  if (!dest) return "Choose where the copy is saved";
  return null;
}

/** A file of the list: its size, and what it was. */
export function fileWords(f: SpkFile): string {
  return f.was === null ? `${formatBytes(f.bytes)}, new` : f.was === f.bytes ? `${formatBytes(f.bytes)}, same size` : `${formatBytes(f.bytes)}, was ${formatBytes(f.was)}`;
}

/** The name a copy is offered under. */
export const COPY_NAME = "data.spk";
