// The documents that were open when the studio last ran, and how they stood: each by its place on the disk and the
// client it is of, the area it was in, its place in the row of tabs, whether it was pinned, shown and in front, and
// where the dividers were. Kept in the browser's store. Home offers to open them again; nothing opens by itself (an
// open client holds its files), and what cannot come back is said with its reason, never left out quietly. Pure.
//
// The store keeps two readings of one run. `tabs` is what every build of the studio reads: the clients, their tables
// and the table files, at most twelve of them in one area. `full` is the whole of it, read by the builds that know
// it. A build that knows only `tabs` opens what it can and loses nothing it could have opened.

/** One part of a model put together from several files, by the names the client gives them. */
export type KeptPart = { mesh: string; reader: string; texture: string | null; alpha: number };
/** Where a text or hex tab's file is: in the client (by its whole place), beside data.sah, or in the linked server folder. */
export type KeptPlace = { entry: string } | { root: string } | { server: string };
/** The row a model tab was opened from: its table by its place in the client, the list, the row and the body. */
export type KeptRow = { table: string; list: (string | number)[]; row: number; body?: { race: number; job: number; sex: number } };
export type KeptPage = "settings" | "design";
/** A file in its own editor; `world`: a map's world file on its own page. */
export type KeptAsset = "texture" | "sound" | "model" | "effect" | "world";

/** Which client: its data.sah, or an extracted folder. A file of the same name in another client is another file. */
type Home = { client: string; folder: boolean };

export type KeptDoc =
  | { kind: "client"; path: string; folder: boolean }
  | ({ kind: "table"; name: string } & Home)
  | { kind: "file"; path: string }
  | ({ kind: "asset"; type: KeptAsset; name: string; title?: string; alpha?: number; parts?: KeptPart[]; row?: KeptRow } & Home)
  | ({ kind: "text"; at: KeptPlace; hex: boolean } & Home)
  /** A client table beside the server's own file. */
  | ({ kind: "pair"; pair: string } & Home)
  | { kind: "picture"; path: string }
  | { kind: "scene"; path: string }
  | { kind: "page"; page: KeptPage; title: string };

/** How a document stood. `area`: 1 to 3 for the second to fourth area (left out: the first). `shown`: the one its
 *  area showed. `front`: the one keys went to. `look`: a look at a file, which the next look replaces. `why`: it did
 *  not open when it was last asked for, and stays on offer; `nth`: its place in the row of tabs then, counted from
 *  the first document, so it goes back there once it opens; `slot` and `own`: where its area is in the window as it
 *  stood after that try, or where a new area for it goes (`standing`). */
export type KeptStand = { area?: 1 | 2 | 3; pinned?: true; shown?: true; front?: true; look?: true; why?: string; nth?: number; slot?: 1 | 2 | 3; own?: true };
export type Kept = KeptDoc & KeptStand;
/** A document as the builds before this one kept it. Their own opener is gone; `session/restore.ts` opens these too. */
export type KeptTab = Extract<KeptDoc, { kind: "client" | "table" | "file" }>;

export interface KeptSession {
  docs: Kept[];
  /** The first area's share of the width, the upper row's of the height, and two areas one above the other. */
  split?: number;
  down?: number;
  stack?: true;
  /** Home was in front. */
  home?: true;
  /** How many more documents were open than are kept. */
  more: number;
  /** Documents that cannot come back, each in words with its reason. */
  lost: string[];
}
export const NO_SESSION: KeptSession = { docs: [], more: 0, lost: [] };
/** Said for a kept list that does not read. */
export const UNREAD = "what was open at the last close: the list that was kept does not read (it is damaged, or a newer version of the studio wrote it)";

export const SESSION_KEPT = "studio.session";
/** The most documents kept: a run with more keeps its first ones and says how many it left. */
export const SESSION_MOST = 48;
/** The most the builds before this one read. */
const OLD_MOST = 12;
const MOST_LENGTH = 1024;
const MOST_PARTS = 64;
const MOST_LOST = 12;
const VERSION = 1;
const FULL = 2;
const MIN_SPLIT = 0.2;
const MAX_SPLIT = 0.8;

