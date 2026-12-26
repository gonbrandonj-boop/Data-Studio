// Opens the documents of the run before again, on the press of Home's "Reopen" (features/workspace/lastSession.ts has
// what is kept): each client once, then its documents, each from the client it was of and no other, then the row of
// tabs, the pins, the areas, the dividers and the tab in front as they stood. What does not open is left closed and
// stays on offer with its reason; the rest opens. It can be stopped; stopped or cut off, what was not reached stays on
// offer too. Every document opens the way a click opens it, so what the studio asks or offers on opening (work kept
// from a run that ended badly) is asked and offered here as well. Loads on first use.
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type AssetType } from "../../lib/api";
import { canGoBeside, shownAll, stood, underHome } from "../../components/panes";
import { legacyApi } from "../../lib/legacy/openApi";
import { sceneApi } from "../../lib/legacy/sceneApi";
import { stageApi, type ClientPart } from "../../lib/legacy/stageApi";
import { textApi } from "../../lib/legacy/textApi";
import { holdSession, isMapTab, samePath, useApp } from "../../stores/app";
import { openPicture, showClientView } from "../legacy/actions";
import { openLegacyFile, openPair } from "../legacy/openFile";
import { pictureKey } from "../legacy/ownRules";
import { PAIRS, pairKey, type PairKind } from "../legacy/pairs";
import { sceneKey, showScene } from "../legacy/scene/actions";
import { homeOf, isEntry, NO_SESSION, sessionName, standing, type KeptDoc, type KeptPart, type KeptSession, type Kept } from "../workspace/lastSession";

/** How many of a client's files are looked through for one by its name: the best matches first. */
const LOOKED = 200;
const READERS: readonly string[] = ["character", "cloth", "item", "static", "morph", "dungeon"];

/** A failure the store said in a message of its own, which began with `start`. */
class Said extends Error {
  constructor(readonly start: string) {
    super("it did not open");
  }
}

/** Why a document did not open. What the store said in a message of its own is taken from that message, which then
 *  leaves the screen (the closing message carries it, and the list of messages keeps it): one line per document that
 *  stayed closed would bury the rest. */
function whyNot(e: unknown): string {
  if (!(e instanceof Said)) return errorMessage(e);
  const line = state().said.findLast((l) => l.text.startsWith(e.start));
  if (!line) return e.message;
  state().dismissToast(line.id);
  return line.text.slice(e.start.length) || e.message;
}

const state = () => useApp.getState();

type State = ReturnType<typeof state>;
type OpenTab = State["tabs"][number];

/** While a reopening runs, each document it opens stays behind the tab the user is on (`stay`: Home, with how far
 *  the reopening is and its Stop), as a client does. An opener brings its tab to the front in the same change that
 *  adds it: the front is given back within that change, so the screen never shows the tab in between. `ours` says
 *  whether a tab that comes to the front is the one being opened now; any other is the user's own (one they chose, or
 *  opened meanwhile) and stays in front, where the next ones open behind it. `took`: the tab of ours that had the
 *  front last. `chose`: the tabs the user came to meanwhile, the newest first. */
let behind: { stay: string; took: string | null; ours: ((tab: OpenTab, s: State) => boolean) | null; chose: string[] } | null = null;
function keepBehind(s: State, was: State): void {
  if (!behind || s.activeTab === was.activeTab || s.activeTab === behind.stay) return;
  const tab = s.tabs.find((t) => t.key === s.activeTab);
  if (tab && behind.ours?.(tab, s)) {
    behind.took = tab.key;
    if (s.tabs.some((t) => t.key === behind!.stay)) useApp.setState({ activeTab: behind.stay });
    return;
  }
  behind.stay = s.activeTab;
  behind.chose = [s.activeTab, ...behind.chose.filter((k) => k !== s.activeTab)];
}
/** Runs an opener that answers at once; the key of the tab it opened or brought forward. */
function opened(open: () => void): string {
  if (!behind) return open(), state().activeTab;
  behind.took = null;
  behind.ours = () => true;
  try {
    open();
  } finally {
    behind.ours = null;
  }
  return behind.took ?? state().activeTab;
}
/** Runs an opener that answers later: the tab `ours` knows is the one it opens. */
async function opening<T>(ours: (tab: OpenTab, s: State) => boolean, open: () => Promise<T>): Promise<T> {
  const held = behind;
  if (!held) return open();
  held.ours = ours;
  try {
    return await open();
  } finally {
    held.ours = null;
  }
}

