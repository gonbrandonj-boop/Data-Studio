// Where a press on the rail goes (rail.ts has the entries). Each ends in a page this studio already has: a client's
// own tab on one of its pages, or one of its tables, opened as its Tables page opens it. Nothing is written.
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/api";
import { LANGUAGE_KEY, entryFor, quickTables, savedLanguage, type ClientTables } from "../../lib/legacy/quick";
import { frontClient, useFileAsk, usePageAsk, useShownBeside, useShownRoots, type Beside } from "../../features/legacy/shownRoots";
import { foldersOf, showWhy } from "../../features/table/fileShow.ts";
import { useApp } from "../../stores/app";
import { askMode } from "../../features/table/modeAsk";
import { askLineup, askModel } from "../../features/table/modelAsk";
import { identityOf, shownName } from "../clientsRules";
import { useFrame } from "./frame";
import { RAIL_TABLE, activeClientOf, railCurrent, railTableOf, type RailFront, type RailId } from "./rail";

type State = ReturnType<typeof useApp.getState>;

/** The client last in front, this run. */
let last: number | null = null;
useApp.subscribe((s) => {
  const front = frontClient(s);
  if (front !== null) last = front;
});

const openClients = (s: State): number[] => s.tabs.flatMap((t) => (t.kind === "archive" && t.archiveId !== undefined && s.archives[t.archiveId]?.client ? [t.archiveId] : []));

/** The client the frame speaks of (rail.ts `activeClientOf`). */
export const activeClient = (s: State = useApp.getState()): number | null => activeClientOf(frontClient(s), last, openClients(s));
export const useActiveClient = (): number | null => useApp(activeClient);

/** Whether the Clients list stands beside the page: beside a client's own tab while the list is switched on (Ctrl+B,
 *  kept between runs), and wherever it was asked for while no client is open. A table, a picture or a model keeps the
 *  window's whole width, as the design draws them. */
export function useListShown(): boolean {
  const wide = useApp((s) => s.rail === "wide");
  const onClient = useApp((s) => s.tabs.find((t) => t.key === s.activeTab)?.kind === "archive");
  const none = useApp((s) => !s.tabs.some((t) => t.kind === "archive"));
  const asked = useFrame((f) => f.listAsked);
  return none ? asked : wide && onClient;
}

/** What is in front, for the rail's light. */
export function useRailCurrent(): RailId | null {
  const tab = useApp((s) => s.tabs.find((t) => t.key === s.activeTab));
  const title = useApp((s) => (tab?.tableId === undefined ? null : (s.tables[tab.tableId]?.title ?? null)));
  const root = useShownRoots((r) => (tab?.archiveId === undefined ? undefined : r[tab.archiveId]));
  const beside = useShownBeside((b) => (tab?.archiveId === undefined ? undefined : b[tab.archiveId]));
  if (!tab) return null;
  const front: RailFront = { kind: tab.kind, root, beside, table: railTableOf(title ?? tab.title), model: tab.asset?.type === "model" };
  return railCurrent(front);
}

/** The language a client's tables open in (the one kept on its Tables page). */
export function language(): string {
  try {
    return savedLanguage(localStorage.getItem(LANGUAGE_KEY));
  } catch {
    return savedLanguage(null);
  }
}

/** Brings the client's own tab to the front on `to` of its Client root, as its row in the Clients list does
 *  (ClientList.tsx `go`): the tab's view shows the page and clears the ask. */
function toPage(s: State, id: number, to: Beside): void {
  const tab = s.tabs.find((t) => t.kind === "archive" && t.archiveId === id);
  if (!tab) return;
  s.activate(tab.key);
  usePageAsk.setState({ asked: { id, to } });
}

/** A client's own tab on one of its pages (its Maps, its Effects), from a button outside it. */
export function goClientPage(id: number, to: Beside): void {
  toPage(useApp.getState(), id, to);
}

/** "Show in Files": the client's own tab on its files, in the folder of the table in front, that file selected.
 *  Returns why it cannot be shown; null when it was asked for. Nothing is written. */