interface OpenTab {
  key: string;
  kind: string;
  title?: string;
  archiveId?: number;
  tableId?: number;
  asset?: { type: string; alpha?: number; parts?: readonly KeptPart[]; client?: { tableId: number; list: readonly (string | number)[]; row: number }; look?: readonly unknown[] | null };
  scene?: { file?: string | null };
  file?: string;
  pinned?: true;
  preview?: true;
  gone?: true;
  /** A text or hex tab's file, read from its key; a pair tab's pair. */
  text?: { at: { entry: number } | { root: string } | { server: string }; hex: boolean } | null;
  pair?: string | null;
}
export interface Open {
  tabs: readonly OpenTab[];
  activeTab?: string;
  /** The areas' tabs by key, and the dividers. */
  layout?: { side: readonly string[]; third?: readonly string[]; fourth?: readonly string[]; split?: number; down?: number; stack?: boolean };
  /** The tab each area shows. */
  shown?: readonly (string | null)[];
  archives: Record<number, { path: string; client?: { folder: boolean; name?: string } | null } | undefined>;
  tables: Record<number, { archiveId: number; title: string; file: string | null } | undefined>;
  /** A tab's file by its whole place in its client, once it is known; null when it could not be read. */
  names?: (key: string) => string | undefined | null;
}

/** What says which document it is: the document without how it stood. */
function idOf(t: Kept): string {
  const { area: _area, pinned: _pinned, shown: _shown, front: _front, look: _look, why: _why, nth: _nth, slot: _slot, own: _own, ...doc } = t;
  // A page's and a model's name are words on its tab, not which document it is.
  const { title: _title, ...id } = doc as KeptDoc & { title?: string };
  return JSON.stringify(doc.kind === "asset" && doc.parts ? doc : id).toLowerCase();
}
export const sameDoc = (a: Kept, b: Kept): boolean => idOf(a) === idOf(b);

const ASSETS: readonly string[] = ["texture", "sound", "model", "effect", "world"];
// The pages that open again. The page of releases is not one: it asks the update server, which only the user starts
// (the owner's rule of 2026-12-21, tests/ui/updates.test.ts); a tab of it is said as not coming back.
const PAGES: readonly string[] = ["settings", "design"];
/** Why a tab that is no document and no kept page does not come back. */
const OWN_BUTTON = "this page opens from its own button only, and is not opened again for you";
const UNNAMED = "its place in its client could not be read, so there is no name to find it by at the next start";
/** A tab that is not a document yet: its table is still being read, or its file's name still asked for. It is kept as
 *  soon as it is one; this is what the store says of it should the studio stop in between. */
const OPENING = "it was still opening when the studio closed";
/** `lines`, no more than are kept, the last one saying how many more there are. */
const capped = (lines: readonly string[]): string[] => (lines.length <= MOST_LOST ? [...lines] : [...lines.slice(0, MOST_LOST - 1), `and ${lines.length - MOST_LOST + 1} more that cannot come back`]);
const many = (n: number, one: string, more = `${one}s`) => `${n} ${n === 1 ? one : more}`;

/** The open tabs as documents that can open again, in the order of the tabs, each once: every client, table, table
 *  file (a map is one of these), texture, sound, model, effect, world file, text and hex view, picture, saved 3D
 *  scene and page. What cannot come
 *  back is in `lost` with its reason; what is over the most kept is counted in `more`. */
