// Where a line of the Records list goes (rules.ts has the lines). Each ends in what this studio already has: a
// client's table, opened as the rail's Items opens one (components/frame/railGo.ts), a tool of that table, the
// client's Tables page, or one of the studio's commands, run as its menu line runs it. Nothing is written.
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/api";
import { entryFor, quickTables, type ClientTables } from "../../lib/legacy/quick";
import { useApp } from "../../stores/app";
import { goClientPage, language } from "../../components/frame/railGo";
import { runCommand } from "../../components/frame/run";
import { askTexts } from "../legacy/textsAsk";
import { askGrades } from "../table/gradesAsk";
import { askMode } from "../table/modeAsk";
import type { Editor } from "./rules";

/** The tables of `client` that Quick edit names, by that name; what the Records list reads to know what a client has. */
export async function tablesOf(client: number): Promise<Set<string>> {
  const list = await invoke<ClientTables>("legacy_client_tables", { id: client });
  return new Set(quickTables(list).map((t) => t.label));
}

/** Runs a line for `client` (null: none is open). What cannot open is said in words: the page in front stays. */
export async function openEditor(e: Editor, client: number | null): Promise<void> {
  const s = useApp.getState();
  if (e.command) {
    // The Messages panel is shown, never hidden, from a list that says "Notifications".
    if (e.command === "view.messages" && s.bottomOpen && s.bottomTab === "said") return;
    return runCommand(e.command);
  }
  if (!e.table) return;
  if (client === null) return void s.toast("info", `${e.label} are of a client: open one first (Home, or File in the menu)`);
  try {
    const list = await invoke<ClientTables>("legacy_client_tables", { id: client });
    const table = quickTables(list).find((t) => t.label === e.table!.label)?.table;
    if (!table) return void s.toast("info", `This client has no ${e.table.label} table. Tables lists what it has`);
    if (e.then === "texts") {
      goClientPage(client, "tables");
      return askTexts(client, e.table.label);
    }
    // As the rail's Items: a table this press opens starts in the record view; one open already stays as it was left.
    const open = new Set(Object.keys(useApp.getState().tables));
    const tableId = await useApp.getState().openTable(client, entryFor(table, language()), undefined, undefined, e.table.list);
    if (tableId === null) return; // it said why
    if (!open.has(String(tableId))) askMode(tableId, "record");
    if (e.then === "grades") askGrades(tableId);
  } catch (err) {
    s.toast("error", `${e.label} did not open: ${errorMessage(err)}`);
  }
}