/** The client of `path`, open: the one that is open already, else opened behind the tab in front. Its id. */
async function clientOf(path: string, folder: boolean): Promise<number> {
  const open = Object.values(state().archives).find((a) => a.client && samePath(a.path, path));
  if (open) {
    showClientView(open, false); // its tab, should it have none
    return open.id;
  }
  const view = await (folder ? legacyApi.openFolder(path) : legacyApi.open(path));
  showClientView(view, false);
  return view.id;
}

/** The place of the file `name` in the client `id` now. Only the file of exactly that name in that client answers. */
async function placeOf(id: number, name: string): Promise<{ index: number; name: string }> {
  for (const text of [name, name.split(/[\\/]/).pop() ?? name]) {
    const { rows } = await api.archiveEntries(id, { text, offset: 0, limit: LOOKED, sort: "match" });
    const row = rows.find((r) => isEntry(r, name));
    if (row) return row;
  }
  throw new Error("its client no longer has this file");
}

const sameParts = (a: readonly KeptPart[], b: readonly KeptPart[]): boolean =>
  a.length === b.length && a.every((p, i) => p.mesh.toLowerCase() === b[i]!.mesh.toLowerCase() && p.reader === b[i]!.reader && (p.texture ?? "").toLowerCase() === (b[i]!.texture ?? "").toLowerCase() && p.alpha === b[i]!.alpha);

/** Opens a model, texture, sound, effect or world file in its editor. A model opened from a row is drawn from the row
 *  again when the row's table is open and still draws the same parts; else from the parts that were kept. */
async function openAssetDoc(doc: Extract<KeptDoc, { kind: "asset" }>, id: number, look: boolean): Promise<string> {
  const { openAsset } = state();
  const at = await placeOf(id, doc.name);
  if (!doc.parts) return opened(() => openAsset(doc.type as AssetType, id, at.index, at.name, doc.alpha === undefined ? undefined : { alpha: doc.alpha }, look));
  if (doc.type !== "model" || !doc.parts.every((p) => READERS.includes(p.reader))) throw new Error("what was kept of it does not read as a model");
  const parts = doc.parts as ClientPart[];
  const title = doc.title ?? at.name;
  const table = doc.row && Object.values(state().tables).find((t) => t.archiveId === id && !t.file && isEntry({ name: t.title }, doc.row!.table));
  let unread: string | null = null;
  if (doc.row && table) {
    const { list, row, body } = doc.row;
    // A row that cannot be read now is said as that, not as a row that draws other parts.
    const t = await stageApi.target(table.tableId, list, row, [], body).catch((e: unknown) => ((unread = errorMessage(e)), null));
    if (t && !t.refused && t.kind !== "clip" && t.archiveId === id && sameParts(t.parts, parts)) {
      return opened(() => openAsset("model", id, t.entry, title, { parts: t.parts, alpha: t.alpha ?? undefined, ...(t.look && { look: t.look }), client: { tableId: table.tableId, list, row, bodies: t.bodies, clips: t.clips, worn: t.worn } }, look));
    }
  }
  const key = opened(() => openAsset("model", id, at.index, title, { parts, alpha: doc.alpha }, look));
  if (doc.row) state().toast("info", `${title} is open as the model it was, without its row: ${unread !== null ? `the row could not be read (${unread})` : table ? "the row no longer draws these parts" : "the row's table is not open"}`);
  return key;
}

