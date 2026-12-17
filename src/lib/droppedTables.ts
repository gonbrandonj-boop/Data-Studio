/** The extensions of the files that open in the table editor. */
export const TABLE_FILES = ["sdata", "mon", "itm", "mlt", "alt", "svmap"];
export const TABLE_FILES_TEXT = ".SData, .MON, .ITM, .MLT, .ALT and .svmap files";
/** The Episode 8 table a text file belongs to. */
export const textOf = (p: string) => /(?:^|[\\/])(DB[a-z]+Text|NpcQuestTrans)[^\\/]*$/i.exec(p)?.[1]?.toLowerCase();

/**
 * The table files among dropped paths (and their names), and the names of the others. An Episode 8 table opens once, so
 * the one text file dropped with it goes first: it says which language. Of several, the data file takes the English one.
 */
export function droppedTables(paths: string[]): { tables: string[]; names: string[]; others: string[] } {
  const isTable = (p: string) => TABLE_FILES.some((e) => p.toLowerCase().endsWith(`.${e}`));
  const name = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const found = paths.filter(isTable);
  const rank = (p: string) => (textOf(p) ? (found.filter((q) => textOf(q) === textOf(p)).length === 1 ? 0 : 2) : 1);
  const tables = found.sort((a, b) => rank(a) - rank(b));
  return { tables, names: tables.map(name), others: paths.filter((p) => !isTable(p)).map(name) };
}