export function showTableFile(s: State = useApp.getState()): string | null {
  const info = s.tables[s.tabs.find((t) => t.key === s.activeTab)?.tableId ?? -1];
  if (!info) return "This is of a table: bring one to the front first";
  const why = showWhy(info.archiveId, s.tabs.some((t) => t.kind === "archive" && t.archiveId === info.archiveId));
  if (why) return why;
  const asked = { id: info.archiveId, entry: info.entry, names: foldersOf(info.title) };
  useFileAsk.setState({ asked });
  toPage(s, info.archiveId, null);
  // The ask is of this visit: left unanswered (the client's folders still being read), it ends when another tab
  // comes to the front, and never moves the Files page on a later visit.
  const tab = useApp.getState().activeTab;
  const stop = useApp.subscribe((now) => {
    if (useFileAsk.getState().asked !== asked) return stop();
    if (now.activeTab !== tab) (useFileAsk.setState({ asked: null }), stop());
  });
  return null;
}

/** The name the Clients list shows for an open client; null when it has no tab. */
export function clientName(s: State, id: number | null): string | null {
  if (id === null) return null;
  const tab = s.tabs.find((t) => t.kind === "archive" && t.archiveId === id);
  const a = s.archives[id];
  return tab && a ? shownName(s.clients, identityOf(a), tab.title) : null;
}

/** Runs a rail entry. A table that the client has not, or that does not open, is said in words: the page stays. */
export async function railGo(id: RailId): Promise<void> {
  const s = useApp.getState();
  if (id === "home") return s.activate("dashboard");
  // The Records list stands in the Clients list's place: a press shows it, and one more gives the place back.
  if (id === "records") return useFrame.setState((f) => ({ records: !f.records }));
  const client = activeClient(s);
  if (id === "clients") {
    // The Clients list takes its place back from the Records list, and is shown.
    if (useFrame.getState().records) {
      useFrame.setState({ records: false });
      if (useApp.getState().tabs.find((t) => t.key === s.activeTab)?.kind === "archive" && s.rail === "wide") return;
    }
    const front = s.tabs.find((t) => t.key === s.activeTab);
    const own = s.tabs.filter((t) => t.kind === "archive");
    // With nothing open the list is shown where it is, and hidden again: it has the ways to open a client.
    if (!own.length) return useFrame.setState((f) => ({ listAsked: !f.listAsked }));
    // On a client's own tab already: the press shows or hides the list beside it. From elsewhere: the client comes
    // to the front with the list shown.
    if (front?.kind === "archive") return s.setRail(s.rail === "wide" ? "icons" : "wide");
    s.activate((own.find((t) => t.archiveId === client) ?? own[0]!).key);
    return s.setRail("wide");
  }
  if (client === null) return;
  if (id === "assets") {
    // The design's Assets is a record's model in its editor. With a model in front it is that one; from a table, what
    // its active row draws, as F6 opens it; from elsewhere, the model opened last; with none, how to get one.
    const front = s.tabs.find((t) => t.key === s.activeTab);
    if (front?.asset?.type === "model") return;
    if (front?.kind === "table" && front.tableId !== undefined) return askModel(front.tableId);
    const open = s.tabs.findLast((t) => t.asset?.type === "model");
    if (open) return s.activate(open.key);
    return void s.toast("info", "Assets is a row's model in its editor: select an item, a monster or an NPC (the rail's Items), then press Assets or F6");
  }
  // The Shelf stands under the page: a press shows it, and one more hides it.
  if (id === "shelf") return s.setBottom(!(s.bottomOpen && s.bottomTab === "shelf"), "shelf");
  if (id === "lineup") {
    // The table in front stands its selected rows side by side, and says why where its rows have no models.
    const front = s.tabs.find((t) => t.key === s.activeTab);
    if (front?.kind === "table" && front.tableId !== undefined) return askLineup(front.tableId);
    return void s.toast("info", "Lineup stands up to four rows side by side: select rows in the items or the monsters of a client (the rail's Items), then press Lineup");
  }
  if (id === "files") return toPage(s, client, null);
  if (id === "tables") return toPage(s, client, "tables");
  const label = RAIL_TABLE[id]!;
  try {
    const list = await invoke<ClientTables>("legacy_client_tables", { id: client });
    const table = quickTables(list).find((t) => t.label === label)?.table;
    if (!table) return void s.toast("info", `This client has no ${label} table. Tables lists what it has`);
    // The rail's Items and Monsters are the design's record documents: a table this press opens starts in the record
    // view (where its rows have models; elsewhere that is the grid). One open already stays as it was left.
    const open = new Set(Object.keys(useApp.getState().tables));
    const tableId = await useApp.getState().openTable(client, entryFor(table, language()));
    if (tableId !== null && !open.has(String(tableId))) askMode(tableId, "record");
  } catch (e) {
    s.toast("error", `${label} did not open: ${errorMessage(e)}`);
  }
}
