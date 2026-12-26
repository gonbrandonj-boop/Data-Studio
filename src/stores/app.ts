import { invoke } from "@tauri-apps/api/core";
import { renames, retitled, type KeptName } from "../lib/legacy/twins";
import { create } from "zustand";
import {
  api,
  errorMessage,
  type ArchiveView,
  type EntryDetail,
  type JobFinished,
  type JobProgress,
  type LogRecord,
  type ProjectView,
  type Step,
  type ColumnView,
  type RowView,
  type TableInfo,
  type TableState,
  type AssetType,
  type Issue,
  type StageResult,
  type PageFrom,
} from "../lib/api";
import { undoQuestion } from "../lib/folderText";
import { closeAssetDoc, letGoModelDocs, withSaid } from "./assetDocs";
import { keptByOthers } from "../lib/legacy/meshDocHeld";
import { beingMade, dropHeld, held as heldByTabs } from "../lib/held";
import type { SceneView } from "../lib/legacy/sceneApi";
import { typedHeld, typedMark, typedSince } from "../features/legacy/scene/sceneRules";
import { newTurn } from "../lib/turn";
import { droppedTables, TABLE_FILES, TABLE_FILES_TEXT } from "../lib/droppedTables";
import { fileTabTitle } from "../lib/tableNames";
import { autoSaveWritten, behindSave, closeAction, keepToasts, newestState, opensBehind, perKeyOnce, savesByHand, valueBeingEdited, type OpenStart } from "../features/table/autoSave";
import { closeAfter, holdClose, runningChange, upToDate } from "../features/table/pending";
import { assetTitle } from "../features/legacy/clients";
import { freeKey, keyNow } from "../features/legacy/tabKeys";
import type { ClientPart, ClientRow, ClientTarget } from "../lib/legacy/stageApi";
import { placingLaid, type NamedLayout } from "../components/layouts";
import { saidWith, type SaidLine } from "../components/messageRules";
import { SHAPE_AREAS, areaOf, arranged, behindAfter, canGoBeside, fitsTwo, fromKept, lastAfter, moved, pruned, resized, shownAll, toKeep, underHome, type Area, type Layout, type Shape } from "../components/panes";
import { movedTo, ordered, recentAfter, reopenable, stepIn, walkOrder, withClosed, type ClosedTab } from "../components/tabRules";
import { placingFromKept, placingToKeep, type Placing } from "../features/drawer/place";
import { chosen, detailsKindOf, drawerFromKept, drawerToKeep, fitsDrawer, type DrawerState } from "../features/drawer/rules";
import { RAIL_KEPT, railFromKept, type Rail } from "../components/railRules";
import { CLIENTS_KEPT, clientsFromKept, clientsToKeep, type ClientsKept } from "../components/clientsRules";
import { keepNow, lapsed, NO_SESSION, SESSION_KEPT, sessionFromKept, sessionOf, sessionToKeep, type KeptSession, type Kept } from "../features/workspace/lastSession";
import { entryName, learnNames } from "../features/session/entryNames";
import { keyNow as fileKeyNow } from "../features/legacy/follow";
import { parseLegacyFileKey } from "../features/legacy/text";
import { parsePairKey } from "../features/legacy/pairs";
import { isServerMap } from "../lib/tableNames";

/** A table save: done, or why not (with the validation issues, which an auto-save checks first). */
export type SaveOutcome = { ok: true; result: StageResult & { already?: number; backups?: string[]; oldServer?: boolean } } | { ok: false; message: string; problems: Issue[]; held?: boolean };

/** A path as a map key: on Windows separators and case do not matter; a Linux path is itself. */
export function pathKey(p: string): string {
  if (/^\/[^/\\]/.test(p)) return p.replace(/\/+$/, "");
  return p.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
}

/** Two spellings of one Windows path (separators, case) compare equal. */
export function samePath(a: string, b: string): boolean {
  return pathKey(a) === pathKey(b);
}

/** Jobs whose finish raises no toast of its own (an extraction queue reports once, at its end). */
const quietJobs = new Set<number>();

/** The toast each finished job raised, by job id, for a few seconds (a job made quiet just after it finished). */
const jobToasts = new Map<number, number>();

export interface TableFocus {
  /** The list the row is in. */
  path: Step[];
  key: number | string;
  row: number;
  /** The row's field to stand on, when the grid shows it; else its first column. */
  field?: string;
  /** Asked before the row is selected: false once `row` can be another row's number. */
  valid?: () => boolean;
  /** The row is shown in its whole list, selected by its place, and not alone by its key: for a row whose place in
   *  the list as stored was read just now (the guided edit shows its item among the others). */
  whole?: boolean;
}

export type ScreenKind =
  | "dashboard"
  | "archive"
  | "table"
  | "asset"
  /** One file of a client, as text or in hex (its key names it: `legacyFileKey`). */
  | "legacyfile"
  | "settings"
  /** What's new: the full changelog. */
  | "changelog"
  /** The design system on one page: every token and shared part (features/design/DesignSample.tsx). */
  | "design"
  /** A 3D scene being built: a model's source project, of no client (features/legacy/scene/SceneTab.tsx). */
  | "scene";

export interface Tab {
  key: string;
  kind: ScreenKind;
  title: string;
  archiveId?: number;
  tableId?: number;
  /** An asset editor tab: its editor and archive entry (of a model opened from a row: its parts and alpha byte too). */
  asset?: { type: AssetType; entry: number; alpha?: number; look?: ClientTarget["look"]; parts?: ClientPart[]; client?: ClientRow };
  /** A scene tab: its document in the studio. */
  scene?: { docId: number; /** The project file a save goes to (SceneView.file); null or left out: none yet. */ file?: string | null };
  /** A file on the disk (a table, a picture): its path. */
  file?: string;
  /** How many times an asset tab's file was shown anew (`reloadTab`, or Refresh moved it): its editor opens it again each time. */
  opened?: number;
  /** A file tab's place in the list since Refresh moved its file there (its key has the first). */
  entry?: number;
  /** Refresh found the tab's file no more: it shows nothing and takes no edits, and keeps what was typed. */
  gone?: true;
  /** Pinned: it stands first in the row, after Home, and a bulk close leaves it open. For this run of the studio. */
  pinned?: true;
  /** A look at a file reached from another document: the next such look takes its place, unless something was done
   *  in it meanwhile (work not saved, a pin, a move to another area, "Keep open"). */
  preview?: true;
}

export interface Confirm {
  title: string;
  text: string;
  yes: string;
  onYes: () => void;
  /** Closed without a yes, or another question took its place. */
  onNo?: () => void;
  /** Another way out, instead of a yes. */
  also?: { label: string; onClick: () => void };
}

export interface Job extends JobProgress {
  finished?: JobFinished;
  startedMs: number;
}

/** `sticky`: stays until dismissed and is never pushed out by newer toasts. True: it carries typed text that was not applied. */
export type Toast = { id: number; tone: "info" | "ok" | "warn" | "error"; text: string; sticky?: boolean | "message" };

