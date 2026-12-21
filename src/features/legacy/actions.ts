// Opening an old client from Home, from Recent or by a drop on the window. No project is needed.
import { api, errorMessage, isCommandError, type ArchiveView } from "../../lib/api";
import { legacyApi } from "../../lib/legacy/openApi";
import { FORMS, inUse, useApp } from "../../stores/app";
import { valueBeingEdited } from "../table/autoSave";
import { fold, identityOf } from "../../components/clientsRules";
import { clientTitle } from "./clients";
import { PICTURE_FILES, pictureKey, picturesOf } from "./ownRules";
import { afterView, dropRoute } from "./tree";

/** Opens the client of `path` (its data.sah, data.saf or data.spk), or of the file asked for; one open already comes to
 *  the front. */
export async function openClient(path?: string): Promise<void> {
  const picked = path ?? (await pickClient());
  if (!picked) return;
  await openView(picked, legacyApi.open);
}

const pickClient = () =>
  api.pickFile("Open a client archive (data.sah, data.saf or data.spk)", ["sah", "saf", "spk"], "Client archive");

/** Opens a client the user picks in a tab behind the one in front; its id, or null. */
export async function openBeside(): Promise<number | null> {
  const picked = await pickClient();
  return picked ? openView(picked, legacyApi.open, undefined, false) : null;
}

/** Opens a picture or texture file from disk, or the one asked for, in the texture editor, to look at and save as another kind. */
export async function openPicture(path?: string): Promise<void> {
  const file = path ?? (await api.pickFile("Open a picture or texture file", PICTURE_FILES, "Pictures and textures"));
  if (!file) return;
  const key = pictureKey(file);
  useApp.setState((s) => ({
    tabs: s.tabs.some((t) => t.key === key) ? s.tabs : [...s.tabs, { key, kind: "asset", title: file.split(/[\\/]/).pop() ?? file, file, archiveId: 0, asset: { type: "texture", entry: -1 } }],
    activeTab: key,
  }));
}

/** How long an open runs before a toast says it is opening. */
const SLOW_OPEN_MS = 300;

/** The client view `open` gives for `picked` in its tab, in `front`; one open already comes to the front. A refusal
 *  `asked` takes is a question, not an error. Its id, or null. */
/** The tab of a client that was opened: added once, and in front when asked. */
export function showClientView(view: ArchiveView, front: boolean): void {
  const key = `archive:${view.id}`;
  useApp.setState((s) => ({
    archives: { ...s.archives, [view.id]: s.archives[view.id] ?? view },
    tabs: s.tabs.some((t) => t.key === key) ? s.tabs : [...s.tabs, { key, kind: "archive", title: clientTitle(view.path), archiveId: view.id }],
    activeTab: front ? key : s.activeTab,
  }));
  // A client the user opens shows its pages in the rail; one reopened behind the others keeps what was remembered.
  const s = useApp.getState();
  if (front) s.setClients(fold(s.clients, identityOf(view), false));
}

async function openView(picked: string, open: (path: string) => Promise<ArchiveView>, asked?: (e: unknown) => boolean, front = true): Promise<number | null> {
  // An open that takes a while says so: a folder's first open reads every file once (Make patch counts from them).
  let opening: number | undefined;
  const slow = setTimeout(() => {
    opening = useApp.getState().toast("info", `Opening ${picked}…`, true);
  }, SLOW_OPEN_MS);
  try {
    const view = await open(picked);
    showClientView(view, front);
    return view.id;
  } catch (e) {
    if (!asked?.(e)) useApp.getState().toast("error", `${picked} did not open: ${errorMessage(e)}`, "message");
    return null;
  } finally {
    clearTimeout(slow);
    if (opening !== undefined) useApp.getState().dismissToast(opening);
  }
}

/** "Keep as a project…": the work of the client of `path` moves into an empty or new folder the user picks, as
 *  an Original client project that opens at once, the client's tab in front. A project open with unsaved work is asked
 *  about first; refused, nothing is moved. */
export async function keepClient(path: string): Promise<void> {
  const dir = await api.pickFolder("Keep as a project: choose an empty folder, or make a new one");
  if (!dir) return;
  const { switchProject, toast } = useApp.getState();
  try {
    if (!(await switchProject(() => api.projectKeepClient(path, dir), true, true))) return;
  } catch (e) {
    toast("error", errorMessage(e), "message");
    return;
  }
  toast("ok", `Its work is kept as a project in ${dir}`);
  await openClient(path);
}