export function sessionOf(s: Open): KeptSession {
  const docs: Kept[] = [];
  const ids = new Set<string>();
  const lost: string[] = [];
  let ofProject = 0;
  const areaOf = (key: string): 0 | 1 | 2 | 3 => (s.layout?.side.includes(key) ? 1 : s.layout?.third?.includes(key) ? 2 : s.layout?.fourth?.includes(key) ? 3 : 0);
  const homeOf = (archiveId: number | undefined): (Home & { name?: string }) | null => {
    const a = archiveId === undefined ? undefined : s.archives[archiveId];
    return a?.client ? { client: a.path, folder: a.client.folder, name: a.client.name } : null;
  };
  const docOf = (tab: OpenTab): KeptDoc | string | null => {
    if (tab.kind === "dashboard") return null;
    if (PAGES.includes(tab.kind)) return { kind: "page", page: tab.kind as KeptPage, title: tab.title ?? tab.kind };
    // A scene's steps are kept by the studio itself, and Home offers those on their own (SceneKeptOffer).
    if (tab.kind === "scene") return tab.scene?.file ? { kind: "scene", path: tab.scene.file } : `${tab.title ?? "A 3D scene"}: it has no project file yet (steps made in it are kept apart, and offered on Home when there are any)`;
    if (tab.kind === "table" && tab.tableId !== undefined) {
      const t = s.tables[tab.tableId];
      if (!t) return `${tab.title ?? "A table"}: ${OPENING}`; // it is kept once it is a table
      if (t.file) return { kind: "file", path: t.file };
      const home = homeOf(t.archiveId);
      if (!home) return "project";
      return { kind: "table", client: home.client, folder: home.folder, name: t.title };
    }
    if (tab.kind === "archive") {
      const home = homeOf(tab.archiveId);
      return home ? { kind: "client", path: home.client, folder: home.folder } : "project";
    }
    if (tab.kind === "asset" && tab.file) return { kind: "picture", path: tab.file };
    if (tab.kind !== "asset" && tab.kind !== "legacyfile") return `${tab.title ?? tab.kind}: ${OWN_BUTTON}`;
    const home = homeOf(tab.archiveId);
    if (!home) return "project";
    const at = { client: home.client, folder: home.folder };
    if (tab.gone) return `${tab.title ?? "A file"}: its file is no longer in its client`;
    if (tab.pair) return { kind: "pair", ...at, pair: tab.pair };
    if (tab.kind === "legacyfile") {
      if (!tab.text) return `${tab.title ?? "A file"}: this version of the studio does not know how to open this view again`;
      if (!("entry" in tab.text.at)) return { kind: "text", ...at, at: tab.text.at, hex: tab.text.hex };
      const name = s.names?.(tab.key);
      if (name === null) return `${tab.title ?? "A file"}: ${UNNAMED}`;
      return name === undefined ? `${tab.title ?? "A file"}: ${OPENING}` : { kind: "text", ...at, at: { entry: name }, hex: tab.text.hex };
    }
    const name = s.names?.(tab.key);
    if (name === null) return `${tab.title ?? "A file"}: ${UNNAMED}`;
    if (!tab.asset) return `${tab.title ?? "A file"}: this version of the studio does not know how to open this kind of file again`;
    if (name === undefined) return `${tab.title ?? "A file"}: ${OPENING}`; // its name is being asked for: it is kept once it is known
    if (!ASSETS.includes(tab.asset.type)) return `${tab.title ?? "A file"}: this version of the studio does not know how to open this kind of file again`;
    const row = tab.asset.client;
    const table = row && s.tables[row.tableId];
    const body = tab.asset.look?.[1] as KeptRow["body"] | undefined;
    // A model named after its row, or put together from parts: its words on the tab, without the client before them.
    const title = tab.asset.parts && tab.title !== undefined ? (home.name && tab.title.startsWith(`${home.name} · `) ? tab.title.slice(home.name.length + 3) : tab.title) : undefined;
    return {
      kind: "asset", ...at, type: tab.asset.type as KeptAsset, name,
      ...(title !== undefined && { title }),
      ...(tab.asset.alpha !== undefined && { alpha: tab.asset.alpha }),
      ...(tab.asset.parts && { parts: tab.asset.parts.map((p) => ({ mesh: p.mesh, reader: p.reader, texture: p.texture, alpha: p.alpha })) }),
      ...(row && table && !table.file && { row: { table: table.title, list: [...row.list], row: row.row, ...(body && { body: { race: body.race, job: body.job, sex: body.sex } }) } }),
    };
  };
  let more = 0;
  for (const tab of s.tabs) {
    const doc = docOf(tab);
    if (doc === null) continue;
    if (doc === "project") ofProject++;
    else if (typeof doc === "string") lost.push(doc);
    else if (ids.has(idOf(doc))) continue;
    else if (docs.length >= SESSION_MOST) more++;
    else {
      ids.add(idOf(doc));
      const area = areaOf(tab.key);
      docs.push({
        ...doc,
        ...(area > 0 && { area: area as 1 | 2 | 3 }),
        ...(tab.pinned && { pinned: true as const }),
        ...(s.shown?.includes(tab.key) && { shown: true as const }),
        ...(s.activeTab === tab.key && { front: true as const }),
        ...(tab.preview && { look: true as const }),
      });
    }
  }
  if (ofProject) lost.push(`${many(ofProject, "tab")} of the open project: ${ofProject === 1 ? "it comes" : "they come"} back with the project`);
  const { split, down, stack } = s.layout ?? {};
  const areas = docs.some((d) => d.area);
  return { docs, more, lost: capped(lost), ...(s.activeTab === "dashboard" && { home: true as const }), ...(areas && inRange(split) && { split }), ...(areas && inRange(down) && { down }), ...(areas && stack && { stack: true as const }) };
}