interface AppStore {
  project: ProjectView | null;
  tabs: Tab[];
  /** The tab in front: the one keys and commands go to. With two areas, the one shown in the area that has the focus. */
  activeTab: string;
  /** The window's areas for tabs (components/panes.ts): which tabs are in the second one, what the area without the
   *  focus shows, and where the divider is. Kept in step with `tabs` and `activeTab` by the store itself. */
  layout: Layout;
  /** The tabs by last use, the one in front first (components/tabRules.ts): what Ctrl+Tab walks. */
  recent: string[];
  /** Tabs closed in this run that can be opened again, newest first (tabRules.ts `ClosedTab`). */
  closed: ClosedTab<Tab>[];
  /** Pins a tab or lets it go. A pinned tab is no look any more. */
  pinTab: (key: string, on: boolean) => void;
  /** A look becomes a tab like the others. */
  keepTab: (key: string) => void;
  /** Moves a tab along the row, to stand before `before` (null: last), within its own group (tabRules.ts `movedTo`). */
  placeTab: (key: string, before: string | null) => void;
  /** Opens the newest closed tab whose client is still open. Why not, when there is none. */
  reopenTab: () => string | null;
  /** A walk through the tabs by last use, while Ctrl is held: its order, fixed as it starts, the place in it, and
   *  the tab it began on. Null: none. */
  tabWalk: { order: string[]; at: number; from: string } | null;
  /** A step of the walk (it starts with the first): the tab there comes to the front. */
  walkTabs: (step: number) => void;
  /** Ctrl let go: the tab the walk ended on is the last used, the one it began on the one before. */
  endWalk: () => void;
  /** Puts a tab in another area (1 to 3), or back in the first (0), in front there; why not, when it cannot go. */
  moveTab: (key: string, to: Area) => string | null;
  /** Moves the divider by `by` of the width, or to the middle with no number; `down`: the one between the rows. */
  moveSplit: (by: number | null, down?: boolean) => void;
  /** Arranges the open tabs in one to four areas (panes.ts `arranged`); what it says when it cannot fill them. */
  arrange: (shape: Shape) => string | null;
  /** Lays a preset or a named layout (components/layouts.ts) over the open tabs: its areas, its dividers and what
   *  Details shows. No document is opened, closed or changed. What it says when it cannot, or cannot fill every area. */
  applyLayout: (named: NamedLayout) => string | null;
  /** One area again, the divider in the middle: every tab stays open. */
  resetLayout: () => void;
  /** Reset layout: one area, the divider in the middle, the right drawer and the left rail as at the first run. Every
   *  tab stays open and nothing in them changes. */
  resetWorkspace: () => void;
  /** The workspace is too narrow for two areas (`panes.ts` `fitsTwo`): the tab in front is shown alone. Not kept. */
  narrow: boolean;
  /** The workspace also holds the right drawer beside two areas (`drawer/rules.ts` `fitsDrawer`). Not kept. */
  roomy: boolean;
  /** The workspace's width, as it is measured: sets `narrow` and `roomy`. */
  setRoom: (width: number) => void;
  /** The right drawer (features/drawer): whether the user opened or closed it, and its tab. Kept between runs. */
  drawer: DrawerState;
  setDrawer: (next: Partial<Pick<DrawerState, "open" | "tab">>) => void;
  /** Where Details stands: docked at a side or below, floating, folded to a strip (features/drawer/place.ts). Kept
   *  between runs. */
  placing: Placing;
  setPlacing: (next: Partial<Placing>) => void;
  /** The tabs of the run before that can open again (features/workspace/lastSession.ts): Home offers them until they
   *  are opened or dismissed. Nothing opens by itself. */
  lastSession: KeptSession;
  dismissSession: () => void;
  /** The documents of the run before being opened again: how far it is, and the one being opened. */
  reopening: { done: number; of: number; name: string; stop: boolean } | null;
  /** The left rail: wide, or collapsed to icons (components/railRules.ts). Kept between runs. */
  rail: Rail;
  setRail: (rail: Rail) => void;
  /** The rail's Clients list: which clients are folded, their own names, pins and order, by each client's place
   *  (components/clientsRules.ts). Kept between runs, and apart from the tabs and from which client is in front. */
  clients: ClientsKept;
  setClients: (clients: ClientsKept) => void;
  /** What each open table has selected, told by the table itself for the drawer (TableEditor.tsx). */
  tableSelection: Record<number, TableSelection>;
  selectRows: (tableId: number, selection: TableSelection | null) => void;
  /** The one row each table had selected last, kept while its tab is not in front (a table tells its selection only
   *  while it is shown): what a 3D scene is linked to (features/legacy/scene/LinkPart.tsx). `revision`: the tables'
   *  revision then; a row kept from before any table changed is not offered, as its number may be another's now. */
  rowKept: Record<number, RowKept>;
  archives: Record<number, ArchiveView>;
  inspector: { archiveId: number; detail: EntryDetail } | null;
  logs: LogRecord[];
  jobs: Record<number, Job>;
  bottomOpen: boolean;
  bottomTab: "logs" | "jobs" | "said" | "shelf";
  toasts: Toast[];
  /** Every message of this run, also those that have left the screen (components/messageRules.ts `saidWith`). */
  said: SaidLine[];
  tables: Record<number, TableInfo>;
  /**
   * Bumped after every table edit, stage, undo or redo, anywhere: another table's labels can change with it, so a
   * grid includes this in its fetch key.
   */
  tablesRevision: number;
  /** Goes up when a project opens or closes: a table file's tab starts again, as its names and rows found by name change. */
  projectRun: number;
  /** A row that Find asks a table to show (the list, the row's key and its position); its editor takes it, once. */
  tableFocus: Record<number, TableFocus>;
  /** The list, and the filter in it, that Quick edit or a link asks an open table to show; its editor takes it. */
  askedList: Record<number, { list: string; query?: string }>;
  focusTable: (tableId: number, focus: TableFocus | null) => void;
  /** Backend document id of each open asset tab, by tab key. */
  assetDocs: Record<string, number>;
  /** Tabs holding work not saved yet (a built replacement, typed text), by tab key: what would be lost. */
  pending: Record<string, string>;
  /** The unsaved form of an editor, by tab key: it outlives its tab's time behind another. */
  drafts: Record<string, unknown>;
  /** The .wld each server map tab's client half edits, by table: Save reads it with the tab unmounted. */
  halves: Record<number, { archiveId: number; entry: number; title: string }>;
  confirm: Confirm | null;
  /** Find (Ctrl+K) is open, or busy opening what was chosen in it. */
  finding: "open" | "busy" | null;
  /**
   * Makes `p` the open project. A new project (another folder, or `fresh`: the same project opened again, whose backend
   * archives are gone) starts clean.
   */
  setProject: (p: ProjectView | null, fresh?: boolean) => void;
  /**
   * One project opens, closes or is made at a time: a second answer would drop what the first one opened. `next` gives
   * the project to show; its error is the caller's to tell. False when another one was under way. `guard`: a project
   * open now with unsaved work is asked about first, as on closing it (false: the user kept it).
   */
  switchProject: (next: () => Promise<ProjectView | null>, fresh?: boolean, guard?: boolean) => Promise<boolean>;
  /** Closes the project (back to the start screen), asking first when work would be lost. Table files stay open. */
  closeProject: () => Promise<void>;
  openScreen: (kind: ScreenKind, title: string) => void;
  activate: (key: string) => void;
  /** A table tab with auto-save on saves first (`afterSave`: it has, so a table still dirty asks). */
  /** `waited`: the call after waiting for the tab's running changes. */
  /** `kept`: told, instead of the user being asked, when closing would lose work: the tab stays. */
  closeTab: (key: string, afterSave?: boolean, waited?: boolean, kept?: (title: string) => void) => void;
  /** The auto-save preference (`preferences.json`); off until read at start. */
  autoSave: boolean;
  /** Why the switch is disabled: the file is newer or unreadable, never written, and auto-save is off. */
  autoSaveLocked: string | null;
  /** Saves the preference; a refusal toasts why and leaves auto-save off (turning it off always works). */
  setAutoSave: (on: boolean) => Promise<void>;
  /**
   * Stages a table, one save per table at a time, after the change it is still applying. `auto` validates first and
   * stages nothing with errors.
   */
  saveTable: (tableId: number, auto: boolean) => Promise<SaveOutcome>;
  /**
   * (`behindSave`) A cell commit (`queue`) started during a save or a change runs after it and every commit
   * queued behind it, in order, never refused; any other change during a save gets `refuse` (WAIT); else `run` at once.
   */
  runAfterSave: <T>(tableId: number, run: () => Promise<T>, queue: boolean, refuse: () => T) => Promise<T>;
  setInspector: (v: AppStore["inspector"]) => void;
  /** Queues a batch of log records; they are applied to `logs` once per animation frame ({@link flushLogs}). */
  pushLogs: (records: LogRecord[]) => void;
  setLogs: (r: LogRecord[]) => void;
  jobProgress: (p: JobProgress) => void;
  jobFinished: (f: JobFinished) => void;
  /** Reads the info of every tab of a file again: a job can have changed it. */
  refreshFileTables: () => void;
  /**
   * The job's finish raises no toast (the Jobs panel still shows its result); a toast it raised already is dismissed.
   * For a queue of jobs that reports once at its end.
   */
  quietJob: (jobId: number) => void;
  setBottom: (open: boolean, tab?: AppStore["bottomTab"]) => void;
  /** Shows a toast; returns its id. */
  toast: (tone: Toast["tone"], text: string, sticky?: Toast["sticky"]) => number;
  dismissToast: (id: number) => void;
  /** A table, or something a table shows, was saved into an archive: its open tables are read again. */
  archiveChanged: (archiveId: number) => void;
  /** Gives the table's id, or null when it failed. `file`: a file on disk instead of an archive's entry. `start`: noted before a search for the table (`openStart`). `saved`: as in `openTableFile`. */
  openTable: (archiveId: number, entry: number, focus?: TableFocus, file?: string, list?: string, start?: OpenStart, saved?: string) => Promise<number | null>;
  /** Opens a table file from the disk, with or without a project; without `path` it asks for one. `saved`: for a copy just
   *  written, the start of the message when it does not open ("X was saved, but did not open: "). */
  openTableFile: (path?: string, saved?: string) => Promise<void>;
  /** Opens the table files among the files dropped on the window, and says which it left out. */
  openDropped: (paths: string[]) => Promise<void>;
  setTableInfo: (info: TableInfo) => void;
  /** Every open table, or only `ids`, is shown in the page now. */
  /** The tables `ids` (all without) are shown in the page `label` now, which came `from` there; `unsure`: their texts
   *  may be shown wrong in it (only a page nobody chose can be). */
  setCodePageAll: (label: string, ids?: number[], from?: PageFrom, unsure?: boolean) => void;
  setTableState: (tableId: number, state: TableState) => void;
  askConfirm: (c: Confirm | null) => void;
  /** `asLook`: the file is reached from another document and opens as a look (`Tab.preview`), in the place of the look before it. */
  openAsset: (type: AssetType, archiveId: number, entry: number, title: string, record?: { alpha?: number; look?: ClientTarget["look"]; parts?: ClientPart[]; client?: ClientRow }, asLook?: boolean) => void;
  setAssetDoc: (key: string, id: number | null) => void;
  /** Shows an asset tab's file anew: its document is closed, with what was typed in it, and its
   *  editor opens the file again. */
  reloadTab: (key: string) => Promise<void>;
  setPending: (key: string, what: string | null) => void;
  /** Keeps a tab's form with what closing would lose (null: nothing). A file dialog can answer after its tab closed: then not. */
  setDraft: (key: string, draft: unknown, what: string | null) => void;
}

