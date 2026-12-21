// The Clients list of the left rail: which clients are folded, the names the user gave them, the pinned ones and
// their order. Kept between runs by each client's place, which is the same after a restart; nothing here says which
// client is in front or what its tabs hold. Pure: no React, no store.

/** Where the list's state is kept between runs. */
export const CLIENTS_KEPT = "studio.clients";
const KEPT_VERSION = 1;
/** The most clients remembered of each kind (folded, pinned, ordered, named): the newest stay. */
export const MOST_KEPT = 200;
/** The longest name a client is given here. */
export const MOST_NAME = 48;
/** The longest place or path kept as a client's identity. */
const MOST_ID = 1024;

export interface ClientsKept {
  /** The clients folded to their own row. One never seen is unfolded. */
  folded: string[];
  /** The name the user gave a client, in place of its folder's. */
  names: Record<string, string>;
  /** The clients kept at the top of the list. */
  pinned: string[];
  /** The order the user gave: a client not in it comes after those that are, in the order it opened. */
  order: string[];
  /** "Automatically collapse inactive clients": the client in front stays unfolded, the others fold when it changes. */
  auto: boolean;
}

export const NO_CLIENTS: ClientsKept = { folded: [], names: {}, pinned: [], order: [], auto: false };

/** A client's identity here: its place (its work folder's name, made from where it is), else its path. */
export const identityOf = (a: { path: string; client?: { place: string } | null }): string => a.client?.place || a.path;

const isId = (v: unknown): v is string => typeof v === "string" && v.length > 0 && v.length <= MOST_ID;
const ids = (v: unknown): string[] => (Array.isArray(v) ? [...new Set(v.filter(isId))].slice(-MOST_KEPT) : []);

export const clientsToKeep = (k: ClientsKept): string => JSON.stringify({ v: KEPT_VERSION, ...k });

/** The state kept by `clientsToKeep`; anything else (nothing kept, another version, a value it never wrote) is left
 *  out, part by part: what reads is kept. */
export function clientsFromKept(text: string | null): ClientsKept {
  let kept: unknown;
  try {
    kept = JSON.parse(text ?? "null");
  } catch {
    return { ...NO_CLIENTS };
  }
  if (typeof kept !== "object" || kept === null || (kept as { v?: unknown }).v !== KEPT_VERSION) return { ...NO_CLIENTS };
  const k = kept as Record<string, unknown>;
  const names: Record<string, string> = {};
  if (typeof k.names === "object" && k.names !== null) {
    for (const [id, name] of Object.entries(k.names).slice(-MOST_KEPT)) {
      const clean = typeof name === "string" ? cleanName(name) : "";
      if (isId(id) && clean) names[id] = clean;
    }
  }
  return { folded: ids(k.folded), names, pinned: ids(k.pinned), order: ids(k.order), auto: k.auto === true };
}

/** A typed name as it is kept: one line, no spaces around it, at most `MOST_NAME` letters. Empty: no name. */
export const cleanName = (typed: string): string => [...typed.replace(/\s+/g, " ").trim()].slice(0, MOST_NAME).join("");

const without = (list: readonly string[], id: string): string[] => list.filter((x) => x !== id);
const withId = (list: readonly string[], id: string): string[] => [...without(list, id), id].slice(-MOST_KEPT);

export const isFolded = (k: ClientsKept, id: string): boolean => k.folded.includes(id);
export const isPinned = (k: ClientsKept, id: string): boolean => k.pinned.includes(id);

/** `id` folded (`to`) or unfolded. */
export const fold = (k: ClientsKept, id: string, to: boolean): ClientsKept => (isFolded(k, id) === to ? k : { ...k, folded: to ? withId(k.folded, id) : without(k.folded, id) });

/** Every client of `open` but `id` folded, `id` unfolded. Clients not open keep what is remembered of them. */
export function foldOthers(k: ClientsKept, id: string, open: readonly string[]): ClientsKept {
  const others = open.filter((x) => x !== id);
  return { ...k, folded: [...k.folded.filter((x) => x !== id && !others.includes(x)), ...others].slice(-MOST_KEPT) };
}

