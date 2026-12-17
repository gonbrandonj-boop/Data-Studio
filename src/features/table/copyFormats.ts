// The format of an open table in short words, the envelope a new .SData file can have, and which file of a copy opens.
// Pure: the Node tests load it as it is.
import type { FormatTarget, TableInfo } from "../../lib/api";
import { droppedTables, textOf } from "../../lib/droppedTables.ts";

/** `MO4` of `.MON (MO4)`, as the backend words a character file's format. */
const signatureOf = (format: string) => /^\.[A-Z]+ \((\w+)\)$/.exec(format)?.[1];

/** The header's words for the format of a file on the disk. */
export const shortFormat = ({ format }: Pick<TableInfo, "format">): string =>
  format === "Server map (.svmap)" ? ".svmap" : (/^\.SData, (Episode [^,]+)/.exec(format)?.[1] ?? signatureOf(format) ?? format);

/**
 * The file of a copy to open, or why none is. Of an Episode 8 pair that is the text file, which says the language
 * (`droppedTables`). A pair with a renamed data file is not opened: by its text file it could get another data file of the
 * folder, by its data file another language's texts, and names would be saved into those.
 */
export function copyToOpen(written: string[]): { file?: string; why?: string } {
  const text = written.find((p) => textOf(p));
  if (!text || written.some((p) => /[\\/](DB[a-z]+Data|NpcQuest)\.SData$/i.test(p))) return { file: droppedTables(written).tables[0] };
  const name = (p: string) => p.split(/[\\/]/).pop();
  return { why: `The copy was saved, but not opened: beside other files ${name(written[0]!)} could open with another language's texts. Keep the copy in a folder of its own and open ${name(text)}` };
}

/**
 * The Encrypted / Not encrypted choice of a new .SData file: the key the user's choice is kept by, and whether it is
 * encrypted by default. Null where the output has no such choice: another format,
 * Episode 8's BinarySData, or a change into a client, whose Replace keeps the entry's envelope.
 */
export function envelopeChoice(target: Pick<FormatTarget, "id" | "sealed">, intoClient: boolean): { key: string; sealed: boolean } | null {
  return intoClient || target.sealed === null ? null : { key: target.id, sealed: target.sealed };
}