/** The clients, their tables and the table files of `docs` as the builds before this one read them: each client before
 *  its tables, each once. */
function oldTabs(docs: readonly Kept[]): unknown[] {
  const out: KeptDoc[] = [];
  const add = (t: KeptDoc) => void (out.some((o) => sameDoc(o, t)) || out.push(t));
  for (const d of docs) {
    if (d.kind === "client") add({ kind: "client", path: d.path, folder: d.folder });
    else if (d.kind === "file") add({ kind: "file", path: d.path });
    else if (d.kind === "table") {
      add({ kind: "client", path: d.client, folder: d.folder });
      add({ kind: "table", client: d.client, folder: d.folder, name: d.name });
    }
  }
  return out.slice(0, OLD_MOST);
}

/** What the store holds for `session`. `rest`: the documents that are on offer and not open: the ones that did not
 *  open when they were last asked for (each with why: `left`), and the ones of an offer that was neither taken nor
 *  dismissed (`offer`). Neither is given up because something else was opened meanwhile: they stay on offer until
 *  they open or the offer is dismissed. One that is open now is not kept twice. */
export function sessionToKeep(session: KeptSession, rest: readonly Kept[] = [], said: Pick<KeptSession, "more" | "lost"> = NO_SESSION): string {
  const closed = rest.filter((d) => !session.docs.some((o) => sameDoc(o, d)));
  const left = closed.filter((d) => d.why !== undefined);
  const offer = closed.filter((d) => d.why === undefined);
  // `said`: what the offer before this said is not in its list, or cannot come back. It is kept with what is carried
  // from that offer, each line once: an offer says it until it is answered.
  const more = session.more + said.more;
  const lost = capped([...new Set([...session.lost, ...said.lost])]);
  return JSON.stringify({ v: VERSION, tabs: oldTabs(session.docs), full: { ...session, more, lost, v: FULL, ...(left.length > 0 && { left }), ...(offer.length > 0 && { offer }) } });
}

const text = (v: unknown): v is string => typeof v === "string" && v.length > 0 && v.length <= MOST_LENGTH;
const whole = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= 0xffffffff;
const inRange = (n: unknown): n is number => typeof n === "number" && n >= MIN_SPLIT && n <= MAX_SPLIT;
type Raw = Record<string, unknown>;
const raw = (v: unknown): Raw | null => (typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Raw) : null);

