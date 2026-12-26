// The commands' handlers and what they are asked about (commandRules.ts has the list). Part of Find's chunk.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PRESETS } from "../components/layouts";
import { areaOf, canGoBeside, type Shape } from "../components/panes";
import { railGo, showTableFile } from "../components/frame/railGo";
import { askShell } from "../components/shellAsk";
import { reopenable } from "../components/tabRules";
import { toggleSurface } from "../components/surface";
import { detailsOn, isOn } from "./commandState";
import { follow, hasDetails } from "../components/Shell";
import { goBack, goForward, useBack } from "../lib/back";
import { toggleTheme } from "../lib/useTheme";
import { isMapTab, useApp } from "../stores/app";
import { errorMessage } from "../lib/api";
import { toggleSelectedPin } from "../lib/pinMake";
import { COMMANDS, matchCommands, type At, type CommandDef, type CommandId } from "./commandRules";
import type { Place } from "./drawer/place";
import { openClient, openExtractedFolder, openPicture } from "./legacy/actions";
import { newScene, openScene } from "./legacy/scene/actions";
import { useRootAsk } from "./legacy/shownRoots";
import { askRepair } from "./repair/ask";
import { askReviewAll } from "./reviewAll/ask";
import { askHistory } from "./history/ask";
import { askCheckpoints } from "./checkpoints/ask";
import { unsavedTabs, untabbed } from "./saveAll/documents";
import { waitingCount } from "./saveAll/waiting";
import { useChanges } from "../lib/legacy/changeLists";
import { askAdjust, askFind, askPin, askTools, askTrial } from "./record/pinStore";
import { askPair, askValues } from "./table/modelAsk";

type Store = ReturnType<typeof useApp.getState>;

/** The client a command about "this client" speaks of: the one whose tab or table is in front, else the only one open. */
function clientOf(s: Store): number | null {
  const front = s.tabs.find((t) => t.key === s.activeTab);
  const of = front?.archiveId ?? (front?.tableId === undefined ? undefined : s.tables[front.tableId]?.archiveId);
  if (of !== undefined && s.archives[of]) return of;
  const open = Object.values(s.archives);
  return open.length === 1 ? open[0]!.id : null;
}

/** What is in front now. */
export function atNow(): At {
  const s = useApp.getState();
  const tab = s.tabs.find((t) => t.key === s.activeTab);
  const front = tab?.kind === "dashboard" ? "home" : tab?.kind === "archive" ? "client" : tab?.kind === "table" ? "table" : "other";
  const map = !!tab && isMapTab(tab, s.tables);
  const besideWhy = !tab
    ? "No tab is in front"
    : areaOf(s.layout, tab.key) !== 0
      ? "This tab is beside the others already"
      : s.narrow
        ? "The window is too narrow for two tabs side by side: make it wider first"
        : canGoBeside(tab, map)
          ? null
          : map
            ? "A map is shown alone, with the whole window"
            : "There is one of this page: a table, a model or a file can go beside the others";
  return {
    front,
    client: clientOf(s) !== null,
    clients: Object.keys(s.archives).length,
    unsaved: unsavedTabs(s).length + untabbed(s).length,
    waiting: waitingCount(s, useChanges.getState()),
    details: hasDetails(s, tab),
    besideWhy,
    two: s.layout.side.length > 0,
    narrow: s.narrow,
    movable: s.tabs.filter((t) => t.key !== s.activeTab && canGoBeside(t, isMapTab(t, s.tables))).length,
    tabs: s.tabs.length,
    back: useBack.getState().past.length > 0,
    forward: useBack.getState().ahead.length > 0,
    reopenWhy: reopenable(s.closed, new Set(Object.keys(s.archives).map(Number)))
      ? null
      : s.closed.length
        ? "The closed tabs were of clients that are closed now: open the client first"
        : "No tab was closed that can be opened again",
  };
}

function toRoot(root: "client" | "server" | "databases"): void {
  const s = useApp.getState();
  const id = clientOf(s);
  if (id === null) return;
  const tab = s.tabs.find((t) => t.kind === "archive" && t.archiveId === id);
  if (tab) s.activate(tab.key);
  useRootAsk.setState({ asked: { id, root } });
}

function showDrawer(tab: "problems" | "references"): void {
  useApp.getState().setDrawer({ open: true, tab });
}

function toggleDetails(): void {
  const s = useApp.getState();
  s.setDrawer({ open: !detailsOn() });
}