/** Opens one document; the key of its tab. Throws with the reason when it does not open. */
async function reopen(doc: Kept, clients: Map<string, number | Error>): Promise<string> {
  const { openTable, openScreen } = state();
  const said = `${sessionName(doc)} did not open again: `;
  const tableKey = (id: number | null) => {
    // openTable says itself why a table did not open; `null` is that it did not.
    if (id === null) throw new Said(said);
    return `table:${id}`;
  };
  switch (doc.kind) {
    case "file": {
      const path = doc.path;
      return tableKey(await opening((t, s) => t.kind === "table" && samePath(s.tables[t.tableId!]?.file ?? "", path), () => openTable(0, 0, undefined, path, undefined, undefined, said)));
    }
    case "picture": {
      // A picture's tab opens whatever its file is; read once first, so one that is gone stays closed with why.
      await api.textureClose((await invoke<{ textureId: number }>("texture_open_file", { path: doc.path })).textureId);
      const key = pictureKey(doc.path);
      await opening((t) => t.key === key, () => openPicture(doc.path));
      return key;
    }
    case "scene": {
      const view = await sceneApi.open(doc.path);
      opened(() => showScene(view));
      return sceneKey(view.docId);
    }
    case "page": return opened(() => openScreen(doc.page, doc.title)), doc.page;
    default:
  }
  const home = homeOf(doc)!;
  const id = clients.get(home.toLowerCase());
  if (id === undefined) throw new Error("its client was not opened");
  if (id instanceof Error) throw new Error(`its client did not open: ${errorMessage(id)}`);
  switch (doc.kind) {
    case "client": return `archive:${id}`;
    case "table": {
      const entry = (await placeOf(id, doc.name)).index;
      const ours = (t: OpenTab, s: State) => t.kind === "table" && !s.tables[t.tableId!]?.file && s.tables[t.tableId!]?.archiveId === id && s.tables[t.tableId!]?.entry === entry;
      return tableKey(await opening(ours, () => openTable(id, entry, undefined, undefined, undefined, undefined, said)));
    }
    // A look takes the place of the look there is: one the user opened in this run is theirs, and stays.
    case "asset": return openAssetDoc(doc, id, doc.look === true && !state().tabs.some((t) => t.preview));
    case "pair": {
      if (!PAIRS.some((p) => p.kind === doc.pair)) throw new Error("this version of the studio does not know this pair of files");
      opened(() => openPair(id, doc.pair as PairKind));
      return pairKey(id, doc.pair as PairKind);
    }
    case "text": {
      if ("entry" in doc.at) {
        const at = await placeOf(id, doc.at.entry);
        return opened(() => openLegacyFile(id, { entry: at.index }, at.name, doc.hex));
      }
      if ("root" in doc.at) {
        const name = doc.at.root;
        const file = (await textApi.rootFiles(id)).find((f) => f.name.toLowerCase() === name.toLowerCase());
        if (!file) throw new Error("the file is no longer beside the client's data.sah");
        return opened(() => openLegacyFile(id, { root: file.name }, file.name, doc.hex));
      }
      const server = doc.at.server;
      return opened(() => openLegacyFile(id, { server }, server.split(/[\\/]/).pop() ?? server, doc.hex)); // the tab says itself when the server folder no longer has it
    }
  }
}

export interface Reopened {
  opened: number;
  /** The documents that are still closed, each with its reason. */
  left: Kept[];
}

/** One reopening at a time: a second press while one runs starts nothing. */
let running = false;

/** Opens the documents of `session` and puts them where they stood. Returns what opened and what is left; null when
 *  a reopening is running already. */
export async function restoreWorkspace(session: KeptSession): Promise<Reopened | null> {
  if (running) return null;
  running = true;
  try {
    return await reopenAll(session);
  } finally {
    running = false;
  }
}