function keptPart(v: unknown): KeptPart | null {
  const p = raw(v);
  if (!p || !text(p.mesh) || !text(p.reader) || !(p.texture === null || text(p.texture)) || !whole(p.alpha)) return null;
  return { mesh: p.mesh, reader: p.reader, texture: p.texture, alpha: p.alpha };
}
function keptRow(v: unknown): KeptRow | null {
  const r = raw(v);
  if (!r || !text(r.table) || !whole(r.row) || !Array.isArray(r.list) || r.list.length === 0 || r.list.length > 8 || !r.list.every((step) => text(step) || whole(step))) return null;
  const b = raw(r.body);
  const body = b && whole(b.race) && whole(b.job) && whole(b.sex) ? { race: b.race, job: b.job, sex: b.sex } : undefined;
  return { table: r.table, list: r.list as (string | number)[], row: r.row, ...(body && { body }) };
}
function keptPlace(v: unknown): KeptPlace | null {
  const p = raw(v);
  if (!p) return null;
  return text(p.entry) ? { entry: p.entry } : text(p.root) ? { root: p.root } : text(p.server) ? { server: p.server } : null;
}

/** One document of the store, which may hold anything: exactly what `sessionOf` writes, or null. */
function keptDoc(v: unknown, full: boolean): KeptDoc | null {
  const t = raw(v);
  if (!t) return null;
  if (t.kind === "client" && text(t.path)) return { kind: "client", path: t.path, folder: t.folder === true };
  if (t.kind === "file" && text(t.path)) return { kind: "file", path: t.path };
  const home = text(t.client) ? { client: t.client, folder: t.folder === true } : null;
  if (t.kind === "table" && home && text(t.name)) return { kind: "table", ...home, name: t.name };
  if (!full) return null;
  if (t.kind === "picture" && text(t.path)) return { kind: "picture", path: t.path };
  if (t.kind === "scene" && text(t.path)) return { kind: "scene", path: t.path };
  if (t.kind === "page" && PAGES.includes(t.page as string)) return { kind: "page", page: t.page as KeptPage, title: text(t.title) ? t.title : (t.page as string) };
  if (!home) return null;
  if (t.kind === "pair" && text(t.pair)) return { kind: "pair", ...home, pair: t.pair };
  if (t.kind === "text") {
    const at = keptPlace(t.at);
    return at ? { kind: "text", ...home, at, hex: t.hex === true } : null;
  }
  if (t.kind === "asset" && text(t.name) && ASSETS.includes(t.type as string)) {
    let parts: KeptPart[] | undefined;
    if (t.parts !== undefined) {
      // A model of parts with one part that does not read is another model: it is not opened as something else.
      if (!Array.isArray(t.parts) || t.parts.length === 0 || t.parts.length > MOST_PARTS) return null;
      const read = t.parts.map(keptPart);
      if (read.includes(null)) return null;
      parts = read as KeptPart[];
    }
    const row = t.row === undefined ? undefined : (keptRow(t.row) ?? undefined);
    return { kind: "asset", ...home, type: t.type as KeptAsset, name: t.name, ...(text(t.title) && { title: t.title }), ...(whole(t.alpha) && { alpha: t.alpha }), ...(parts && { parts }), ...(row && { row }) };
  }
  return null;
}

function keptStand(v: unknown): KeptStand {
  const t = raw(v) ?? {};
  return {
    ...((t.area === 1 || t.area === 2 || t.area === 3) && { area: t.area }),
    ...(t.pinned === true && { pinned: true as const }),
    ...(t.shown === true && { shown: true as const }),
    ...(t.front === true && { front: true as const }),
    ...(t.look === true && { look: true as const }),
    ...(text(t.why) && { why: t.why }),
    ...(whole(t.nth) && t.nth < SESSION_MOST * 4 && { nth: t.nth }),
    ...((t.slot === 1 || t.slot === 2 || t.slot === 3) && { slot: t.slot }),
    ...(t.own === true && { own: true as const }),
  };
}

/** `docs` with one in front at most and one shown per area at most among the ones that stayed closed, among the ones
 *  in `first` (open when the studio closed) and among the ones only on offer, each for themselves: which of them
 *  stands when several open is `standing`'s to say, so one that does not open leaves the next its place. And one
 *  look: the first that says so, the ones in `first` before the others. */