const LOG_KEEP = 1000;

export { losses } from "./losses";
import { losses } from "./losses";
import { clientKey, heldHalves } from "../lib/drafts";
import { readChanges } from "../lib/legacy/changeLists";
import { forgetKept, NOT_FORGOTTEN } from "../lib/legacy/unsavedKept";

let toastId = 0;
let openFailure = 0;
/** A project that did not open: said until it is closed, or until the next one fails. */
export function saidNotOpened(name: string, e: unknown) {
  const { toast, dismissToast } = useApp.getState();
  dismissToast(openFailure);
  openFailure = toast("error", `${name} did not open: ${errorMessage(e)}`, "message");
}
/** Whether the open project's unsaved work may go, asked when some would be lost: on closing it, or on another opening. */
function mayDiscard(): Promise<boolean> {
  const { project, tables, pending, tabs, askConfirm } = useApp.getState();
  // With no project open, a project's opening still closes the tabs of files opened from a client (setProject):
  // what those hold is asked about too, and so is a 3D scene. A client's own tab, a file's table and Settings stay.
  const goes = (key: string) => tabs.some((t) => t.key === key && (!!t.asset || t.kind === "scene"));
  const lost = project
    ? losses(Object.values(tables).filter((t) => !t.file && t.state.dirty).length, Object.keys(pending).length)
    : losses(0, Object.keys(pending).filter(goes).length);
  if (!lost) return Promise.resolve(true);
  const title = project ? `Close ${project.manifest.name} and discard your work?` : "Open the project and discard your work?";
  return new Promise((answer) => askConfirm({ title, text: lost, yes: project ? "Discard and close" : "Discard and open", onYes: () => answer(true), onNo: () => answer(false) }));
}
/** Whether showing the project `next` starts the tabs over: another project, none, or the same one opened afresh. */
const startsOver = (next: ProjectView | null, fresh = false) => fresh || next === null || next.dir !== useApp.getState().project?.dir;

/** The scene of the tab `key` as the studio last answered it (features/legacy/scene/SceneTab.tsx holds it with the tab). */
const sceneView = (key: string): SceneView | null => (heldByTabs.get(`${key}:turn`) as { latest?: { current: SceneView | null } } | undefined)?.latest?.current ?? null;

/** Closes a scene in the studio, then its tab. `discard`: what no project file holds is given up; without it a scene
 *  that holds such changes is refused ("unsaved") and stays. What could not be cleaned up is said. */
async function closeScene(key: string, docId: number | undefined, discard: boolean, seen?: number): Promise<void> {
  // `seen`: the revision of the scene the yes was given to. The studio closes no scene that changed since over it.
  const left = docId === undefined ? [] : await invoke<string[]>("scene_close", { docId, discard, seen }).catch((e: unknown) => {
    // A scene that is no longer open in the studio has nothing to lose.
    if ((e as { code?: string }).code === "invalid_input") return [];
    throw e;
  });
  const { tabs, activeTab, toast } = useApp.getState();
  const i = tabs.findIndex((t) => t.key === key);
  const next = tabs.filter((t) => t.key !== key);
  const pending = { ...useApp.getState().pending };
  delete pending[key];
  useApp.setState({ tabs: next, pending, activeTab: activeTab === key ? (next[Math.max(0, Math.min(i, next.length) - 1)]?.key ?? "dashboard") : activeTab });
  dropHeld(key);
  left.forEach((line) => toast("warn", line, true));
}

/** Closes every scene, as each tab's own close does, for a project that opens or closes. `given`: the scenes whose
 *  changes were asked about and given up. One that cannot be closed keeps its tab, and says why. */
async function closeScenes(given: ReadonlyMap<string, number | undefined>, typed: ReadonlyMap<string, string>): Promise<void> {
  for (const t of useApp.getState().tabs.filter((t) => t.kind === "scene")) {
    // What was typed after the question is in no step, so the studio knows nothing of it, and nobody was asked
    // about it: the scene keeps its tab with it.
    const now = typedIn(t.key);
    if (typedSince(typed.get(t.key), now, typedMark(heldByTabs, t.key))) {
      useApp.getState().toast("warn", `The scene ${t.title} was not closed: it has ${now}, typed meanwhile and not made a step. It stays open with what was typed.`, true);
      continue;
    }
    await closeScene(t.key, t.scene?.docId, given.has(t.key), given.get(t.key)).catch((e: unknown) => void useApp.getState().toast("error", `The scene ${t.title} was not closed: ${errorMessage(e)}`, true));
  }
}

/** What is typed in the scene of the tab `key` and not made a step, in words; null with nothing typed. */
const typedIn = (key: string): string | null => typedHeld(heldByTabs, key, sceneView(key)?.objects ?? []);

/** What is typed in each scene now, as a mark: what a question about giving work up is asked over ([`typedSince`]). */
const scenesTyped = (): Map<string, string> => new Map(useApp.getState().tabs.filter((t) => t.kind === "scene").map((t) => [t.key, typedMark(heldByTabs, t.key)]));

/** The scenes that hold unsaved changes now, each with its revision as the studio last answered it: what a yes to
 *  giving work up is given to. A scene that changes after this is not closed over that yes (the studio refuses). */
const scenesAsked = (): Map<string, number | undefined> => {
  const { tabs, pending } = useApp.getState();
  return new Map(tabs.filter((t) => t.kind === "scene" && t.key in pending).map((t) => [t.key, sceneView(t.key)?.revision]));
};

/** The project being opened, made or closed. */
let switching: Promise<unknown> | null = null;
/** An open dialog or form. */
export const FORMS = '[role="dialog"], [data-form]';

const DASHBOARD: Tab = { key: "dashboard", kind: "dashboard", title: "Home" };

/** A look as a tab like the others. */
const kept = ({ preview: _preview, ...tab }: Tab): Tab => tab;

/** What opens a closing tab again (tabRules.ts `ClosedTab`), or null for one that cannot be: a client's own tab, a
 *  3D scene (its steps are given up or saved as it closes) and a tab whose file is gone. */
function closedOf(tab: Tab, tables: Record<number, TableInfo | undefined>): ClosedTab<Tab> | null {
  if (tab.gone || tab.kind === "archive" || tab.kind === "scene" || tab.kind === "dashboard") return null;
  if (tab.kind === "table") {
    const t = tab.tableId === undefined ? undefined : tables[tab.tableId];
    if (!t) return null;
    return t.file ? { title: tab.title, table: { file: t.file } } : { title: tab.title, archiveId: t.archiveId, table: { archiveId: t.archiveId, entry: t.entry } };
  }
  // A file's viewer or a page of the studio: the tab as it was. Its document is opened anew by its editor.
  const { opened: _opened, preview: _preview, pinned: _pinned, ...plain } = tab;
  return { title: tab.title, ...(tab.archiveId !== undefined && { archiveId: tab.archiveId }), tab: plain };
}

/** Whether a tab is a map's: a server map's table, or a client's world file. Such a tab is never on screen with
 *  another (components/panes.ts `shownIn`): the map editor is as it was with one area. */
export const isMapTab = (tab: Pick<Tab, "tableId" | "asset">, tables: Record<number, { schemaId: string } | undefined>): boolean =>
  tab.asset?.type === "world" || (tab.tableId !== undefined && isServerMap(tables[tab.tableId]?.schemaId ?? ""));

/** The tabs shown alone, by key, for the tabs and tables as they are now (a hook's values, or the store's): the maps,
 *  and every tab while the workspace is too `narrow` for two areas. */
export const aloneTabs = (tabs: readonly Tab[], tables: Record<number, { schemaId: string } | undefined>, narrow: boolean) => {
  const maps = new Set(tabs.filter((t) => isMapTab(t, tables)).map((t) => t.key));
  return (key: string) => narrow || maps.has(key);
};

/** What a table has selected: the list shown, how many rows, and the one row and its columns when it is one. The
 *  objects are the table's own, as it read them: nothing is copied or kept beyond the selection. */
export interface TableSelection {
  list: Step[];
  /** Rows selected, and rows in the list (unfiltered). */
  rows: number;
  count: number;
  row: RowView | undefined;
  columns: ColumnView[];
  identityField: string | null;
}

/** One row a table had selected: its list, its number there and what it is called. */
export interface RowKept { list: Step[]; index: number; name: string; revision: number }

/** The open tabs arranged in `shape` (panes.ts `arranged`), or why they cannot be: a refusal changes nothing. `note`:
 *  what is said when there were too few documents to fill every area. */
function arrangedNow(s: Pick<AppStore, "tabs" | "tables" | "activeTab" | "layout" | "narrow">, shape: Shape): { why: string } | { layout: Layout; note: string | null } {
  if (shape !== "one" && s.narrow) return { why: "The window is too narrow for two tabs side by side: make it wider first" };
  const { layout, short } = arranged(s.tabs, s.activeTab, s.layout, shape, (t) => canGoBeside(t, isMapTab(t as Tab, s.tables)));
  const areas = SHAPE_AREAS[shape];
  if (shape !== "one" && short === areas - 1) return { why: "Nothing else is open that can stand in an area of its own: open another table, file or model first" };
  return { layout, note: short > 0 ? `${areas - short} of ${areas} areas are filled: open ${short === 1 ? "another document" : `${short} more documents`} for the rest` : null };
}

