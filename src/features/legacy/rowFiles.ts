// What the dialog renaming a row's files sends and says, pure.

import type { RowFile, RowFiles } from "../../lib/legacy/mlxApi";

/** The files the dialog renames, each with its new name, of the `names` typed in the files' order: one left as it was or
 *  empty is not sent. */
export function renameOf(files: RowFiles, names: string[]): [string, string][] {
  return files.files.flatMap(({ named }, i) => {
    const typed = names[i]?.trim();
    return typed && typed !== named.name ? [[named.path, typed] as [string, string]] : [];
  });
}

/** A file's lines: its path, whether the client has it, the rows that follow it, what else names it. */
export function rowFileLines(f: RowFile): string[] {
  const lines = [f.held ? f.named.path : `${f.named.path} is not in this client: there is no file to rename.`];
  if (f.follow.length > 1) lines.push(`Rows ${f.follow.join(", ")} of this list name it: they all follow the new name.`);
  // A list not looked at (new in the change list, or not read) has no rows: its words say so.
  for (const u of f.others) lines.push(u.rows.length ? `Also named by ${u.words}: those keep the old name.` : u.words);
  if (f.mask) {
    lines.push(`Its colour mask ${f.mask.path} is renamed with it: the game finds it by the texture's name.`);
    for (const u of f.mask.others) lines.push(`The mask is also used by ${u.words}: there the game finds no mask then.`);
  }
  return lines;
}