/** Every client of `open` folded (`to`) or unfolded. */
export function foldAll(k: ClientsKept, open: readonly string[], to: boolean): ClientsKept {
  const rest = k.folded.filter((x) => !open.includes(x));
  return { ...k, folded: to ? [...rest, ...open].slice(-MOST_KEPT) : rest };
}

/** `id` named `typed`; an empty name gives it its folder's name back. */
export function rename(k: ClientsKept, id: string, typed: string): ClientsKept {
  const name = cleanName(typed);
  const names = { ...k.names };
  delete names[id];
  if (name) names[id] = name;
  return { ...k, names };
}

/** The name a client shows: the one given here, else its own. */
export const shownName = (k: ClientsKept, id: string, own: string): string => k.names[id] ?? own;

export const pin = (k: ClientsKept, id: string, to: boolean): ClientsKept => (isPinned(k, id) === to ? k : { ...k, pinned: to ? withId(k.pinned, id) : without(k.pinned, id) });

/** `clients` as the list shows them: the pinned first, then the others; inside each, by the order the user gave, and
 *  those never moved after them as they opened. */
export function ordered<T extends { identity: string }>(k: ClientsKept, clients: readonly T[]): T[] {
  const place = (c: T, i: number): [number, number, number] => {
    const at = k.order.indexOf(c.identity);
    return [isPinned(k, c.identity) ? 0 : 1, at < 0 ? Number.MAX_SAFE_INTEGER : at, i];
  };
  return clients
    .map((c, i) => ({ c, p: place(c, i) }))
    .sort((a, b) => a.p[0] - b.p[0] || a.p[1] - b.p[1] || a.p[2] - b.p[2])
    .map((x) => x.c);
}

/** Why `id` cannot be put beside `target`, or null: a pinned client stays among the pinned, at the top. */
export const moveWhy = (k: ClientsKept, id: string, target: string): string | null =>
  id === target ? "It is there already" : isPinned(k, id) === isPinned(k, target) ? null : isPinned(k, id) ? "A pinned client stays among the pinned ones: unpin it first" : "The pinned clients stay at the top: pin this one first";

/** `id` put just before `target`, or after it (`after`), in the list `shown` (identities as shown now). A move
 *  `moveWhy` refuses changes nothing. The order kept is the whole shown list's, then what was kept of clients not open. */
export function move(k: ClientsKept, shown: readonly string[], id: string, target: string, after: boolean): ClientsKept {
  if (moveWhy(k, id, target) || !shown.includes(id) || !shown.includes(target)) return k;
  const rest = shown.filter((x) => x !== id);
  const at = rest.indexOf(target) + (after ? 1 : 0);
  const next = [...rest.slice(0, at), id, ...rest.slice(at)];
  return { ...k, order: [...k.order.filter((x) => !next.includes(x)), ...next].slice(-MOST_KEPT) };
}

/** One place up (`by` -1) or down (+1) among the clients `id` may stand beside; unchanged at an end. */
export function step(k: ClientsKept, shown: readonly string[], id: string, by: -1 | 1): ClientsKept {
  const peers = shown.filter((x) => isPinned(k, x) === isPinned(k, id));
  const target = peers[peers.indexOf(id) + by];
  return target === undefined ? k : move(k, shown, id, target, by === 1);
}

/** After the client in front changed to `front`: with `auto` on, it is unfolded and the other open ones fold. */
export const afterFront = (k: ClientsKept, open: readonly string[], front: string | null): ClientsKept => (k.auto && front !== null && open.includes(front) ? foldOthers(k, front, open) : k);

