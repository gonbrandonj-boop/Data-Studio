// The commands of the open table's Format menu and Save's question, in a chunk of their own,
// so the startup chunk does not carry them.
import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type TableState } from "../../lib/api";
import { useApp } from "../../stores/app";
import type { FieldFared } from "./faredWords";
import { autoSaveWaits, notChecked, type MenuItem } from "./formatWords";

/** What a change of format in place did, or on a dry run would do. */
export type FormatSwitched = { lost: string[]; filled: string[]; fields: FieldFared[]; same: boolean; revision: number; state: TableState | null; warning: string | null };

export const formatApi = {
  menu: (tableId: number) => invoke<{ items: MenuItem[]; sealed: boolean | null }>("table_format_menu", { tableId }),
  /** With `dry` nothing changes; `seen`, the revision a dry run gave: refused when the table changed since. */
  switchTo: (tableId: number, target: string, dry: boolean, seen: number | null) => invoke<FormatSwitched>("table_switch_format", { tableId, target, dry, seen }),
  /** What Save says before an old client's table goes in another form than the client's own file; null: nothing. */
  warning: (tableId: number) => invoke<string | null>("table_format_warning", { tableId }),
};

/** What Save would ask about; a check that fails asks too. */
const check = (tableId: number) => formatApi.warning(tableId).catch((e: unknown) => notChecked(errorMessage(e)));

/** What the user's own Save asks each time, also after a Save anyway (Save all leaves such a table); null: nothing. */
export const asks = check;

/** The tables whose user answered Save anyway since their last change of format or Redo: auto-save saves them. */
const answered = new Set<number>();

/** A change of format, or a Redo, of the table: auto-save waits for Save anyway again. */
export const forget = (tableId: number) => void answered.delete(tableId);

/** Why auto-save waits for the table; null when it saves it. */
export const autoHeld = async (tableId: number) => autoSaveWaits(answered.has(tableId) ? null : await check(tableId));

/** Save's question before an old client's table goes into its change list in another form than the client
 *  reads; false when the user keeps it out of the client. */
export async function clientReads(tableId: number): Promise<boolean> {
  const said = await check(tableId);
  if (!said) return true;
  const text = `${said} The game may not read the file then. Cancel keeps your edits here, unsaved.`;
  const yes = (answer: (ok: boolean) => void) => () => (answered.add(tableId), answer(true));
  return new Promise<boolean>((answer) => useApp.getState().askConfirm({ title: "The client reads another format", text, yes: "Save anyway", onYes: yes(answer), onNo: () => answer(false) }));
}
