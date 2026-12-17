// The words of the Format control of a client's clip, effect, mesh or cloak.
import type { FormatWords } from "../table/formatWords";

/** The files with more than one form (file_format.rs `Kind::of`); for a .3DC, only as its path reads it. */
export const hasForms = (name: string) => /\.(ani|eft|seff|3dc)$/i.test(name);

export const FILE_WORDS: FormatWords = {
  thing: "file",
  here: "Adds a Replace of this file to the client's change list",
  none: "This file has no other format.",
  ask: "The change goes into the client's change list, where Undo takes it back, and data.saf is not written until you save the list. Cancel changes nothing.",
};

/** The message after the change: the form, what it filled in (nothing asked about that), and how the client plays it. */
export function changedText(name: string, label: string, done: { filled: string[]; notes: string[] }): string {
  const filled = done.filled.length ? ` Filled in: ${done.filled.join("; ")}.` : "";
  return [`${name} is now ${label}, as one change in the client's change list: saving the list puts it into data.saf, Undo there takes it back.${filled}`, ...done.notes].join(" ");
}
