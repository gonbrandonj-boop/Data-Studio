// The guided first edit's way from Home to the item's page (Direction D v31 `beginTrial11`): the item table of the
// client in front is opened behind Home as the client's own Items page opens it (legacy/ClientRecords.tsx), its first
// item with a level is read, and "Preview in editor" shows that item in its record view with the trial open on its
// level. Nothing is written on the way: the table is read, a row is selected, a panel is opened.
import { invoke } from "@tauri-apps/api/core";
import { api, type IconCell, type Step, type TableInfo } from "../../lib/api";
import { here, jump } from "../../lib/back";
import { isEpisode8 } from "../../lib/legacyTables";
import { entryFor, quickTables, type ClientTables } from "../../lib/legacy/quick";
import { focusOn } from "../../lib/recordRules";
import { openTableBehind, useApp, type TableFocus } from "../../stores/app";
import { language } from "../../components/frame/railGo";
import type { Get } from "../record/form.ts";
import { nameView } from "../record/names";
import { canAskTrial } from "../record/pinStore";
import { GUIDED_FIELD, trialFields } from "../record/trialRules.ts";
import { openTrial, useTrials } from "../record/trialStore";
import { stepsEqual } from "../table/common";
import { askMode } from "../table/modeAsk";
import { NO_OWN, useOwn } from "../table/ownShown";
import { formGroups } from "../table/recordForm.ts";
import { factColumns, rowFacts } from "../table/recordRow";
import { readRowNow } from "../table/useRecordForm";
import { offered } from "./firstEdit.ts";

/** The item Home offers, and where it is. */
export interface Offer {
  archiveId: number;
  entry: number;
  tableId: number;
  list: Step[];
  /** The row's place in its list, and the row asked for as a table asks for one. */
  index: number;
  focus: TableFocus;
  name: string;
  icon: IconCell | null;
  level: number;
  /** The table's file name, as its tab names it. */
  file: string;
  /** The table's change count when the row was read: read again when it moves. */
  revision: number;
}

/** How many rows are read for the one to offer, and how many of them are looked into at most. */
const READ = 60, TRIED = 12;

/** The item tables Home has opened behind itself, by client: one closed since is not opened a second time for the
 *  card (Home is drawn anew whenever it comes to the front). */
const behind = new Map<number, number>();
/** The item table Home opened for client `archiveId` before; null where it was closed since; undefined: none yet. */
export function openedBefore(archiveId: number): number | null | undefined {
  const id = behind.get(archiveId);
  return id === undefined ? undefined : useApp.getState().tables[id] ? id : null;
}

/** The client's item table, open behind what is in front (opened once; one open already is left as it is). Null
 *  where the client has none. A table this opens starts on its record view, as the rail's Items opens it. */
export async function itemsOf(archiveId: number): Promise<TableInfo | null> {
  const all = await invoke<ClientTables>("legacy_client_tables", { id: archiveId });
  const found = quickTables(all).find((t) => t.label === "Items")?.table;
  if (!found) return null;
  const { info, added } = await openTableBehind(archiveId, entryFor(found, language()));
  if (added) askMode(info.tableId, "record");
  behind.set(archiveId, info.tableId);
  return info;
}

/** The item to offer of an open item table: its first row with a name and a level whose own form has that level to
 *  try (a lapis has a level in its table and none in its form). Null where it has none. */
export async function offerOf(info: TableInfo, again = true): Promise<Offer | null> {
  const [list] = info.mainPath;
  if (typeof list !== "string") return null;
  const head = nameView(await api.tableView(info.tableId, info.mainPath, 0, READ, "", []));
  const facts = factColumns(head.columns);
  const s = useApp.getState();
  const like: Get = Object.assign((): string | undefined => undefined, { own: useOwn.getState()[info.archiveId] ?? NO_OWN, episode8: isEpisode8(s, info) });
  let tried = 0;
  for (const row of head.rows) {
    const got = offered([row], (r) => rowFacts(r, facts).level);
    if (!got) continue;
    if (++tried > TRIED) break;
    const now = await readRowNow(info.tableId, info.mainPath, { index: row.index, step: row.step }, like);
    // The table changed under the read: read once more from its head, so that a press is not answered with "no item
    // has a level" for a table that only moved (Home reads again by itself when the change count moves).
    if (!now) return again ? offerOf(info, false) : null;
    const fields = trialFields(formGroups(head.typeName, now.get).groups, now.get, now.typeOf);
    if (!fields.some((g) => g.fields.some((f) => f.label === GUIDED_FIELD))) continue;
    const focus = focusOn(list, head, row);
    if (!focus) continue;
    return { archiveId: info.archiveId, entry: info.entry, tableId: info.tableId, list: info.mainPath, index: row.index, focus, name: row.name!.trim(), icon: row.icon ?? null, level: got.level, file: info.title.split(/[\\/]/).at(-1) ?? info.title, revision: head.tableRevision };
  }
  return null;
}

