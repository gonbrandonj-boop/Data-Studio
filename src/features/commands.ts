// The commands' handlers and what they are asked about (commandRules.ts has the list). Part of Find's chunk.
import { areaOf, canGoBeside } from "../components/panes";
import { follow, hasDetails } from "../components/Shell";
import { toggleTheme } from "../lib/useTheme";
import { isMapTab, useApp } from "../stores/app";
import { isOpen, subjectOf } from "./drawer/rules";
import { COMMANDS, matchCommands, type At, type CommandDef, type CommandId } from "./commandRules";
import { openClient, openExtractedFolder, openPicture } from "./legacy/actions";
import { useRootAsk } from "./legacy/shownRoots";
import { unsavedTabs, untabbed } from "./saveAll/documents";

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
    : areaOf(s.layout, tab.key) === 1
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
    details: hasDetails(s, tab),
    besideWhy,
    two: s.layout.side.length > 0,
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
  const front = s.tabs.find((t) => t.key === s.activeTab);
  const subject = subjectOf(front, hasDetails(s, front));
  s.setDrawer({ ...s.drawer, open: !isOpen(s.drawer, subject) });
}

function beside(): void {
  const s = useApp.getState();
  const why = s.moveTab(s.activeTab, 1);
  if (why) s.toast("warn", why);
}

const RUN: Record<CommandId, () => unknown> = {
  "open.client": () => openClient(),
  "open.folder": () => openExtractedFolder(),
  "open.table": () => useApp.getState().openTableFile(),
  "open.picture": () => openPicture(),
  "go.home": () => useApp.getState().activate("dashboard"),
  "go.settings": () => useApp.getState().openScreen("settings", "Settings"),
  "review.changes": () => follow("changes", null),
  "view.problems": () => showDrawer("problems"),
  "view.references": () => showDrawer("references"),
  "view.details": toggleDetails,
  "view.sidebar": () => useApp.getState().setRail(useApp.getState().rail === "icons" ? "wide" : "icons"),
  "view.theme": toggleTheme,
  "view.beside": beside,
  "view.one": () => useApp.getState().resetLayout(),
  "view.reset": () => useApp.getState().resetWorkspace(),
  "client.files": () => toRoot("client"),
  "client.server": () => toRoot("server"),
  "client.databases": () => toRoot("databases"),
};

/** A command as Find shows it: `off`, why it cannot run now. */
export interface CommandFound {
  id: CommandId;
  label: string;
  scope: CommandDef["scope"];
  off: string | null;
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
    off: c.why(at),
    run: () => {
      const why = c.why(atNow());
      if (why) return void useApp.getState().toast("info", `${c.label}: ${why}`);
      return RUN[c.id]();
    },
  }));
}