/** Details shown at `place`, unfolded: choosing a place always shows the panel there. */
function placeDetails(place: Place): void {
  const s = useApp.getState();
  s.setPlacing({ place, folded: false });
  s.setDrawer({ open: true });
}

/** Folds Details to its strip, or opens it again; a hidden panel is shown, folded. */
function foldDetails(): void {
  const s = useApp.getState();
  const shown = detailsOn();
  s.setPlacing({ folded: shown ? !s.placing.folded : true });
  if (!shown) s.setDrawer({ open: true });
}

function beside(): void {
  const s = useApp.getState();
  const why = s.moveTab(s.activeTab, 1);
  if (why) s.toast("warn", why);
}

/** The open tabs in one to four areas; what the store says of it is told. */
function arrange(shape: Shape): void {
  const s = useApp.getState();
  const said = s.arrange(shape);
  if (said) s.toast("warn", said);
}

/** One of the layouts that come with the studio (components/layouts.ts), laid over the open tabs. */
function preset(name: string): void {
  const s = useApp.getState();
  const found = PRESETS.find((p) => p.name === name);
  const said = found ? s.applyLayout(found) : null;
  if (said) s.toast("warn", said);
}

/** The tab `step` places after the one in front, round the row. */
function stepTab(step: number): void {
  const s = useApp.getState();
  const at = s.tabs.findIndex((t) => t.key === s.activeTab);
  const to = s.tabs[(at + step + s.tabs.length) % s.tabs.length];
  if (to) s.activate(to.key);
}

function toggleBottom(tab: "logs" | "jobs" | "said" | "shelf"): void {
  const s = useApp.getState();
  s.setBottom(!(s.bottomOpen && s.bottomTab === tab), tab);
}

/** Home's own tools: Home comes to the front, and opens the tool there. */
function onHome(what: "sdata" | "fromWindows"): void {
  useApp.getState().activate("dashboard");
  askShell(what);
}