/** One guided start at a time: a second press while the first still reads or waits for its page does nothing. */
let starting = false;
const WAIT_MS = 12000;
const TRYING = "A value is being tried on this table already. Close that preview (Escape) to start the guided edit.";

/** The offered item in its record view, the trial open on its level. Waits until the page stands on that row and
 *  can try on it; where the user goes elsewhere meanwhile, nothing is opened behind their back. */
async function begin(offer: Offer, seed: number | null): Promise<void> {
  const s = useApp.getState();
  // A value being tried on that table is the user's: selecting the offered row would end it and lose what they
  // typed. Theirs stays, the table comes to the front as it is, and they are told why nothing else opened.
  if (useTrials.getState()[offer.tableId]) {
    await jump(() => s.openTable(offer.archiveId, offer.entry));
    return void s.toast("info", TRYING);
  }
  // The row in its whole list, by its place: valid while the table is as it was read.
  const focus: TableFocus = { ...offer.focus, whole: true, valid: () => useApp.getState().tables[offer.tableId]?.state.revision === offer.revision };
  const tableId = await jump(() => s.openTable(offer.archiveId, offer.entry, focus));
  if (tableId === null) return;
  // The guided edit is made beside the model: the record view, whatever view the table was left in.
  askMode(tableId, "record");
  const tab = `table:${tableId}`, until = performance.now() + WAIT_MS;
  const front = () => { const f = here()?.focus; return f ? { on: stepsEqual(f.path, offer.focus.path) && f.key === offer.focus.key && f.row === offer.focus.row, key: `${JSON.stringify(f.path)}|${f.key}|${f.row}` } : null; };
  const first = front()?.key;
  for (;;) {
    await new Promise((r) => setTimeout(r, 90));
    const state = useApp.getState();
    if (state.activeTab !== tab) return;
    // One opened meanwhile is the user's too.
    if (useTrials.getState()[tableId]) return void state.toast("info", TRYING);
    const now = front();
    if (now?.on && canAskTrial(tableId)) break;
    // Another row chosen meanwhile: the user went on, and the trial does not follow them.
    if (now && !now.on && now.key !== first) return;
    if (performance.now() > until) return void state.toast("info", `The items are open. Select ${offer.name} and choose "Try edit" under its model (Shift+E) to try a value on it.`);
  }
  openTrial(tableId, { seed });
}

/**
 * "Preview in editor": the offered item with the trial open on its level, `seed` typed (null: the level the row
 * holds, with the suggestion beside it).
 */
export async function beginGuided(offer: Offer, seed: number | null): Promise<void> {
  if (starting) return;
  starting = true;
  try {
    await begin(offer, seed);
  } finally {
    starting = false;
  }
}

/** "Try an edit" where Home has read no item yet: the client's items are opened and read first. Where the user has
 *  gone elsewhere by the time they are read, they are left where they are. */
export async function beginGuidedFor(archiveId: number): Promise<void> {
  if (starting) return;
  starting = true;
  const { toast, activeTab: from } = useApp.getState();
  // A large table takes a moment to read: said once it does, so the press is not without an answer.
  const slow = window.setTimeout(() => toast("info", "Reading the client's items for the guided edit…"), 700);
  try {
    const info = await itemsOf(archiveId);
    if (!info) return void toast("info", "This client has no item table to try an edit on. Tables lists what it has");
    const offer = await offerOf(info);
    if (useApp.getState().activeTab !== from) return;
    if (!offer) return void toast("info", `No item among the first of ${info.title.split(/[\\/]/).at(-1)} has a required level to try a value on. Open any row and choose "Try edit" under its model.`);
    window.clearTimeout(slow);
    await begin(offer, null);
  } catch (e) {
    toast("error", `The guided edit did not start: ${e instanceof Error ? e.message : String(e)}`);
  } finally {
    window.clearTimeout(slow);
    starting = false;
  }
}
