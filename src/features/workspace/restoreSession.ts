// Opens the tabs of the run before again (lastSession.ts), on the press of Home's "Reopen": each client behind the tab
// in front, then its tables. What does not open is left out and named with its reason; the rest opens. Loads on first
// use.
import { api, errorMessage } from "../../lib/api";
import { legacyApi } from "../../lib/legacy/openApi";
import { useApp } from "../../stores/app";
import { showClientView } from "../legacy/actions";
import { isEntry, sessionName, type KeptTab } from "./lastSession";

/** How many of a client's files are looked through for a table's name: the best matches of the name first. */
const LOOKED = 50;

async function reopen(tab: KeptTab, clients: Map<string, number>): Promise<void> {
  const { openTable } = useApp.getState();
  if (tab.kind === "client") {
    const view = await (tab.folder ? legacyApi.openFolder(tab.path) : legacyApi.open(tab.path));
    showClientView(view, false);
    clients.set(tab.path.toLowerCase(), view.id);
    return;
  }
  // openTable says itself why a table did not open; `null` is that it did not.
  const said = `${sessionName(tab)} did not open again: `;
  if (tab.kind === "file") {
    if ((await openTable(0, 0, undefined, tab.path, undefined, undefined, said)) === null) throw new Said();
    return;
  }
  const id = clients.get(tab.client.toLowerCase());
  if (id === undefined) throw new Error("its client did not open");
  const { rows } = await api.archiveEntries(id, { text: sessionName(tab), offset: 0, limit: LOOKED, sort: "match" });
  const row = rows.find((r) => isEntry(r, tab.name));
  if (!row) throw new Error("the client no longer has this file");
  if ((await openTable(id, row.index, undefined, undefined, undefined, undefined, said)) === null) throw new Said();
}

/** A failure the user was already told of. */
class Said extends Error {}

/** Opens `tabs` in their order. Returns how many opened. */
export async function restoreSession(tabs: readonly KeptTab[]): Promise<number> {
  const clients = new Map<string, number>();
  const failed: string[] = [];
  let opened = 0;
  for (const tab of tabs) {
    try {
      await reopen(tab, clients);
      opened++;
    } catch (e) {
      if (!(e instanceof Said)) failed.push(`${sessionName(tab)} (${errorMessage(e)})`);
    }
  }
  const { toast } = useApp.getState();
  if (failed.length) toast("warn", `${failed.length === 1 ? "One tab" : `${failed.length} tabs`} did not open again: ${failed.join("; ")}`, "message");
  return opened;
}