const RUN: Record<CommandId, () => unknown> = {
  "open.client": () => openClient(),
  "open.folder": () => openExtractedFolder(),
  "open.table": () => useApp.getState().openTableFile(),
  "open.picture": () => openPicture(),
  "scene.new": () => newScene(),
  "scene.open": () => openScene(),
  "save.all": () => askShell("saveAll"),
  "tab.close": () => useApp.getState().closeTab(useApp.getState().activeTab),
  "app.exit": () => getCurrentWindow().close(),
  "find.open": () => askShell("find"),
  "quick.open": () => askShell("quick"),
  "view.surface": toggleSurface,
  "view.output": () => toggleBottom("logs"),
  "view.jobs": () => toggleBottom("jobs"),
  "view.messages": () => toggleBottom("said"),
  "view.shelf": () => toggleBottom("shelf"),
  "tools.sdata": () => onHome("sdata"),
  "tools.windows": () => onHome("fromWindows"),
  "tab.next": () => stepTab(1),
  "tab.previous": () => stepTab(-1),
  // One step by last use, ended at once: run from a menu or Find, no Ctrl is held to walk further.
  "tab.recent": () => (useApp.getState().walkTabs(1), useApp.getState().endWalk()),
  "tab.list": () => askShell("documents"),
  "tab.pin": () => {
    const s = useApp.getState();
    const tab = s.tabs.find((t) => t.key === s.activeTab);
    if (tab) s.pinTab(tab.key, !tab.pinned);
  },
  "tab.reopen": () => {
    const why = useApp.getState().reopenTab();
    if (why) useApp.getState().toast("warn", why);
  },
  "window.minimize": () => getCurrentWindow().minimize(),
  "window.maximize": () => getCurrentWindow().toggleMaximize(),
  "help.updates": () => askShell("updates"),
  "help.feature": () => askShell("feature"),
  "help.bug": () => askShell("bug"),
  "help.keys": () => askShell("shortcuts"),
  "help.about": () => askShell("about"),
  "go.back": goBack,
  "go.forward": goForward,
  "go.home": () => useApp.getState().activate("dashboard"),
  "go.records": () => railGo("records"),
  "go.lineup": () => railGo("lineup"),
  "file.show": () => {
    const why = showTableFile();
    if (why) useApp.getState().toast("info", why);
  },
  "go.settings": () => useApp.getState().openScreen("settings", "Settings"),
  "review.changes": () => follow("changes", null),
  "review.all": askReviewAll,
  "review.checkpoints": askCheckpoints,
  "table.history": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId !== undefined) askHistory(tableId);
  },
  "view.problems": () => showDrawer("problems"),
  "view.references": () => showDrawer("references"),
  "record.pin": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    // The strip under an item's model answers: it knows the row and has its stats read.
    if (tableId === undefined || !askPin(tableId)) s.toast("info", "Select an item in its record view first: its game stats are pinned from the strip under its model");
  },
  "row.star": () => {
    const s = useApp.getState();
    const info = s.tables[s.tabs.find((t) => t.key === s.activeTab)?.tableId ?? -1];
    if (info) void toggleSelectedPin(info).then((said) => s.toast(...said), (e: unknown) => s.toast("error", `The pin was not kept: ${errorMessage(e)}`));
  },
  "record.find": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId === undefined || !askFind(tableId)) s.toast("info", "Select a row with Properties showing first (Ctrl+Alt+B shows the panel): its fields are found there");
  },
  "record.tools": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId === undefined || !askTools(tableId)) s.toast("info", "Select a row in the record view first: its Quick tools open over its model (there, Q or a right click opens them too)");
  },
  "record.try": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId === undefined || !askTrial(tableId)) s.toast("info", "Select an item in its record view first: a value is tried from the strip under its model");
  },
  "record.pair": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId !== undefined) askPair(tableId);
  },
  "record.values": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId !== undefined) askValues(tableId);
  },
  "record.adjust": () => {
    const s = useApp.getState();
    const tableId = s.tabs.find((t) => t.key === s.activeTab)?.tableId;
    if (tableId === undefined || !askAdjust(tableId)) s.toast("info", "Select an item or a monster in its record view first: its numbers are balanced by level from the strip under its model");
  },
  "view.details": toggleDetails,
  "details.right": () => placeDetails("right"),
  "details.left": () => placeDetails("left"),
  "details.below": () => placeDetails("below"),
  "details.float": () => placeDetails("float"),
  "details.fold": foldDetails,
  // As the rail's Clients and Ctrl+B do: from a table or a picture the client's own page comes with the list.
  "view.sidebar": () => railGo("clients"),
  "view.theme": toggleTheme,
  "view.design": () => useApp.getState().openScreen("design", "Design sample"),
  "view.beside": beside,
  "view.one": () => useApp.getState().resetLayout(),
  "view.columns": () => arrange("columns"),
  "view.rows": () => arrange("rows"),
  "view.three": () => arrange("three"),
  "view.four": () => arrange("four"),
  "view.layouts": () => askShell("layouts"),
  "layout.edit": () => preset("Edit"),
  "layout.review": () => preset("Review"),
  "layout.art": () => preset("Art"),
  "layout.database": () => preset("Database"),
  "layout.compare": () => preset("Compare"),
  "view.reset": () => useApp.getState().resetWorkspace(),
  "client.files": () => toRoot("client"),
  "client.server": () => toRoot("server"),
  "client.databases": () => toRoot("databases"),
  "client.repair": () => {
    const id = clientOf(useApp.getState());
    if (id !== null) askRepair({ archiveId: id });
  },
  // The guided edit from anywhere (Direction D v31 `beginTrial11`): the client's first item with a level, shown with
  // the trial open on that level. Read as a part of its own, so the commands do not carry the table's code along.
  "client.guided": () => {
    const id = clientOf(useApp.getState());
    if (id !== null) void import("./home/guidedStart").then((m) => m.beginGuidedFor(id));
  },
};

/** A command as Find shows it: `off`, why it cannot run now. */
export interface CommandFound {
  id: CommandId;
  label: string;
  scope: CommandDef["scope"];
  menu: CommandDef["menu"];
  group: number;
  keys: string | null;
  off: string | null;
  /** On or off now, for a command that switches something; null for one that does not. */
  on: boolean | null;
  run: () => unknown;
}

/** The commands `text` finds, with whether each can run now. One that cannot says why when it is chosen, and does
 *  nothing else; it is asked again then, since what is in front can have changed. */
export function commandsFound(text: string): CommandFound[] {
  const at = atNow();
  return matchCommands(text, COMMANDS).map((c) => ({
    id: c.id,
    label: c.label,
    scope: c.scope,
    menu: c.menu,
    group: "group" in c ? c.group : 1,
    keys: "keys" in c ? c.keys : null,
    off: c.why(at),
    on: isOn(c.id),
    run: () => {
      const why = c.why(atNow());
      if (why) return void useApp.getState().toast("info", `${c.label}: ${why}`);
      return RUN[c.id]();
    },
  }));
}