/** Where the layout is kept between runs (components/panes.ts `toKeep`). */
const LAYOUT_KEY = "studio.layout";
/** Where the drawer's choice is kept between runs (features/drawer/rules.ts `drawerToKeep`). */
const DRAWER_KEY = "studio.drawer";
function keptDrawer(): string | null {
  try {
    return localStorage.getItem(DRAWER_KEY);
  } catch {
    return null; // storage switched off: the plain drawer
  }
}
/** Where the place of Details is kept between runs (features/drawer/place.ts `placingToKeep`). */
const PLACING_KEY = "studio.details.place";
function keptPlacing(): string | null {
  try {
    return localStorage.getItem(PLACING_KEY);
  } catch {
    return null; // storage switched off: docked at the right, as at the first run
  }
}
function keptSession(): string | null {
  try {
    return localStorage.getItem(SESSION_KEPT);
  } catch {
    return null; // storage switched off: nothing to offer
  }
}
/** Whether this run has had a tab that can open again; until then the run before stays on offer. */
let everOpened = false;
let sessionKept: string | null = null;
let notKeptSaid = false;
function keepSession(session: KeptSession, left: readonly Kept[], said?: Pick<KeptSession, "more" | "lost">): void {
  const text = sessionToKeep(session, left, said);
  if (text === sessionKept) return;
  try {
    localStorage.setItem(SESSION_KEPT, text);
    sessionKept = text;
  } catch (e) {
    // Not kept: the next start would offer what was kept before this, or nothing. Said once; tried again at the next change.
    if (notKeptSaid) return;
    notKeptSaid = true;
    useApp.getState().toast("warn", `What is open could not be kept for the next start: ${errorMessage(e)}`, "message");
  }
}
function keptRail(): string | null {
  try {
    return localStorage.getItem(RAIL_KEPT);
  } catch {
    return null; // storage switched off: the wide rail
  }
}
function keptClients(): string | null {
  try {
    return localStorage.getItem(CLIENTS_KEPT);
  } catch {
    return null; // storage switched off: every client unfolded, by its own name
  }
}
function keptLayout(): string | null {
  try {
    return localStorage.getItem(LAYOUT_KEY);
  } catch {
    return null; // storage switched off: the plain layout
  }
}

let typed = 0;
document.addEventListener("input", () => typed++, true);
/** Taken when the user asks for a table, before any search for it. */
export const openStart = (): OpenStart => ({ tab: useApp.getState().activeTab, typed });

/** Whether the tab `key`, ready now, opens behind. One that takes the front is where the same opening goes on from. */
function behind(start: OpenStart, key: string, editing = false): boolean {
  // A project opened or closed meanwhile closes tabs and puts Home in front: that is not the user's move.
  const tab = useApp.getState().tabs.some((t) => t.key === start.tab) ? start.tab : DASHBOARD.key;
  const held = opensBehind({ ...start, tab }, openStart(), key, editing);
  if (!held) start.tab = key;
  return held;
}