async function reopenAll(session: KeptSession): Promise<Reopened> {
  const docs = session.docs;
  const keys: (string | null)[] = docs.map(() => null);
  const whys: (string | undefined)[] = docs.map(() => undefined);
  const progress = (done: number, name: string) => useApp.setState((s) => ({ reopening: { done, of: docs.length, name, stop: s.reopening?.stop ?? false } }));
  const stopped = () => state().reopening?.stop === true;
  // The tab the user was on before coming to Home for this, and the one the first area showed then: Home leaves the
  // first area when another tab comes to the front, and that one is shown there again.
  const before = state().recent.filter((k) => k !== "dashboard" && state().tabs.some((t) => t.key === k));
  const atHome = state().activeTab === "dashboard";
  const was = atHome ? (before[0] ?? "dashboard") : state().activeTab;
  // What each area showed: they show it again afterwards, unless a document that comes back was the one shown there.
  const under = atHome ? underHome(state().tabs, state().layout, before) : null;
  const showed = [...shownAll(state().tabs, state().activeTab, state().layout), under].filter((k): k is string => k != null && k !== "dashboard");
  holdSession(true);
  // A Stop pressed while this was loading holds.
  useApp.setState((s) => ({ reopening: { done: 0, of: docs.length, name: "", stop: s.reopening?.stop ?? false } }));
  const from = state().activeTab;
  behind = { stay: from, took: null, ours: null, chose: [] };
  const used = state().recent;
  const off = useApp.subscribe(keepBehind);
  let done = 0;
  try {
    // Each client once, whatever it holds that is asked for; one that does not open says why for all of its documents.
    const clients = new Map<string, number | Error>();
    for (const doc of docs) {
      const home = homeOf(doc);
      if (home === null || clients.has(home.toLowerCase()) || stopped()) continue;
      progress(done, sessionName({ kind: "client", path: home, folder: doc.kind === "client" ? doc.folder : "folder" in doc && doc.folder }));
      clients.set(home.toLowerCase(), await clientOf(home, doc.kind === "client" ? doc.folder : "folder" in doc && doc.folder).catch((e: unknown) => (e instanceof Error ? e : new Error(errorMessage(e)))));
    }
    // A client that is open is open, whatever stops the rest.
    for (const [i, doc] of docs.entries()) {
      const id = doc.kind === "client" ? clients.get(doc.path.toLowerCase()) : undefined;
      if (typeof id !== "number" || !state().tabs.some((t) => t.key === `archive:${id}`)) continue;
      keys[i] = `archive:${id}`;
      done++;
    }
    // A model drawn from a row opens after the tables, so its row's table is there to draw it from.
    const late = (d: Kept) => d.kind === "asset" && d.row !== undefined;
    for (const pass of [false, true]) {
      for (const [i, doc] of docs.entries()) {
        if (late(doc) !== pass || keys[i] !== null) continue;
        if (stopped()) break;
        progress(done, sessionName(doc));
        const front = behind.stay;
        try {
          keys[i] = await reopen(doc, clients);
          if (!state().tabs.some((t) => t.key === keys[i])) {
            keys[i] = null;
            whys[i] = "it did not open";
          }
        } catch (e) {
          whys[i] = whyNot(e);
        }
        // Should one have come to the front all the same (its tab was not known for the one being opened), the front
        // goes back to where it was: the next ones open behind that, and Stop stays in reach.
        if (keys[i] !== null && keys[i] !== front && behind.stay === keys[i] && state().tabs.some((t) => t.key === front)) {
          behind.stay = front;
          behind.chose = behind.chose.filter((k) => k !== keys[i]);
          if (state().activeTab === keys[i]) state().activate(front);
        }
        done++;
      }
    }
    // The tabs used last are the ones the user used: a document that had the front for the moment of its opening is
    // not one of them (the next try reads from this which tab the user was on).
    const { stay, chose } = behind;
    off();
    behind = null;
    const by = [...new Set([...chose, stay, ...used])];
    useApp.setState((now) => ({ recent: by.filter((k) => now.tabs.some((t) => t.key === k)) }));
    // A tab the user closed again while the others opened is not arranged (and is not asked for again either). A tab
    // the user went to meanwhile stays in front: it is where they are working.
    stand(session, keys.map((k) => (k !== null && state().tabs.some((t) => t.key === k) ? k : null)), was, showed, stay !== from ? stay : null);
  } finally {
    off();
    behind = null;
    // What stayed closed remembers its place in the row and where its area goes, for the next try.
    const areas = standing(docs, keys, movable).left;
    const left = docs.flatMap((d, i) => {
      if (keys[i] !== null) return [];
      const { slot: _slot, own: _own, ...doc } = d;
      return [{ ...doc, ...areas[i], nth: d.nth ?? i, why: whys[i] ?? (stopped() ? "the reopening was stopped before it" : "the reopening ended before it") }];
    });
    // The dividers and the stacking stay with what is left: an area that comes back later stands as it stood.
    const { split, down, stack } = session;
    useApp.setState({ reopening: null, lastSession: left.length ? { ...NO_SESSION, docs: left, ...(split !== undefined && { split }), ...(down !== undefined && { down }), ...(stack && { stack }) } : NO_SESSION });
    holdSession(false);
  }
  const left = state().lastSession.docs;
  return { opened: keys.filter((k) => k !== null).length, left };
}