/**
 * Opens a folder of an old client's extracted files (its Data), or the one asked for, in the client view a data.sah gets: no project is opened or closed, its edits wait for Save, and the old files go to its place's work folder.
 * One inside a client's folder says what its edits change in its header.
 */
export async function openExtractedFolder(path?: string, episode8?: boolean): Promise<void> {
  const picked = path ?? (await api.pickFolder("Open an extracted folder (an old client's Data folder)"));
  if (!picked) return;
  await openView(picked, (p) => legacyApi.openFolder(p, episode8), (e) => isCommandError(e) && ((e.code === "episode_needed" && askEpisode(picked, e.message)) || (e.code === "client_folder" && askClientFolder(picked, e.message, e.token))));
}

/** A client's own folder was picked: its extracted Data folder beside data.sah, when there is one,
 *  or the client itself; each opens only when chosen. */
function askClientFolder(path: string, why: string, extracted?: string): true {
  const client = () => void openClient(`${path.replace(/[\\/]+$/, "")}\\data.sah`);
  useApp.getState().askConfirm({
    title: "This is the client's own folder",
    text: why,
    ...(extracted
      ? { yes: "Open its extracted folder", onYes: () => void openExtractedFolder(extracted), also: { label: "Open the client", onClick: client } }
      : { yes: "Open the client", onYes: client }),
  });
  return true;
}

/** The episode of a folder whose files do not show it, asked once; the folder keeps the answer. */
function askEpisode(path: string, why: string): true {
  useApp.getState().askConfirm({
    title: "Which episode are these files from?",
    text: why,
    yes: "Episode 8",
    onYes: () => void openExtractedFolder(path, true),
    also: { label: "Episode 4, 5 or 6", onClick: () => void openExtractedFolder(path, false) },
  });
  return true;
}

/** Files dropped on the window: each old client opens (one per folder); on a client's view, a folder dropped while its
 *  Server root is shown links there (in the view's chunk); a folder named `Data` the view did not take opens as
 *  an extracted folder; table files open in the table editor. */
export async function openDroppedFiles(paths: string[]): Promise<void> {
  // Nothing is linked while a form is open or a value is typed; the drop is refused below as a whole.
  const { clients, others, view } = dropRoute(paths, frontClient(), inUse());
  const rest = view === null ? others : await dropOnView(view, others);
  const { folders, left } = afterView(rest);
  const opens: [string, () => Promise<void>][] = [
    ...clients.map((c): [string, () => Promise<void>] => [c, () => openClient(c)]),
    ...folders.map((f): [string, () => Promise<void>] => [f, () => openExtractedFolder(f)]),
  ];
  await openEach(opens, left);
}

/** Says why a drop waits: another tab or a question in front would take away what is being typed or answered. */
function occupied(): boolean {
  const { pending, toast } = useApp.getState();
  if (valueBeingEdited(pending)) toast("warn", "A value is being edited: Enter keeps it, Escape drops it; then drop it again");
  else if (document.querySelector(FORMS)) toast("warn", "Finish or close the open form, then drop it again");
  else return false;
  return true;
}

async function openEach(first: [string, () => Promise<void>][], paths: string[]): Promise<void> {
  const { pictures, others: tables } = picturesOf(paths);
  const opens = [...first, ...pictures.map((p): [string, () => Promise<void>] => [p, () => openPicture(p)])];
  if (opens.length && !occupied()) for (const [, open] of opens) await open();
  if (tables.length) await useApp.getState().openDropped(tables);
}

/** A drop on the view of the client open as `id`, in the view's chunk; a chunk that does not load leaves the drop as on
 *  any other page, and says so in words that fit any drop (a table file too). */
async function dropOnView(id: number, paths: string[]): Promise<string[]> {
  try {
    return await (await import("./LegacyHome")).dropOnClient(id, paths);
  } catch (e) {
    useApp.getState().toast("error", `The client's page did not load (${errorMessage(e)}), so what was dropped opens as it would on any other page`, "message");
    return paths;
  }
}

/** The old client whose view is in front, by its archive id. */
function frontClient(): number | null {
  const { tabs, activeTab, archives } = useApp.getState();
  const id = tabs.find((t) => t.key === activeTab && t.kind === "archive")?.archiveId;
  return id !== undefined && archives[id]?.client ? id : null;
}