function oneEach(docs: Kept[], first: ReadonlySet<Kept>): Kept[] {
  let look = false;
  const said = [0, 1, 2].map(() => ({ front: false, shown: new Set<number>() }));
  const out = new Map<Kept, Kept>();
  for (const pass of [true, false]) {
    for (const d of docs) {
      if (first.has(d) !== pass) continue;
      const of = said[d.why !== undefined ? 0 : pass ? 1 : 2]!;
      const { front: f, shown: s, look: l, ...rest } = d;
      const area = d.area ?? 0;
      const next: Kept = { ...rest, ...(s && !of.shown.has(area) && { shown: true as const }), ...(f && !of.front && { front: true as const }), ...(l && !look && { look: true as const }) };
      if (next.shown) of.shown.add(area);
      of.front ||= !!f;
      look ||= !!l;
      out.set(d, next);
    }
  }
  return docs.map((d) => out.get(d)!);
}

/** `docs` after the user went to a tab in the window's area `area`: the documents that stayed closed when they were
 *  asked for no longer say which tab is in front, nor what that area shows. The user has chosen since, and that
 *  choice stands when they come back. The same array when nothing changes. */
export function lapsed(docs: Kept[], area: number): Kept[] {
  const there = (d: Kept) => d.own !== true && (d.slot ?? d.area ?? 0) === area;
  if (!docs.some((d) => d.why !== undefined && (d.front || (d.shown && there(d))))) return docs;
  return docs.map((d) => {
    if (d.why === undefined) return d;
    const { front: _front, shown, ...rest } = d;
    return { ...rest, ...(shown && !there(d) && { shown: true as const }) } as Kept;
  });
}

/** The session in `kept`, which may hold anything: what `sessionToKeep` wrote, each document once, no more than are
 *  kept, the ones that did not open last time back at their places in the row (after the others when they name none). A store written by a build before this one gives its
 *  clients, tables and table files in one area (a table whose client is not among them is left out, as it was then).
 *  Anything else is no session. */
export function sessionFromKept(kept: string | null): KeptSession {
  let value: unknown = null;
  try {
    value = kept === null ? null : JSON.parse(kept);
  } catch {
    // Not what was written: none, then.
  }
  const top = raw(value);
  // Something was kept and it does not read: said, since what it held cannot be named any more.
  if (!top || top.v !== VERSION) return kept === null || kept.trim() === "" ? NO_SESSION : { ...NO_SESSION, lost: [UNREAD] };
  const full = raw(top.full);
  const docs: Kept[] = [];
  const open = new Set<Kept>();
  // What cannot be read (a newer build's kind of document) and what is over the most kept are counted, never dropped
  // quietly. Each list has its own most: what stayed closed is not pushed out by what was opened since.
  let unread = 0, over = 0;
  const take = (list: unknown, all: boolean, most: number, as: "open" | "left" | "offer") => {
    if (!Array.isArray(list)) return;
    let taken = 0;
    for (const item of list.slice(0, most * 4)) {
      const doc = keptDoc(item, all);
      if (!doc) {
        unread++;
        continue;
      }
      const tab: Kept = { ...doc, ...keptStand(item) };
      if (as === "left" && !tab.why) tab.why = "it did not open the last time";
      if (as !== "left") {
        delete tab.why;
        delete tab.nth;
        delete tab.slot;
        delete tab.own;
      }
      if (docs.some((o) => sameDoc(o, tab))) continue;
      if (!all && tab.kind === "table" && !docs.some((o) => o.kind === "client" && o.path.toLowerCase() === tab.client.toLowerCase())) continue;
      if (taken >= most) {
        over++;
        continue;
      }
      taken++;
      if (as === "open") open.add(tab);
      // One that stayed closed goes back to its place in the row (they are kept in the row's order, so each place holds).
      if (as === "left" && tab.nth !== undefined) docs.splice(Math.min(tab.nth, docs.length), 0, tab);
      else docs.push(all ? tab : doc);
    }
    over += Math.max(0, list.length - most * 4);
  };
  if (full && full.v === FULL && Array.isArray(full.docs)) {
    take(full.docs, true, SESSION_MOST, "open");
    take(full.left, true, SESSION_MOST, "left");
    take(full.offer, true, SESSION_MOST, "offer");
    const lost = capped([...(Array.isArray(full.lost) ? full.lost.filter(text) : []), ...(unread ? [`${many(unread, "document")} this version of the studio does not know how to open`] : [])]);
    // With no document open at the close, the ones on offer say themselves which was in front and shown.
    const settledDocs = settled(docs);
    const first = new Set(settledDocs.filter((_, i) => open.has(docs[i]!)));
    return {
      docs: oneEach(settledDocs, first),
      more: (whole(full.more) ? full.more : 0) + over,
      lost,
      ...(full.home === true && { home: true as const }),
      ...(inRange(full.split) && { split: full.split }),
      ...(inRange(full.down) && { down: full.down }),
      ...(full.stack === true && { stack: true as const }),
    };
  }
  take(top.tabs, false, OLD_MOST, "open");
  return { docs, more: 0, lost: [] };
}

