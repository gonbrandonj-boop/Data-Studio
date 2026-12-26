// What a save of a client's table says. Loaded only when such a table is saved, so the startup chunk holds none of its
// words.

/**
 * What a save of the client's table `title` says: it waits in that client's change list, and data.sah and data.saf get it
 * when the list is saved. `files`: the files an Episode 8 table saved as one change, its data file and its text files,
 * each named. A save the client holds already (its warning says "nothing was added") is not in the list. `folder`: the
 * client is an extracted folder, which has no data.sah: its own files get the change.
 */
export function savedIntoClient(title: string, size: string, files: string[] = [], warnings: { message: string }[] = [], folder = false): string {
  const names = files.length ? files : [title.split(/[\\/]/).pop()];
  const listed = names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0];
  if (warnings.some((w) => /nothing was added to the change list/.test(w.message))) return `${listed} was not added.`;
  const together = names.length > 1 ? " as one change, which one Undo takes back" : "";
  return `Saved ${listed} in the client's change list${together} (${size}, verified by decoding it again). ${folder ? "The folder's files get" : "data.sah and data.saf get"} ${names.length > 1 ? "them" : "it"} when you save the list.`;
}
