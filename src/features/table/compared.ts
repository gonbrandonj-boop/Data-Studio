// A table beside another file of it: what each open table is compared with. The host holds the other file
// (compare.rs); ChangedFields.tsx lists what differs.
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { api, errorMessage, type TableChange, type TableChanges, type TableInfo, type TableState } from "../../lib/api";
import { useApp } from "../../stores/app";

/** compare.rs `Other`; `index` and `own`: the index the entry numbers of that client and of the table's own are of. */
export type Other = { file: { path: string } } | { entry: { archiveId: number; entry: number; index: string; own: string } };

/** The host's number of each table's comparison: a line is taken from the file its list was made of. */
const runs = new Map<number, number>();

/** The name of what each table is compared with, by table, and the code page its texts are read as when that is not sure. */
export const useCompared = create<{ names: Record<number, string>; codePages: Record<number, string | null> }>(() => ({ names: {}, codePages: {} }));

const setName = (tableId: number, name: string | null) =>
  useCompared.setState(({ names }) => {
    const { [tableId]: _, ...rest } = names;
    return { names: name === null ? rest : { ...rest, [tableId]: name } };
  });

export async function startCompare(tableId: number, other: Other): Promise<void> {
  try {
    const { name, run, codePage } = await invoke<{ name: string; run: number; codePage: string | null }>("table_compare_start", { tableId, other });
    runs.set(tableId, run);
    useCompared.setState(({ codePages }) => ({ codePages: { ...codePages, [tableId]: codePage } }));
    setName(tableId, null); // the list of the file before starts again, though its name can be the same
    setTimeout(() => setName(tableId, name), 0);
  } catch (e) {
    useApp.getState().toast("error", errorMessage(e));
  }
}

/** More → Compare with a file…: the table's own kind of file first, since a table can be in several. */
export async function compareWithFile({ tableId, title }: TableInfo): Promise<void> {
  const own = /\.(\w+)$/.exec(title)?.[1]?.toLowerCase();
  const path = await api.pickFile("Compare with another file of this table", [...new Set([own ?? "sdata", "sdata"])], "Table files");
  if (path) await startCompare(tableId, { file: { path } });
}

export function stopCompare(tableId: number): void {
  if (!(tableId in useCompared.getState().names)) return;
  setName(tableId, null);
  void invoke("table_compare_stop", { tableId });
}

export const differences = (tableId: number, offset: number, limit: number) => invoke<TableChanges>("table_compare", { tableId, run: runs.get(tableId), offset, limit });

/** The table after one line is made as it is in the other file. */
export const takeLine = (tableId: number, seen: number, { kind, path }: TableChange) => invoke<TableState>("table_compare_use", { tableId, run: runs.get(tableId), seen, kind, path });