/** The client a document is of, by its place on the disk; null for one that is of none. */
export const homeOf = (t: KeptDoc): string | null => (t.kind === "client" ? t.path : "client" in t ? t.client : null);

/** "4 clients, 20 tables, 3 other documents, in 4 areas", for the offer. */
export function sessionWords(session: KeptSession): string {
  const { docs } = session;
  const clients = docs.filter((t) => t.kind === "client").length;
  const tables = docs.filter((t) => t.kind === "table" || t.kind === "file").length;
  const others = docs.length - clients - tables;
  const areas = new Set(docs.map((t) => t.area ?? 0)).size;
  const words = [clients && many(clients, "client"), tables && many(tables, "table"), others && (clients + tables ? many(others, "other document") : many(others, "document"))].filter(Boolean).join(", ");
  return areas > 1 ? `${words}, in ${areas} areas` : words;
}

const lastName = (path: string): string => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? path;
/** The folder a client is in: a client is its data.sah, and its folder says which client. */
export const clientName = (path: string, folder: boolean): string => {
  const name = lastName(path);
  return folder ? name : lastName(path.slice(0, path.length - name.length)) || name;
};
/** A kept document, as the offer lists it: a client by its folder, a file by its name. */
export function sessionName(t: KeptDoc): string {
  switch (t.kind) {
    case "client": return clientName(t.path, t.folder);
    case "table": return lastName(t.name);
    case "asset": return t.title ?? lastName(t.name);
    case "text": return `${lastName("entry" in t.at ? t.at.entry : "root" in t.at ? t.at.root : t.at.server)}${t.hex ? " (hex)" : ""}`;
    case "pair": return `${t.pair} beside the server's file`;
    case "page": return t.title;
    default: return lastName(t.path);
  }
}
/** A document with the client it is of, where two clients can hold a file of one name. */
export const sessionLine = (t: KeptDoc): string => {
  const home = t.kind === "client" ? null : homeOf(t);
  return home === null ? (t.kind === "client" ? t.path : "path" in t ? t.path : sessionName(t)) : `${home}: ${t.kind === "table" || t.kind === "asset" ? t.name : sessionName(t)}`;
};