/** What a key does on a row of the list. `client`: the row is a client's own; `open`: that client is unfolded. */
export type RowStep = "unfold" | "fold" | "child" | "parent" | "next" | "prev" | "first" | "last" | "up" | "down" | "rename" | null;
export function rowStep(e: { key: string; altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean }, row: { client: boolean; open: boolean }): RowStep {
  if (e.ctrlKey || e.metaKey || e.shiftKey) return null;
  if (e.altKey) return row.client && e.key === "ArrowUp" ? "up" : row.client && e.key === "ArrowDown" ? "down" : null;
  switch (e.key) {
    case "ArrowDown":
      return "next";
    case "ArrowUp":
      return "prev";
    case "Home":
      return "first";
    case "End":
      return "last";
    case "ArrowRight":
      return row.client ? (row.open ? "child" : "unfold") : null;
    case "ArrowLeft":
      return row.client ? (row.open ? "fold" : null) : "parent";
    case "F2":
      return row.client ? "rename" : null;
    default:
      return null;
  }
}

/** What a client's row says beside its name: its unsaved documents and what needs a look, never colour alone. */
export interface ClientMarks {
  unsaved: number;
  /** Why it needs a look, in sentences; empty when nothing does. */
  warnings: string[];
  /** A database connection of it can be written to. */
  writing: boolean;
}

export interface MarkFacts {
  unsaved: number;
  /** Its format profile is known. */
  profile: boolean;
  /** Saves a studio ended while they wrote, put right as it opened. */
  cutOff: number;
  /** Its setup as last read; undefined while it has not been read. */
  setup: { server: { path: string; gone?: string | null } | null; connections: readonly { state: string }[] } | undefined;
}

export function marksOf(f: MarkFacts): ClientMarks {
  const warnings: string[] = [];
  if (!f.profile) warnings.push("Its format profile is not known");
  if (f.cutOff) warnings.push(`${f.cutOff} save${f.cutOff === 1 ? " was" : "s were"} cut off and put right: its files say which`);
  if (f.setup?.server?.gone) warnings.push(`Its server folder cannot be found: ${f.setup.server.path}`);
  const writing = !!f.setup?.connections.some((c) => c.state === "writing");
  if (writing) warnings.push("A database connection of it can be written to");
  return { unsaved: f.unsaved, warnings, writing };
}

/** A client's row in words, for its tooltip and a screen reader: its name, where it is, and its marks. */
export function rowTitle(name: string, path: string, profile: string | null, marks: ClientMarks, pinned: boolean): string {
  const said = [path, profile ?? "Profile not known"];
  if (pinned) said.push("Pinned");
  if (marks.unsaved) said.push(`${marks.unsaved} unsaved document${marks.unsaved === 1 ? "" : "s"}`);
  return [`${name}`, ...said, ...marks.warnings].join("\n");
}

/** A client's rows under its own, top to bottom. A page of its tab (Tables, Client folder, Effects, Maps), one of its
 *  roots (Server, Databases), its Make patch dialog, and its unsaved work in the right drawer. */
export type Section = "tables" | "folder" | "server" | "databases" | "effects" | "maps" | "patches" | "changes";
export const SECTION_LABEL: Record<Section, string> = { tables: "Tables", folder: "Client folder", server: "Server", databases: "Databases", effects: "Effects", maps: "Maps", patches: "Patches", changes: "Changes" };

/** The rows a client has now. `client`: it is an old client, whose tab has these pages (another archive has none).
 *  Changes shows only while something of it is not saved. Models and Problems are of a file and of a table, not of a
 *  client: they have no row here. */
export function sectionsOf(f: { client: boolean; unsaved: number }): Section[] {
  if (!f.client) return [];
  const rows: Section[] = ["tables", "folder", "server", "databases", "effects", "maps", "patches"];
  return f.unsaved > 0 ? [...rows, "changes"] : rows;
}

/** The fewest rows the list keeps in sight before it scrolls by itself, and a row's height in CSS pixels. */
export const LEAST_ROWS = 4;
export const ROW_PX = 28;
/** The least height of the list for `rows` rows in it: all of a short list, `LEAST_ROWS` of a long one. */
export const leastHeight = (rows: number): number => Math.min(Math.max(rows, 0), LEAST_ROWS) * ROW_PX;