/** Whether the tab `key` may stand in an area after the first. */
function movable(key: string): boolean {
  const s = state();
  const tab = s.tabs.find((t) => t.key === key);
  return !!tab && canGoBeside(tab, isMapTab(tab, s.tables));
}

/** The opened tabs put where they stood: pinned, in their order, in their areas, the dividers where they were, each
 *  area showing its tab, and the tab that was in front in front. `was`: the tab in front before the reopening;
 *  `showed`: the tabs the areas showed then (the first area's under Home too). */
function stand(session: KeptSession, keys: readonly (string | null)[], was: string, showed: readonly string[], chose: string | null = null): void {
  const to = standing(session.docs, keys, movable);
  for (const key of to.pinned) state().pinTab(key, true);
  // Each to the end in turn: the row reads as it did, after whatever was open before. Tried again, the ones that had
  // stayed closed go back to their places among the ones that opened then.
  const again = session.docs.every((d) => d.why !== undefined);
  session.docs.forEach((d, i) => {
    const key = keys[i];
    if (key == null || !to.order.includes(key)) return;
    const before = again && d.nth !== undefined ? (state().tabs.filter((t) => t.key !== key)[d.nth + 1]?.key ?? null) : null;
    state().placeTab(key, before);
  });
  // In front: the tab the user went to while the others opened; else the one that was; else Home when Home was. When neither is said by what was kept that knows of it (the
  // one in front stayed closed, or these are the ones tried again), the tab the user was on stays in front. A store
  // of the builds before this one says nothing of it: the last one opened is in front, as it was with them.
  const knows = session.home === true || session.docs.some((d) => d.front || d.shown || d.why !== undefined);
  const front = chose ?? to.front ?? (session.home && !again ? "dashboard" : knows ? was : (to.order.at(-1) ?? null));
  if (front !== null && state().tabs.some((t) => t.key === front)) state().activate(front);
  // What an area showed counts as used there last, right behind the tab in front: while the window has one area (the
  // others' documents stayed closed), this is how the first area shows it again once they come back.
  const seen = to.shown.filter((k) => k !== state().activeTab && state().tabs.some((t) => t.key === k));
  if (seen.length > 0) useApp.setState((s) => ({ recent: [...s.recent.slice(0, 1), ...seen, ...s.recent.slice(1).filter((k) => !seen.includes(k))] }));
  // With one area and nothing for another there is nothing to arrange.
  if (to.areas.length === 0 && state().layout.side.length === 0) return;
  const now = state().activeTab;
  const shown = [now, ...to.shown, ...showed.filter((k) => state().tabs.some((t) => t.key === k))];
  // Onto a window that has its areas (a later try, most of all), the dividers and the stacking are the window's: the
  // user may have moved them since. Onto one area, they are the ones that were kept.
  const at = again && state().layout.side.length > 0 ? {} : { split: session.split, down: session.down, stack: session.stack === true };
  useApp.setState((s) => ({ layout: stood(s.layout, to.areas, shown.filter((k, i) => shown.indexOf(k) === i), at) }));
}