const norm = (path: string): string => path.replace(/\//g, "\\").replace(/^\\+/, "").toLowerCase();
/** Whether a client's file is the one a kept document names. `name` is the file's whole place inside the client, as
 *  the client lists it (`EntryRow.name`: "Item\\Item.SData"). */
export const isEntry = (row: { name: string }, wanted: string): boolean => norm(row.name) === norm(wanted);

/** What the store keeps as the run goes: nothing while the run has opened nothing (the documents of the run before
 *  stay on offer), then the open ones as they are, down to none when the last is closed. */
export function keepNow(open: KeptSession, everOpened: boolean): KeptSession | null {
  return open.docs.length > 0 || everOpened ? open : null;
}

/** Where the opened documents stand, and where the ones that stayed closed will. */
export interface Standing {
  /** The tabs for the areas after the first, each with the area's number as the window has them now; `insert`: a
   *  new area at that number, the ones from there standing one further (else: with the tabs that area has). */
  areas: { at: number; insert: boolean; keys: string[] }[];
  /** The tab each area shows, the one in front first. */
  shown: string[];
  /** The tab keys go to. */
  front: string | null;
  /** The row of tabs, and the pinned ones. */
  order: string[];
  pinned: string[];
  /** For each document that stayed closed and had an area of its own: where that area is now (`slot`), or where it
   *  goes once one of its documents opens (`own`: no document of it opened, so the window has no such area yet). */
  left: ({ slot: 1 | 2 | 3; own?: true } | null)[];
}

const slotOf = (n: number): 1 | 2 | 3 => Math.min(3, Math.max(1, n)) as 1 | 2 | 3;

/** Where the opened documents stand. `keys[i]`: the tab `docs[i]` opened as, or null when it did not open. `movable`:
 *  whether a tab may leave the first area. An area none of whose documents opened is not made: the areas after it
 *  stand one nearer, and its documents remember where it goes (`left`), so a later try puts it back between them. */
export function standing(docs: readonly Kept[], keys: readonly (string | null)[], movable: (key: string) => boolean): Standing {
  // One tab can answer two documents (a file two of them name): it stands where the first stood.
  const first = new Map<string, number>();
  keys.forEach((key, i) => void (key != null && !first.has(key) && first.set(key, i)));
  const once = docs.flatMap((d, i) => (keys[i] != null && first.get(keys[i] as string) === i ? [{ d, key: keys[i] as string }] : []));
  const left: Standing["left"] = docs.map(() => null);
  const areas: Standing["areas"] = [];
  let adjust = 0;
  for (const n of [1, 2, 3] as const) {
    const group = docs.flatMap((d, i) => (d.area === n ? [{ d, i }] : []));
    if (group.length === 0) continue;
    // Tried before: where its area stood then, in the window's own numbers.
    const before = group.find((x) => x.d.slot !== undefined)?.d;
    const own = before ? before.own === true : false;
    const at = slotOf((before?.slot ?? n) + adjust);
    const opened = once.filter((o) => o.d.area === n && movable(o.key)).map((o) => o.key);
    if (opened.length > 0) areas.push({ at, insert: own, keys: opened });
    for (const { i } of group) if (keys[i] == null) left[i] = opened.length > 0 ? { slot: at } : { slot: at, ...((before ? own : true) && { own: true as const }) };
    if (!before && opened.length === 0) adjust -= 1; // a first try: the areas after it stand one nearer
    if (before && own && opened.length > 0) adjust += 1; // its area came to be: the ones after it stand one further
  }
  // Of two that say they are in front, or shown in one area: one that had stayed closed first (where it stood is what
  // is put back; a tab the user chose since took that from it: `lapsed`), then the others in their order, the ones
  // that were open at the close before the ones only on offer.
  const ranked = [...once.filter((o) => o.d.why !== undefined), ...once.filter((o) => o.d.why === undefined)];
  const front = ranked.find((o) => o.d.front)?.key ?? null;
  const shown = ranked.filter((o) => o.d.shown && o.key !== front).map((o) => o.key);
  return { areas, shown: front === null ? shown : [front, ...shown], front, order: once.map((o) => o.key), pinned: once.filter((o) => o.d.pinned).map((o) => o.key), left };
}

/** `docs` with the ones that stayed closed given the area they go to in the numbers of the open ones (which were
 *  written as the window stood then): an area of their own is put in at its number, the open ones from there
 *  standing one further. For what is read back at the next start. */
function settled(docs: Kept[]): Kept[] {
  const to = new Map<Kept, 1 | 2 | 3>();
  let adjust = 0;
  for (const n of [1, 2, 3] as const) {
    const group = docs.filter((d) => d.slot !== undefined && d.area === n);
    if (group.length === 0) continue;
    const at = slotOf(group[0]!.slot! + adjust);
    if (group[0]!.own) {
      for (const d of docs) if (d.slot === undefined && d.area !== undefined && d.area >= at) d.area = slotOf(d.area + 1);
      adjust += 1;
    }
    for (const d of group) to.set(d, at);
  }
  return docs.map((d) => {
    const { slot: _slot, own: _own, ...rest } = d;
    return to.has(d) ? { ...rest, area: to.get(d)! } : rest;
  });
}