export const useApp = create<AppStore>((set, get) => ({
  project: null,
  tabs: [DASHBOARD],
  activeTab: "dashboard",
  layout: fromKept(keptLayout()),
  recent: ["dashboard"],
  closed: [],
  pinTab: (key, on) =>
    set((s) => {
      if (key === "dashboard" || !s.tabs.some((t) => t.key === key && !t.pinned === on)) return {};
      const { pinned: _pinned, preview: _preview, ...plain } = s.tabs.find((t) => t.key === key)!;
      return { tabs: [...ordered(s.tabs.map((t) => (t.key !== key ? t : on ? { ...plain, pinned: true as const } : plain)))] };
    }),
  keepTab: (key) => set((s) => (s.tabs.some((t) => t.key === key && t.preview) ? { tabs: s.tabs.map((t) => (t.key === key ? kept(t) : t)) } : {})),
  placeTab: (key, before) =>
    set((s) => {
      const tabs = movedTo(s.tabs, key, before);
      return tabs === s.tabs ? {} : { tabs: [...tabs] };
    }),
  reopenTab: () => {
    const s = get();
    const one = reopenable(s.closed, new Set(Object.keys(s.archives).map(Number)));
    if (!one) return s.closed.length ? "The closed tabs were of clients that are closed now: open the client first" : "No tab was closed that can be opened again";
    set({ closed: s.closed.filter((c) => c !== one) });
    if (one.table) void ("file" in one.table ? get().openTableFile(one.table.file) : get().openTable(one.table.archiveId, one.table.entry));
    else if (one.tab) {
      const tab = one.tab;
      // The tab as it was; one open under its key meanwhile comes to the front instead.
      set((now) => (now.tabs.some((t) => t.key === tab.key) ? { activeTab: tab.key } : { tabs: [...now.tabs, tab], activeTab: tab.key }));
    }
    return null;
  },
  tabWalk: null,
  walkTabs: (step) => {
    const s = get();
    const open = new Set(s.tabs.map((t) => t.key));
    // The order is the one the walk began with; a tab closed meanwhile is no place in it.
    const order = (s.tabWalk?.order ?? walkOrder(s.recent, s.tabs, s.activeTab)).filter((k) => open.has(k));
    if (order.length < 2) return void (s.tabWalk && set({ tabWalk: null }));
    const at = stepIn(order.length, Math.max(0, order.indexOf(s.activeTab)), step);
    set({ tabWalk: { order, at, from: s.tabWalk?.from ?? s.activeTab }, activeTab: order[at]! });
  },
  endWalk: () =>
    set((s) => (s.tabWalk ? { tabWalk: null, recent: recentAfter(s.recent, s.tabs, s.tabWalk.from, s.activeTab) } : {})),
  moveTab: (key, to) => {
    const { tabs, tables, activeTab, layout } = get();
    const tab = tabs.find((t) => t.key === key);
    if (!tab) return "That tab is no longer open";
    const map = isMapTab(tab, tables);
    if (to >= 1 && get().narrow) return "The window is too narrow for two tabs side by side: make it wider first";
    if (to >= 1 && !canGoBeside(tab, map)) return `${tab.title} stays where it is: ${map ? "a map is shown alone, with the whole window" : "there is one of this page"}`;
    // A value being edited in it would be dropped with its editor only if the tab were drawn anew: it is not (App.tsx).
    set(moved(tabs, activeTab, layout, key, to));
    // A look given a place of its own is a tab like the others.
    get().keepTab(key);
    return null;
  },
  moveSplit: (by, down) =>
    set((s) => {
      const at = by === null ? resized(Number.NaN, 0) : resized((down ? s.layout.down : s.layout.split) ?? Number.NaN, by);
      return { layout: { ...s.layout, [down ? "down" : "split"]: at } };
    }),
  arrange: (shape) => {
    const got = arrangedNow(get(), shape);
    if ("why" in got) return got.why;
    set({ layout: got.layout });
    return got.note;
  },
  applyLayout: (named) => {
    const got = arrangedNow(get(), named.shape);
    if ("why" in got) return got.why;
    set((s) => ({
      layout: { ...got.layout, split: named.split, down: named.down },
      // A layout is of the whole workspace: what it says of Details holds beside every kind of document.
      ...(named.details && { drawer: named.details === "hidden" ? { open: false, tab: s.drawer.tab } : { open: true, tab: named.details } }),
      placing: placingLaid(named, s.placing),
    }));
    return got.note;
  },
  resetLayout: () => set({ layout: fromKept(null) }),
  resetWorkspace: () => set({ layout: fromKept(null), drawer: drawerFromKept(null), rail: railFromKept(null), placing: placingFromKept(null) }),
  narrow: false,
  roomy: false,
  setRoom: (width) => {
    const narrow = !fitsTwo(width), roomy = fitsDrawer(width, 2);
    if (get().narrow !== narrow || get().roomy !== roomy) set({ narrow, roomy });
  },
  drawer: drawerFromKept(keptDrawer()),
  // Shown or hidden is a choice for the kind of document in front (drawer/rules.ts `chosen`); the tab is one for all.
  // Only these two parts are taken from `next`: a caller that hands the whole state back must not undo a kind's choice.
  setDrawer: ({ open, tab }) =>
    set((s) => {
      const base = typeof open === "boolean" ? chosen(s.drawer, detailsKindOf(s.tabs.find((t) => t.key === s.activeTab)), open) : s.drawer;
      return { drawer: tab ? { ...base, tab } : base };
    }),
  placing: placingFromKept(keptPlacing()),
  setPlacing: (next) => set((s) => ({ placing: { ...s.placing, ...next } })),
  lastSession: sessionFromKept(keptSession()),
  dismissSession: () => {
    set({ lastSession: NO_SESSION });
    // Dismissed in a run that opened nothing: there is nothing to offer the next time either.
    if (!everOpened) keepSession(NO_SESSION, []);
  },
  reopening: null,
  rail: railFromKept(keptRail()),
  setRail: (rail) => set({ rail }),
  clients: clientsFromKept(keptClients()),
  setClients: (clients) => set({ clients }),
  tableSelection: {},
  rowKept: {},
  selectRows: (tableId, selection) =>
    set((s) => {
      const rest = { ...s.tableSelection };
      if (selection) rest[tableId] = selection;
      else delete rest[tableId];
      // Several rows, or none, while the table is shown take the kept row back; a table that leaves the screen does not.
      const one = selection?.rows === 1 && selection.row ? selection.row : null;
      if (!selection || (one && s.rowKept[tableId]?.index === one.index && s.rowKept[tableId]?.revision === s.tablesRevision)) return { tableSelection: rest };
      const rowKept = { ...s.rowKept };
      if (one) rowKept[tableId] = { list: selection.list, index: one.index, name: one.name?.trim() || one.label, revision: s.tablesRevision };
      else delete rowKept[tableId];
      return { tableSelection: rest, rowKept };
    }),
  archives: {},
  inspector: null,
  logs: [],
  jobs: {},
  bottomOpen: false,
  bottomTab: "logs",
  toasts: [],
  said: [],
  tables: {},
  tablesRevision: 0,
  projectRun: 0,
  tableFocus: {},
  askedList: {},
  assetDocs: {},
  pending: {},
  drafts: {},
  halves: {},
  confirm: null,
  finding: null,

  setProject: (project, fresh = false) => {
    const reset = startsOver(project, fresh);
    // Table files on the disk and the clients opened directly are the app's, not the project's: their tabs stay open (and
    // in front) across the reset, as the backend keeps their documents. So does Settings: it is the studio's own page,
    // open with or without a project, and shows the project's part for the project there is. A scene still here is one
    // the studio did not close (closeScenes): without its tab it could not be reached.
    const files = Object.fromEntries(Object.entries(get().tables).filter(([, t]) => t.file));
    const clients = get().archives;
    const kept = get().tabs.filter((t) => (t.tableId !== undefined && t.tableId in files) || (t.kind === "archive" && t.archiveId !== undefined && t.archiveId in clients) || t.kind === "settings" || t.kind === "scene");
    const has = (key: string) => key === DASHBOARD.key || kept.some((t) => t.key === key);
    const still = <T>(byTab: Record<string, T>) => Object.fromEntries(Object.entries(byTab).filter(([key]) => has(key)));    // The tabs that go take their model documents with them: a tab opened later under the same key starts clean.
    if (reset) for (const t of get().tabs) if (!has(t.key)) letGoModelDocs(t.key, t.asset?.type === "model");
    set(() => ({
      project,
      ...(reset
        ? {
            tabs: [DASHBOARD, ...kept],
            activeTab: has(get().activeTab) ? get().activeTab : "dashboard",
            archives: clients, inspector: null, tables: files, tableFocus: {}, askedList: {}, projectRun: get().projectRun + 1,
            assetDocs: {}, pending: still(get().pending), drafts: still(get().drafts),
          }
        : {}),
    }));  },

  switchProject: async (next, fresh, guard) => {
    const busy = () => (switching ? (get().toast("warn", "A project is still opening or closing: try again in a moment"), true) : false);
    if (busy()) return false;
    // What was unsaved when the user was asked is what was given up; a scene changed since is not, whether the
    // step landed under the question or while the project opened: it keeps its tab, and that is said.
    let given = scenesAsked();
    let typed = scenesTyped();
    if (guard) {
      if (valueBeingEdited(get().pending)) return get().toast("warn", "A value is being edited: Enter keeps it, Escape drops it; then try again"), false;
      // A scene's step still being made is in before the question is put.
      await Promise.allSettled(beingMade());
      if (busy()) return false;
      given = scenesAsked();
      typed = scenesTyped();
      if (!(await mayDiscard()) || busy()) return false;
    }
    const run = next().then(async (p) => {
      if (startsOver(p, fresh)) await closeScenes(given, typed);
      get().setProject(p, fresh);
    });
    switching = run.catch(() => undefined);
    try {
      await run;
      return true;
    } finally {
      switching = null;
    }
  },

  closeProject: async () => {
    const { project, tables, pending, jobs, toast } = get();
    if (!project) return;
    if (valueBeingEdited(pending)) return void toast("warn", "A value is being edited: Enter keeps it, Escape drops it; then close the project again");
    const own = Object.values(tables).filter((t) => !t.file);
    // A change or a save still being applied is in before deciding what would be lost.
    const writes = runningWrites();
    if (writes.length) toast("info", "Files are still being written: the project closes when that is done");
    const changing = [...stillWorking(own), ...writes];
    if (changing.length) return void Promise.allSettled(changing).then(() => get().closeProject());
    if (Object.values(jobs).some((j) => !j.finished))
      return void toast("warn", "A job is still running: wait for it or cancel it under Jobs, then close the project");
    // Asked there, as on another project's opening: the yes is given to each scene as it is when the question is put.
    try {
      await get().switchProject(async () => (await api.projectClose(), null), undefined, true);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  },

  openScreen: (kind, title) => {
    const key = kind;
    const { tabs } = get();
    if (!tabs.some((t) => t.key === key)) set({ tabs: [...tabs, { key, kind, title }] });
    set({ activeTab: key });
  },

  activate: (key) => set({ activeTab: key }),

  autoSave: false,
  autoSaveLocked: null,
  setAutoSave: async (on) => {
    const r = await api.prefsSetTableAutoSave(on).catch((e: unknown) => ({ error: errorMessage(e) }));
    const { autoSave, error } = autoSaveWritten(on, r);
    set({ autoSave });
    if (error) get().toast("error", error);
  },
  saveTable: (tableId, auto) => saveOnce(tableId, auto),
  runAfterSave: behindSave((tableId) => saveOnce.running(tableId), runningChange),

  closeTab: (key, afterSave, waited = false, kept) => {
    const { tabs, tables } = get();
    const tab = tabs.find((t) => t.key === key);
    if (!tab || key === "dashboard") return;
    if (tab.kind === "scene") {
      // A scene is closed by the studio, which knows whether it holds what no project file does.
      const close = (discard: boolean, seen?: number) => closeScene(key, tab.scene?.docId, discard, seen);
      const failed = (e: unknown) => void get().toast("error", errorMessage(e), true);
      const ask = () => {
        // The yes is given to the scene as it is when the question is put: should a step still land under the
        // question, the studio refuses the closing and says so, and nothing is given up unseen.
        const seen = sceneView(key)?.revision;
        get().askConfirm({ title: "Discard unsaved work?", text: `${tab.title} holds changes that are in no project file. Closing discards them.`, yes: "Discard and close", onYes: () => void close(true, seen).catch(failed) });
      };
      const go = () =>
        void close(false).catch((e: unknown) => {
          if ((e as { code?: string }).code !== "unsaved") return failed(e);
          if (kept) kept(tab.title);
          else ask();
        });
      // A change still being made (the name given by the very click on ×) is in before anything is decided or asked.
      void Promise.allSettled(beingMade()).then(() => {
        if (!get().tabs.some((t) => t.key === key)) return;
        // What was typed and not made a step is in no file of kept steps: the tab takes it along, so it is asked.
        const typed = typedHeld(heldByTabs, key, sceneView(key)?.objects ?? []);
        if (!typed) return go();
        get().askConfirm({ title: "Close and drop what was typed?", text: `${tab.title} has ${typed}, typed and not made a step. Closing the tab drops that. Steps already made are asked about separately.`, yes: "Drop it and close", onYes: go });
      });
      return;
    }
    // This tab's table, or every table of a closing archive.
    const affected = Object.values(tables).filter((t) =>
      tab.kind === "table" ? t.tableId === tab.tableId : tab.kind === "archive" && t.archiveId === tab.archiveId,
    );
    // A change still being applied (the blur commit of a click on ×) is in before deciding what to save or
    // ask; an archive waits for each of its tables'.
    const running = stillWorking(affected);
    const ids = affected.map((t) => t.tableId);
    // A typed commit refused meanwhile keeps its text in a toast that stays: no editor comes back in a closing tab.
    if (running.length) return void closeAfter(ids, running, () => get().closeTab(key, afterSave, true, kept));
    // A value being edited, or a refused one coming back into its cell, is never dropped by the close.
    const held = holdClose(ids, waited, get().pending);
    if (held) return void get().toast("warn", held);
    const dirty = affected.filter((t) => t.state.dirty);
    // The tabs closing with it that can hold pending work: this one, and every asset tab of a closing archive.
    const assetTabs = tabs.filter((t) => (t.key === key ? t.kind !== "table" : (t.asset || t.kind === "legacyfile") && tab.kind === "archive" && t.archiveId === tab.archiveId));
    // A tab whose model steps stay open in a tab that is not closing loses nothing by closing.
    const closing = assetTabs.map((t) => t.key);
    const pendingAssets = assetTabs.filter((t) => get().pending[t.key] && !keptByOthers(t.key, closing));
    // A server map's client half (its .wld edits) closes with its table.
    const halves = heldHalves(ids, get().pending);
    const proceed = () => {
      // What the closing map tabs kept of their unsaved edits on the disk goes with them: saved, or given up here.
      // Before their tables and client close in the backend, which is how a map's folder is found.
      const forgotten = forgetKept(ids).then((why) => void (why && get().toast("warn", NOT_FORGOTTEN(why), true)));
      const docs = { ...get().assetDocs };
      let pending = { ...get().pending };
      const drafts = { ...get().drafts };
      for (const k of ids.map(clientKey)) {
        delete pending[k];
        delete drafts[k];
      }
      const files = { ...get().halves };
      for (const id of ids) delete files[id];
      for (const t of assetTabs) {
        const id = docs[t.key];
        // A closing archive drops its documents in the backend itself.
        if (id !== undefined && t.asset && tab.kind !== "archive") void closeAssetDoc(t.asset.type, id);
        // A tab left alone on a model's steps says so at once: the next tab closed in the same go may be that one.
        pending = withSaid(pending, letGoModelDocs(t.key, t.asset?.type === "model" && tab.kind !== "archive"));
        delete docs[t.key];
        delete pending[t.key];
        delete drafts[t.key];
      }
      set({ assetDocs: docs, pending, drafts, halves: files });
      const rest = { ...get().tables };
      for (const t of affected) {
        delete rest[t.tableId];
        if (tab.kind === "table") void forgotten.then(() => api.tableClose(t.tableId)).catch((e) => get().toast("error", errorMessage(e), true));
      }
      const gone = new Set([...affected.map((t) => `table:${t.tableId}`), ...assetTabs.map((t) => t.key)]);
      const current = get().tabs;
      const i = current.findIndex((t) => t.key === key);
      if (tab.archiveId !== undefined && tab.kind === "archive") {
        const closing = tab.archiveId;
        void forgotten.then(() => api.archiveClose(closing)).catch((e) => get().toast("error", `The client was not closed in the studio's own part, so its files stay held: ${errorMessage(e)}`, true));
        const archives = { ...get().archives };
        delete archives[tab.archiveId];
        set({ archives, inspector: get().inspector?.archiveId === tab.archiveId ? null : get().inspector });
      }
      const next = current.filter((t) => t.key !== key && !gone.has(t.key));
      const active = get().activeTab;
      // What opens it again (Ctrl+Shift+T). A closing client takes its tabs' way back with it.
      const again = closedOf(tab, tables);
      const open = tab.kind === "archive" ? get().closed.filter((c) => c.archiveId !== tab.archiveId) : get().closed;
      set({
        closed: again ? withClosed(open, again) : open,
        tables: rest,
        tabs: next,
        activeTab: active === key || gone.has(active) ? (next[Math.max(0, Math.min(i, next.length) - 1)]?.key ?? "dashboard") : active,
      });
    };
    const lost = losses(dirty.length, pendingAssets.length + halves.length);
    if (lost) {
      const only = pendingAssets.length === 1 && dirty.length === 0 && !halves.length ? pendingAssets[0] : undefined;
      const ask = (text: string) =>
        kept ? kept(tab.title) : get().askConfirm({
          title:
            tab.kind === "archive"
              ? "Close the archive and discard its changes?"
              : only
                ? "Discard unsaved work?"
                : "Discard unsaved table edits?",
          text,
          yes: "Discard and close",
          onYes: proceed,
        });
      const table = tab.kind === "table" ? dirty[0] : undefined;
      if (table && closeAction({ dirty: true, autoSave: get().autoSave, afterSave: !!afterSave, byHand: savesByHand(table) }) === "save") {
        // Auto-save saves a closing table first; a refused save asks, with the reason.
        void get()
          .saveTable(table.tableId, true)
          .then((o) => {
            if (o.ok) return get().closeTab(key, true, false, kept);
            const why = o.problems.find((p) => p.severity === "error")?.message;
            ask(`${table.title} has edits that are not saved. ${why ? `${o.message} (${why})` : o.held ? o.message.replace(/\.$/, "") : `Saving failed: ${o.message}`}. Closing discards them.`);
          });
        return;
      }
      ask(
        only
          ? `${only.title}: ${get().pending[only.key]}. Closing discards it.`
          : dirty.length === 1 && pendingAssets.length === 0 && !halves.length
            ? `${dirty[0]?.title} has edits that are not saved. Closing discards them.`
            : halves.length && tab.kind === "table" && pendingAssets.length === 0
            ? `${tab.title}: ${dirty.length ? "the server map and " : ""}the client's map: edits that are not saved. Closing discards them; Save keeps both.`
            : lost,
      );
      return;
    }
    proceed();
  },

  setInspector: (inspector) => (newTurn(), set({ inspector })), // an entry still being read is not shown over it

  pushLogs: (records) => queueLogs(records),
  // The records `logs_recent` gave, then any newer ones already shown (a batch can arrive before its answer).
  setLogs: (logs) =>
    set((s) => {
      const last = logs.at(-1)?.seq ?? -1;
      return { logs: logs.concat(s.logs.filter((r) => r.seq > last)).slice(-LOG_KEEP) };
    }),

  jobProgress: (p) =>
    set((s) => ({
      jobs: { ...s.jobs, [p.jobId]: { ...p, startedMs: s.jobs[p.jobId]?.startedMs ?? Date.now() } },
    })),
  jobFinished: (f) => {
    set((s) => {
      const job = s.jobs[f.jobId] ?? { jobId: f.jobId, label: f.label, done: 0, total: 0, startedMs: Date.now() };
      return { jobs: { ...s.jobs, [f.jobId]: { ...job, finished: f } } };
    });
    get().refreshFileTables();
    if (quietJobs.delete(f.jobId)) return;
    // A job can finish before the command that started it answers: kept a moment, so a queue that makes it quiet
    // then can take its toast back.
    const toast = get().toast(f.ok ? (f.cancelled ? "warn" : "ok") : "error", `${f.label}: ${f.message}`);
    jobToasts.set(f.jobId, toast);
    setTimeout(() => jobToasts.delete(f.jobId), 10_000);
  },
  refreshFileTables: () => {
    for (const t of Object.values(get().tables)) {
      if (t.archiveId === 0)
        void upToDate(() => api.tableInfo(t.tableId), () => get().tables[t.tableId]).then(get().setTableInfo).catch(() => undefined);
    }
  },
  quietJob: (jobId) => {
    const toast = jobToasts.get(jobId);
    if (toast !== undefined) {
      jobToasts.delete(jobId);
      get().dismissToast(toast);
    } else if (!get().jobs[jobId]?.finished) {
      quietJobs.add(jobId);
    }
  },

  setBottom: (bottomOpen, tab) => set((s) => ({ bottomOpen, bottomTab: tab ?? s.bottomTab })),

  toast: (tone, text, sticky) => {
    const id = ++toastId;
    // A message is pushed out by newer ones and goes by itself after a while: the line of it stays to be read again.
    set((s) => ({ toasts: keepToasts(s.toasts, { id, tone, text, sticky }), said: saidWith(s.said, { id, tone, text, at: Date.now() }) }));
    return id;
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  archiveChanged: (archiveId) => {
    set((s) => ({ tablesRevision: s.tablesRevision + 1 }));
    for (const t of Object.values(get().tables)) {
      if (t.archiveId === archiveId)
        void upToDate(() => api.tableInfo(t.tableId), () => get().tables[t.tableId]).then(get().setTableInfo).catch(() => undefined);
    }
  },
  openTableFile: async (file, saved) => {
    const start = openStart();
    const path = file ?? (await api.pickFile("Open a table file", TABLE_FILES, "Tables"));
    if (!path) return;
    while (switching) await switching;
    await get().openTable(0, 0, undefined, path, undefined, start, saved);
  },
  openDropped: async (paths) => {
    const { pending, toast } = get();
    const { tables, others } = droppedTables(paths);
    if (others.length) toast("warn", `Only pictures, ${TABLE_FILES_TEXT} open by dropping them here. Left out: ${others.join(", ")}`);
    if (!tables.length) return;
    // Another tab in front would take away what is being typed or answered.
    if (valueBeingEdited(pending)) return void toast("warn", "A value is being edited: Enter keeps it, Escape drops it; then drop the file again");
    if (document.querySelector(FORMS)) return void toast("warn", "Finish or close the open form, then drop the file again");
    const start = openStart();
    while (switching) await switching;
    for (const path of tables) await get().openTable(0, 0, undefined, path, undefined, start);
  },
  openTable: async (archiveId, entry, focus, file, list, start = openStart(), saved = "") => {
    try {
      const info = await forStore(() => (file ? api.tableOpenFile(file) : api.tableOpen(archiveId, entry)));
      showTable(info, start, !!file || list !== undefined || !!focus, list, undefined, focus);
      return info.tableId;
    } catch (e) {
      get().toast("error", saved + errorMessage(e));
      return null;
    }
  },
  setTableInfo: (info) =>
    set((s) => {
      const known = s.tables[info.tableId];
      return known ? { tables: { ...s.tables, [info.tableId]: { ...info, state: newestState(known.state, info.state) } } } : {};
    }),
  setCodePageAll: (label, ids, from, unsure = false) =>
    set((s) => ({
      // A page that was chosen is not unsure; where it came from is kept when the caller does not say.
      tables: Object.fromEntries(Object.entries(s.tables).map(([k, t]) => [k, ids && !ids.includes(t.tableId) ? t : { ...t, codePage: label, pageFrom: from ?? t.pageFrom, pageUnsure: unsure }])),
      tablesRevision: s.tablesRevision + 1,
    })),
  setTableState: (tableId, state) =>
    set((s) => {
      const info = s.tables[tableId];
      return info
        ? { tables: { ...s.tables, [tableId]: { ...info, state: newestState(info.state, state) } }, tablesRevision: s.tablesRevision + 1 }
        : { tablesRevision: s.tablesRevision + 1 };
    }),
  focusTable: (tableId, focus) =>
    set((s) => {
      const rest = { ...s.tableFocus };
      if (focus) rest[tableId] = focus;
      else delete rest[tableId];
      return { tableFocus: rest };
    }),
  askConfirm: (confirm) => {
    const before = get().confirm;
    set({ confirm });
    before?.onNo?.();
  },
  openAsset: (type, archiveId, entry, title, record, asLook = false) => {
    const { alpha, look, parts, client } = record ?? {};
    // The look this one takes the place of, if any: closed below, once the new tab is in front.
    const before = asLook ? get().tabs.find((t) => t.preview) : undefined;
    // A client's file names its client.
    const short = assetTitle(get().archives[archiveId]?.client?.name, title);
    // One mesh drawn by two records with another alpha byte is two tabs; so are two rows' models from one table (the tab is
    // named after the row).
    const key = `asset:${archiveId}:${entry}${alpha === undefined ? "" : `:a${alpha}`}${look || parts ? `:${JSON.stringify(look ?? parts)}:${title}` : ""}`;
    // The tab showing this file now, wherever Refresh moved it; a new one never takes a key a moved tab has.
    set((s) => {
      const open = s.tabs.find((t) => keyNow(t) === key);
      // Open already: it comes to the front; opened in full, a look becomes a tab like the others.
      if (open) return { activeTab: open.key, ...(!asLook && open.preview && { tabs: s.tabs.map((t) => (t === open ? kept(t) : t)) }) };
      const free = freeKey(s.tabs, key);
      return { tabs: [...s.tabs, { key: free, kind: "asset", title: short, archiveId, asset: { type, entry, ...(alpha !== undefined && { alpha }), ...(look && { look }), ...(parts && { parts }), ...(client && { client }) }, ...(asLook && { preview: true as const }) }], activeTab: free };
    });
    // The look before gives its place to this one. Should it hold work after all, it stays, as a tab like the others.
    if (before && get().activeTab !== before.key && get().tabs.some((t) => t.key === before.key && t.preview)) get().closeTab(before.key, false, false, () => get().keepTab(before.key));
  },
  reloadTab: async (key) => {
    const tab = get().tabs.find((t) => t.key === key);
    if (!tab?.asset) return;
    const id = get().assetDocs[key];
    try {
      if (id !== undefined) await closeAssetDoc(tab.asset.type, id);
    } catch (e) {
      return void get().toast("error", `${tab.title} could not be shown anew: ${errorMessage(e)}`, "message");
    }
    set((s) => {
      const [docs, drafts] = [{ ...s.assetDocs }, { ...s.drafts }];
      const pending = withSaid(s.pending, letGoModelDocs(key, tab.asset?.type === "model"));
      delete docs[key];
      delete pending[key];
      delete drafts[key];
      const tabs = s.tabs.map((t) => (t.key === key ? { ...t, opened: (t.opened ?? 0) + 1 } : t));
      return { assetDocs: docs, pending, drafts, tabs };
    });
  },
  setAssetDoc: (key, id) =>
    set((s) => {
      const docs = { ...s.assetDocs };
      if (id === null) delete docs[key];
      else docs[key] = id;
      return { assetDocs: docs };
    }),
  setPending: (key, what) =>
    set((s) => {
      if ((s.pending[key] ?? null) === what) return {};
      const pending = { ...s.pending };
      if (what === null) delete pending[key];
      else pending[key] = what;
      return { pending };
    }),
  setDraft: (key, draft, what) => {
    // A tab's own key, or a server map tab's client half (clientKey).
    if (!get().tabs.some((t) => t.key === key || (t.kind === "table" && t.tableId !== undefined && clientKey(t.tableId) === key))) return;
    set((s) => ({ drafts: { ...s.drafts, [key]: draft ?? undefined } }));
    get().setPending(key, what);
  },
}));

// Open clients of one name are told apart wherever a client is named (the rail, tabs, the title line, the status bar,
// Quick edit, Review): each takes the folders above it that the others do not share, and has its own name again when
// it is the only one left. Whoever puts a client into the store or takes one out, the names follow.
const namesGiven = new Map<number, KeptName>();
useApp.subscribe((s, was) => {
  if (s.archives === was.archives) return;
  const clients = Object.values(s.archives).flatMap((a) => (a.client ? [{ id: a.id, name: a.client.name, path: a.path }] : []));
  const changed = renames(clients, namesGiven);
  if (changed.size === 0) return;
  const archives = { ...s.archives };
  for (const [id, { now }] of changed) {
    const a = archives[id];
    if (a?.client) archives[id] = { ...a, client: { ...a.client, name: now } };
  }
  const clientOf = (t: Tab) => t.archiveId ?? (t.tableId !== undefined && !s.tables[t.tableId]?.file ? s.tables[t.tableId]?.archiveId : undefined);
  const tabs = s.tabs.map((t) => {
    const to = changed.get(clientOf(t) ?? -1);
    const title = to ? retitled(t.title, to.was, to.now) : t.title;
    return title === t.title ? t : { ...t, title };
  });
  useApp.setState({ archives, tabs });
});

/** A tab's file by its place in its client's list, for the tabs that name one by its place: a file's editor, its text
 *  or hex view. */
const placeOf = (t: Tab): number | null => {
  if (t.gone || t.archiveId === undefined || t.file) return null;
  if (t.kind === "asset") return t.asset && t.asset.entry >= 0 ? t.asset.entry : null;
  const at = t.kind === "legacyfile" ? parseLegacyFileKey(fileKeyNow(t))?.at : undefined;
  return at && "entry" in at ? at.entry : null;
};

/** While the documents of the run before are being opened again, the store keeps what it has: a studio closed in the
 *  middle of it offers all of them the next time, not the few that were open by then. */
let sessionHeld = false;
export function holdSession(on: boolean): void {
  sessionHeld = on;
  if (!on) keepOpen();
}

/** Keeps the open documents, and how they stand, for the next run (features/workspace/lastSession.ts). The ones that
 *  did not open when they were asked for stay on offer after them. */
function keepOpen(): void {
  const s = useApp.getState();
  learnNames(s.tabs.flatMap((t) => { const entry = placeOf(t); return entry === null ? [] : [{ key: t.key, archiveId: t.archiveId!, entry }]; }), s.tabs, keepOpen);
  if (sessionHeld) return;
  const open = sessionOf({
    tabs: s.tabs.map((t) => (t.kind === "legacyfile" ? { ...t, text: parseLegacyFileKey(fileKeyNow(t)), pair: parsePairKey(t.key)?.kind } : t)),
    activeTab: s.activeTab,
    layout: s.layout,
    // With Home in front, the first area's own document is the one it shows once Home leaves.
    shown: [...shownAll(s.tabs, s.activeTab, s.layout), ...(s.activeTab === "dashboard" ? [underHome(s.tabs, s.layout, s.recent)] : [])],
    archives: s.archives,
    tables: s.tables,
    names: entryName,
  });
  const keep = keepNow(open, everOpened);
  if (keep === null) return;
  everOpened = true;
  // What is still on offer stays kept beside what is open: the documents that did not open when they were asked for,
  // and an offer that was neither taken nor dismissed. Opening something else does not give them up. While the window
  // has one area, the dividers and the stacking they stood with are kept for them too.
  // What that offer says is not in its list, or cannot come back, is kept with it: said until the offer is answered.
  const rest = s.lastSession.docs;
  const own = keep.split !== undefined || keep.down !== undefined || keep.stack === true;
  const { split, down, stack } = s.lastSession;
  keepSession(rest.length > 0 && !own ? { ...keep, ...(split !== undefined && { split }), ...(down !== undefined && { down }), ...(stack && { stack }) } : keep, rest, s.lastSession);
}

// The layout follows the tabs, whoever changes them: a tab chosen in the other area leaves the one before it shown in
// its own, a closed tab leaves the second area, and the divider's place is kept for the next run.
useApp.subscribe((s, was) => {
  // A tab the user goes to is their choice for its area: the documents that stayed closed when they were asked for no
  // longer say which tab is in front, nor what that area shows (lastSession.ts, `lapsed`). Not while they are opened.
  if (s.activeTab !== was.activeTab && s.activeTab !== "dashboard" && s.reopening === null) {
    const docs = lapsed(s.lastSession.docs, areaOf(s.layout, s.activeTab));
    if (docs !== s.lastSession.docs) useApp.setState({ lastSession: { ...s.lastSession, docs } });
  }
  if (s.tabs !== was.tabs || s.tables !== was.tables || s.archives !== was.archives || s.layout !== was.layout || s.activeTab !== was.activeTab || s.lastSession !== was.lastSession) keepOpen();
  if (s.rail !== was.rail) {
    try {
      localStorage.setItem(RAIL_KEPT, s.rail);
    } catch {
      // not kept: the rail starts wide
    }
  }
  if (s.clients !== was.clients) {
    try {
      localStorage.setItem(CLIENTS_KEPT, clientsToKeep(s.clients));
    } catch {
      // not kept: the list starts unfolded next time
    }
  }
  if (s.drawer !== was.drawer) {
    try {
      localStorage.setItem(DRAWER_KEY, drawerToKeep(s.drawer));
    } catch {
      // not kept: the drawer starts as it does the first time
    }
  }
  if (s.placing !== was.placing) {
    try {
      localStorage.setItem(PLACING_KEY, placingToKeep(s.placing));
    } catch {
      // not kept: Details starts docked at the right
    }
  }
  let layout = s.layout;
  if (s.activeTab !== was.activeTab) layout = { ...layout, behind: behindAfter(s.tabs, layout, was.activeTab, s.activeTab) };
  // With a third area on screen, the areas that neither have the focus nor hold `behind` show their newest tab.
  if (s.activeTab !== was.activeTab && (layout.third || layout.last)) layout = { ...layout, last: lastAfter(layout, was.activeTab, s.activeTab) };
  if (s.tabs !== was.tabs) layout = pruned(s.tabs, layout);
  // The tabs by last use follow the one in front; a closed tab leaves them.
  if (!s.tabWalk && (s.activeTab !== was.activeTab || s.tabs.length !== was.tabs.length)) {
    const recent = recentAfter(s.recent, s.tabs, was.activeTab, s.activeTab);
    if (recent.length !== s.recent.length || recent.some((k, i) => k !== s.recent[i])) useApp.setState({ recent });
  }
  // A look that holds work that is not saved is a tab like the others: the next look must not take its place.
  if (s.pending !== was.pending && s.tabs.some((t) => t.preview && s.pending[t.key])) useApp.setState({ tabs: s.tabs.map((t) => (t.preview && s.pending[t.key] ? kept(t) : t)) });
  if (layout.behind === s.layout.behind && layout.side === s.layout.side && layout.third === s.layout.third && layout.fourth === s.layout.fourth && layout.last === s.layout.last) {
    if (s.layout.split !== was.layout.split || s.layout.down !== was.layout.down) {
      try {
        localStorage.setItem(LAYOUT_KEY, toKeep(s.layout));
      } catch {
        // not kept: the divider starts in the middle next time
      }
    }
    return;
  }
  useApp.setState({ layout });
});

const writing = new Set<Promise<unknown>>();
/** Changes that are being written: closing waits for them, because it would cut them off. */
export const runningWrites = (): Promise<unknown>[] => [...writing];

/**
 * Runs a write. One the backend asks about first (an Undo whose other tables are closed) is asked, and a yes counts only
 * for what was asked. Null: the user said no, and nothing was written.
 */
export async function written<T>(write: (over?: string) => Promise<T>): Promise<T | null> {
  for (let over: string | undefined; ; ) {
    try {
      const call = write(over);
      writing.add(call);
      return await call.finally(() => writing.delete(call));
    } catch (e) {
      const question = undoQuestion(e);
      if (!question) throw e;
      const { token, ...shown } = question;
      const yes = await new Promise<boolean>((answer) => useApp.getState().askConfirm({ ...shown, onYes: () => answer(true), onNo: () => answer(false) }));
      if (!yes) return null;
      over = token;
    }
  }
}

/** A value is being edited or a form is open: a table must not take its place. */
export const inUse = (): boolean => valueBeingEdited(useApp.getState().pending) || !!document.querySelector(FORMS);

/** A table's name on its tab and in its header: its file's. */
export const tableTitle = (info: TableInfo): string => info.title.split(/[\\/]/).pop() ?? info.title;

/** Reads an open table for `showTable`, which must follow with no wait between. */
const forStore = <T>(read: () => Promise<T>): Promise<T> => upToDate(read, () => useApp.getState().tables);

/** Puts an open table in its tab, at `list` filtered to `query` or at the row `focus`: in front, or behind (then true) when the
 *  user went on since `start`. `late`: a dropped file, a Quick edit, a link or a name found: also behind while `inUse`. */
export function showTable(info: TableInfo, start: OpenStart, late: boolean, list?: string, query?: string, focus?: TableFocus): boolean {
  const { activeTab, tabs, toast, archives } = useApp.getState();
  const key = `table:${info.tableId}`;
  const name = tableTitle(info);
  // A client's table names its client, as its files' tabs do; any other keeps its own title.
  const client = info.file ? undefined : archives[info.archiveId]?.client?.name;
  const title = tabs.find((t) => t.key === key)?.title ?? (info.file ? fileTabTitle(name, info.file, tabs.map((t) => t.title)) : client ? assetTitle(client, name) : name);
  const held = behind(start, key, late && inUse());
  const here = activeTab === key;
  // What was asked of it before and not shown yet no longer counts.
  const { [info.tableId]: _, ...asked } = useApp.getState().askedList;
  const { [info.tableId]: __, ...focused } = useApp.getState().tableFocus;
  useApp.setState((s) => ({
    tables: { ...s.tables, [info.tableId]: info },
    tableFocus: focus && !(held && here) ? { ...focused, [info.tableId]: focus } : focused,
    askedList: list && !(held && here) ? { ...asked, [info.tableId]: { list, query } } : asked,
    tabs: s.tabs.some((t) => t.key === key) ? s.tabs : [...s.tabs, { key, kind: "table", title, tableId: info.tableId, archiveId: info.file ? undefined : info.archiveId, file: info.file ?? undefined }],
    activeTab: held ? s.activeTab : key,
  }));
  if (held) toast("info", here ? `${title} was not switched to ${focus ? "that row" : "another list"}: finish what you are editing, then choose it again` : `${title} opened in its own tab, behind what you are editing`);
  return held;
}

/** The changes and saves of `tables` that are still running: what is unsaved is known once they are done. */
export const stillWorking = (tables: TableInfo[]): Promise<unknown>[] =>
  tables.flatMap((t) => [runningChange(t.tableId), saveOnce.running(t.tableId)].filter((p) => p != null));

/** The page after table `tableId` was staged in its client's change list. */
export function afterStage(tableId: number, result: StageResult): void {
  const s = useApp.getState();
  s.setTableState(tableId, result.state);
  const info = useApp.getState().tables[tableId];
  if (info) s.setTableInfo({ ...info, fromStaged: true });
  if (info) s.archiveChanged(info.archiveId);
  // The frame counts what waits in a client's change list from the list itself: read again, it holds this table.
  if (info && s.archives[info.archiveId]?.client) void readChanges(info.archiveId);
  for (const id of result.tables ?? []) void api.tableInfo(id).then(s.setTableInfo).catch(() => undefined);
}

/** Opens a client's table in a tab behind the one in front, which stays; `added`: it had no tab before. */
export async function openTableBehind(archiveId: number, entry: number): Promise<{ info: TableInfo; added: boolean }> {
  const info = await forStore(() => api.tableOpen(archiveId, entry));
  const key = `table:${info.tableId}`;
  const added = !useApp.getState().tabs.some((t) => t.key === key);
  const client = useApp.getState().archives[archiveId]?.client?.name;
  const title = client ? assetTitle(client, tableTitle(info)) : tableTitle(info);
  useApp.setState((s) => ({
    tables: { ...s.tables, [info.tableId]: info },
    tabs: added ? [...s.tabs, { key, kind: "table", title, tableId: info.tableId, archiveId }] : s.tabs,
  }));
  return { info, added };
}

const saveOnce = perKeyOnce(async (tableId: number, auto: boolean): Promise<SaveOutcome> => {
  await runningChange(tableId)?.catch(() => undefined);
  if (auto && useApp.getState().tables[tableId]?.file) return { ok: false, message: "A file on your disk is saved by hand", problems: [] };
  try {
    // A client's table in a format its client does not read waits for Save anyway.
    const held = auto && useApp.getState().tables[tableId]?.formats ? await (await import("../features/table/formatApi")).autoHeld(tableId) : null;
    if (held) return { ok: false, message: held, problems: [], held: true };
    if (auto) {
      const found = await api.tableValidate(tableId);
      const errors = found.filter((i) => i.severity === "error").length;
      if (errors) return { ok: false, message: `Not saved: ${errors} problem${errors === 1 ? "" : "s"}`, problems: found };
    }
    const s = useApp.getState();
    if (s.tables[tableId]?.file) {
      const result = await api.tableSaveFile(tableId);
      s.setTableState(tableId, result.state);
      return { ok: true, result };
    }
    const result = await api.tableStage(tableId);
    afterStage(tableId, result);
    return { ok: true, result };
  } catch (e) {
    return { ok: false, message: errorMessage(e), problems: await api.tableValidate(tableId).catch(() => []) };
  }
});

// ---- log batching -------------------------------------------------------------------------------------------------
// Log records arrive in batches; however many arrive, they are applied to `logs` in one state update per animation
// frame, so a burst re-renders the Output panel once a frame instead of once a record. The queue keeps the last
// LOG_KEEP records only (frames do not run while the window is hidden).

let logQueue: LogRecord[] = [];
let logFrame: number | null = null;

function queueLogs(records: LogRecord[]): void {
  if (records.length === 0) return;
  logQueue = logQueue.concat(records);
  if (logQueue.length > LOG_KEEP) logQueue = logQueue.slice(-LOG_KEEP);
  if (logFrame === null) logFrame = requestAnimationFrame(flushLogs);
}

/** Applies the queued records in one update, past the last one shown (`logs_recent` may have given some already). */
function flushLogs(): void {
  logFrame = null;
  const queued = logQueue;
  logQueue = [];
  useApp.setState((s) => {
    const last = s.logs.at(-1)?.seq ?? -1;
    const fresh = queued.filter((r) => r.seq > last);
    if (fresh.length === 0) return s;
    const logs = s.logs.concat(fresh);
    return { logs: logs.length > LOG_KEEP ? logs.slice(-LOG_KEEP) : logs };
  });
}

/** Drops the queued records and the frame that would apply them (the log listener is going away). */
export function cancelLogFlush(): void {
  if (logFrame !== null) cancelAnimationFrame(logFrame);
  logFrame = null;
  logQueue = [];
}
