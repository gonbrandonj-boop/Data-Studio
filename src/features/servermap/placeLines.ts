// The list of everything placed on a map's 3D page (the World Outliner), as pure rules: one kind for each of the page's
// layers (the client's places and the server's rows) under its category, each thing by its row and its name or file;
// what a typed text, a chosen category and a chosen state leave; how the things left are grouped (by category, by kind,
// by file, by the editor's own folders); and which heading or thing stands on which line, found without a walk over
// the things. The page's layers are the only source: nothing is read again or kept here.

import type { LayerDef } from "../world/mapModel.ts";

/** A layer of the server's rows as the page has it (shapes.ts `Layer`). */
interface ServerLayer {
  list: string;
  count: number;
  shapes: readonly { row: number; text: string; at?: readonly number[] | null; boxes?: readonly { x0: number; z0: number; y0: number }[] }[];
}

/** What the list is organized by first. The last two are what a map holds besides: ladders, and a list of the file
 *  the client's own lists do not name. */
export const CATEGORIES = [
  "Buildings", "Shapes", "Objects", "Trees", "Grass", "Animated objects", "Dungeon geometry", "Effects", "NPCs", "Monsters", "Portals", "Spawn zones",
  "Named areas", "Sound zones", "Restricted zones", "Ladders", "Other lists",
] as const;
export type Category = (typeof CATEGORIES)[number];

/** A client's placement list by what the client's world loader does with it (`PlacementListInfo.kind`). */
const OF_LIST: Record<string, Category> = {
  building: "Buildings", shape: "Shapes", tree: "Trees", grass: "Grass", vaniType3: "Animated objects", vaniType0: "Animated objects", dungeon: "Dungeon geometry",
};
/** The client's other layers (mapModel `buildLayers`): a MANI row moves a building; music, ambient sounds and sound
 *  zones are all heard by where the player stands; named boxes and their labels are one list of the file. */
const OF_CLIENT: Record<string, Category> = {
  objects: "Objects", mani: "Animated objects", effects: "Effects", npcs: "NPCs", portals: "Portals", boxes: "Named areas", labels: "Named areas",
  soundZones: "Sound zones", music: "Sound zones", sounds: "Sound zones", zones: "Restricted zones", pieces: "Dungeon geometry",
};
const OF_SERVER: Record<string, Category> = {
  monster_areas: "Monsters", npcs: "NPCs", portals: "Portals", respawn_areas: "Spawn zones", named_areas: "Named areas", ladders: "Ladders",
};
/** A list's category by its own name only: a list named as a word every object has ("constructor") is none of them. */
const own = (of: Record<string, Category>, key: string): Category | undefined => (Object.prototype.hasOwnProperty.call(of, key) ? of[key] : undefined);

export interface PlaceKind {
  /** The client's layer (mapModel `buildLayers`) or the server's list: both have "npcs" and "portals". */
  id: string;
  client: boolean;
  name: string;
  colour: string;
  category: Category;
  /** Each thing's row in its list of the file, ascending, and its name or file. A row with no place is not drawn by
   *  the page and is not listed; `total` counts those too. */
  rows: readonly number[];
  names: readonly string[];
  total: number;
  /** Where thing `i` stands (x, z, or x, y, z), to know it again when the rows before it change; null without a place. */
  at: (i: number) => readonly number[] | null;
  /** Its things are parts of one model the page draws whole (a dungeon's pieces): none is hidden alone, so the list
   *  offers no eye for them. */
  fixed?: boolean;
}

/** The client's layers whose things are drawn as one model. */
const FIXED: ReadonlySet<string> = new Set(["pieces"]);

/** A kind by one word: the client's and the server's kinds of one name apart. */
export const kindKey = (k: Pick<PlaceKind, "client" | "id">): string => `${k.client ? "client" : "server"}:${k.id}`;
/** A thing by one word, as the page's tools know what is hidden and locked (tools/selection.ts `pickKey`). */
export const thingKey = (k: Pick<PlaceKind, "client" | "id">, row: number): string => `${k.client ? "c" : "s"}:${k.id}:${row}`;

type Shape = LayerDef["shapes"][number];
const spotOf = (s: Shape | undefined): readonly number[] | null =>
  !s ? null
  : s.kind === "point" || s.kind === "circle" ? [s.x, s.z]
  : s.kind === "rect" ? [s.minX, s.minZ]
  : s.kind === "poly" && s.points[0] ? s.points[0]
  : null;

/** The kinds that have things, the client's first, each in the order of the page's switches. `lists`: the client's
 *  placement lists, by which a list is a kind of building, tree or grass. */
export function placeKinds(
  client: readonly LayerDef[], server: readonly ServerLayer[], title: (list: string) => string, colour: (list: string) => string, lists: readonly { kind: string }[] = [],
): PlaceKind[] {
  const ofClient = (id: string): Category => (id.startsWith("pl:") ? own(OF_LIST, lists[Number(id.slice(3))]?.kind ?? "") : own(OF_CLIENT, id)) ?? "Other lists";
  return [
    ...client.map((l): PlaceKind => ({
      id: l.id, client: true, name: l.label, colour: l.color, category: ofClient(l.id), rows: l.rows, names: l.shapes.map((s) => s.label ?? ""), total: l.total, at: (i) => spotOf(l.shapes[i]), fixed: FIXED.has(l.id),
    })),
    ...server.map((l): PlaceKind => ({
      id: l.list, client: false, name: title(l.list), colour: colour(l.list), category: own(OF_SERVER, l.list) ?? "Other lists", rows: l.shapes.map((s) => s.row), names: l.shapes.map((s) => s.text), total: l.count,
      at: (i) => {
        const s = l.shapes[i], b = s?.boxes?.[0];
        return s?.at ?? (b ? [b.x0, b.y0, b.z0] : null);
      },
    })),
  ].filter((k) => k.rows.length > 0);
}

// ---- things ----------------------------------------------------------------------------------------------------------

/** Every thing of every kind by one number: a kind's things follow the kind's before it. */
export interface Things {
  kinds: readonly PlaceKind[];
  /** The number of each kind's first thing. */
  first: readonly number[];
  count: number;
}

export function thingsOf(kinds: readonly PlaceKind[]): Things {
  const first: number[] = [];
  let count = 0;
  for (const k of kinds) (first.push(count), (count += k.rows.length));
  return { kinds, first, count };
}

export interface Thing { kind: PlaceKind; /** Its place among its kind's things. */ i: number; row: number; name: string }

/** Thing `id`; null when there is none. */
export function thingAt(t: Things, id: number): Thing | null {
  if (!Number.isInteger(id) || id < 0 || id >= t.count) return null;
  let k = t.kinds.length - 1;
  while (t.first[k]! > id) k--;
  const kind = t.kinds[k]!, i = id - t.first[k]!;
  return { kind, i, row: kind.rows[i]!, name: kind.names[i]! };
}

/** Where `value` is in the ascending `list`; -1 when it is not. */
function placeIn(list: ArrayLike<number>, value: number): number {
  let low = 0, high = list.length - 1;
  while (low <= high) {
    const mid = (low + high) >> 1, at = list[mid]!;
    if (at === value) return mid;
    if (at < value) low = mid + 1;
    else high = mid - 1;
  }
  return -1;
}

/** The number of row `row` of the kind `key` (`kindKey`); -1 when it is not listed. */
/** The numbers of the things `keys` are (`thingKey`s), in the list's order; a key that is no thing of the list is left
 *  out. As many steps as there are keys, not as there are things. */
export function thingIds(t: Things, keys: Iterable<string>): number[] {
  const of = new Map(t.kinds.map((k, n) => [`${k.client ? "c" : "s"}:${k.id}`, n])), out: number[] = [];
  for (const key of keys) {
    // A kind's own name may hold a colon; the row is what follows the last one.
    const cut = key.lastIndexOf(":"), k = of.get(key.slice(0, cut)), row = Number(key.slice(cut + 1));
    const i = k === undefined || cut < 0 || key.length === cut + 1 ? -1 : placeIn(t.kinds[k]!.rows, row);
    if (i >= 0) out.push(t.first[k!]! + i);
  }
  return out.sort((a, b) => a - b);
}

export function idOf(t: Things, key: string, row: number): number {
  const k = t.kinds.findIndex((x) => kindKey(x) === key), i = k < 0 ? -1 : placeIn(t.kinds[k]!.rows, row);
  return i < 0 ? -1 : t.first[k]! + i;
}

// ---- what the page and the editor's own record say of a thing --------------------------------------------------------

/** What the page knows of a thing besides its row: the editor's own label and folder for it, and its state. */
export interface Marks {
  label: (key: string) => string;
  folder: (key: string) => number | null;
  hidden: (key: string) => boolean;
  locked: (key: string) => boolean;
  chosen: (key: string) => boolean;
  /** Its file is not in the client. */
  missing: (kind: PlaceKind, i: number) => boolean;
}
export const NO_MARKS: Marks = { label: () => "", folder: () => null, hidden: () => false, locked: () => false, chosen: () => false, missing: () => false };

export const SHOWS = ["all", "chosen", "hidden", "locked", "labelled", "missing"] as const;
export type Show = (typeof SHOWS)[number];
export const SHOW_WORDS: Record<Show, string> = { all: "Every state", chosen: "Chosen", hidden: "Hidden", locked: "Locked", labelled: "With a label", missing: "File not in the client" };

export interface Filter {
  /** Part of a name, a file or a label, in any case. */
  typed: string;
  category: Category | null;
  show: Show;
}
export const NO_FILTER: Filter = { typed: "", category: null, show: "all" };

/** The things a filter leaves, ascending; null when it leaves every one. */
export function leftBy(t: Things, f: Filter, m: Marks): number[] | null {
  const want = f.typed.trim().toLowerCase();
  if (!want && f.category === null && f.show === "all") return null;
  const out: number[] = [];
  t.kinds.forEach((kind, k) => {
    if (f.category !== null && kind.category !== f.category) return;
    const first = t.first[k]!;
    // A name is one text for all the rows of a file: it is put in lower case once.
    const seen = new Map<string, boolean>();
    const named = (name: string) => {
      let is = seen.get(name);
      if (is === undefined) seen.set(name, (is = name.toLowerCase().includes(want)));
      return is;
    };
    for (let i = 0; i < kind.rows.length; i++) {
      const key = f.show === "all" || f.show === "missing" ? "" : thingKey(kind, kind.rows[i]!);
      const shown =
        f.show === "all" ? true
        : f.show === "missing" ? m.missing(kind, i)
        : f.show === "chosen" ? m.chosen(key)
        : f.show === "hidden" ? m.hidden(key)
        : f.show === "locked" ? m.locked(key)
        : m.label(key) !== "";
      if (!shown) continue;
      if (want && !named(kind.names[i]!) && !m.label(thingKey(kind, kind.rows[i]!)).toLowerCase().includes(want)) continue;
      out.push(first + i);
    }
  });
  return out;
}

// ---- groups ----------------------------------------------------------------------------------------------------------

/** Things in ascending order: a run of numbers (`from` up to `to`, not with it), or each of them. */
export type Ids = { from: number; to: number } | readonly number[];
const run = (ids: Ids): ids is { from: number; to: number } => !Array.isArray(ids);
export const sizeOf = (ids: Ids): number => (run(ids) ? ids.to - ids.from : ids.length);
export const idAt = (ids: Ids, n: number): number => (run(ids) ? ids.from + n : ids[n]!);
export const placeOf = (ids: Ids, id: number): number => (run(ids) ? (id >= ids.from && id < ids.to ? id - ids.from : -1) : placeIn(ids, id));
const NONE: Ids = { from: 0, to: 0 };

export const GROUPINGS = ["category", "kind", "asset", "folder"] as const;
export type GroupBy = (typeof GROUPINGS)[number];
export const GROUP_WORDS: Record<GroupBy, string> = { category: "By category", kind: "By kind", asset: "By file or name", folder: "By my folders" };
export const groupBy = (kept: string): GroupBy => (GROUPINGS as readonly string[]).includes(kept) ? (kept as GroupBy) : "category";

export interface Group {
  /** Kept as the heading closed or open: the same for the same group of another map. */
  key: string;
  name: string;
  /** 1: under the group before it of depth 0, its `parent`. */
  depth: 0 | 1;
  parent: string | null;
  colour: string | null;
  /** The half its things are of; null when it holds both or says nothing of it. */
  side: "client" | "server" | null;
  /** Its own things: none for a group that only holds groups. */
  ids: Ids;
  /** Its things, those of the groups under it too. */
  count: number;
  /** The rows of the file it does not list (no place). */
  more: number;
  /** The editor's own folder it is; undefined for any other group. */
  folder?: number;
}

/** A kind's things among `left` (ascending; null: all of them). */
function ofKind(t: Things, k: number, left: readonly number[] | null, from = { at: 0 }): Ids {
  const first = t.first[k]!, to = first + t.kinds[k]!.rows.length;
  if (!left) return { from: first, to };
  const start = from.at;
  while (from.at < left.length && left[from.at]! < to) from.at++;
  return left.slice(start, from.at);
}

const side = (k: PlaceKind) => (k.client ? "client" : "server") as "client" | "server";
/** The folder of a thing no folder holds, and the key of that group. */
export const NO_FOLDER = "f:none";

/** The things left, in groups. `left`: `leftBy`'s; `folders`: the editor's own, in their order. A kind or a file left
 *  with nothing has no group; a folder is always there, to put things in. */
export function groupsOf(t: Things, left: readonly number[] | null, by: GroupBy, m: Marks, folders: readonly { id: number; name: string }[] = []): Group[] {
  const out: Group[] = [], walk = { at: 0 };
  const mine = t.kinds.map((_, k) => ofKind(t, k, left, walk));
  const some = (k: number) => sizeOf(mine[k]!) > 0;
  const kindGroup = (k: number, depth: 0 | 1, parent: string | null, name: string): Group => {
    const kind = t.kinds[k]!;
    return { key: `k:${kindKey(kind)}`, name, depth, parent, colour: kind.colour, side: side(kind), ids: mine[k]!, count: sizeOf(mine[k]!), more: kind.total - kind.rows.length };
  };
  if (by === "kind") {
    t.kinds.forEach((kind, k) => some(k) && out.push(kindGroup(k, 0, null, kind.name)));
    return out;
  }
  if (by === "category") {
    for (const category of CATEGORIES) {
      const of = t.kinds.flatMap((kind, k) => (kind.category === category && some(k) ? [k] : []));
      if (of.length === 1) out.push({ ...kindGroup(of[0]!, 0, null, category), key: `c:${category}` });
      if (of.length < 2) continue;
      const key = `c:${category}`;
      out.push({ key, name: category, depth: 0, parent: null, colour: t.kinds[of[0]!]!.colour, side: null, ids: NONE, count: of.reduce((n, k) => n + sizeOf(mine[k]!), 0), more: of.reduce((n, k) => n + t.kinds[k]!.total - t.kinds[k]!.rows.length, 0) });
      for (const k of of) out.push(kindGroup(k, 1, key, t.kinds[k]!.name));
    }
    return out;
  }
  if (by === "asset") {
    t.kinds.forEach((kind, k) => {
      if (!some(k)) return;
      const ids = mine[k]!, first = t.first[k]!, files = new Map<string, { name: string; ids: number[] }>();
      for (let n = 0, size = sizeOf(ids); n < size; n++) {
        const id = idAt(ids, n), name = kind.names[id - first]!, key = name.toLowerCase();
        let file = files.get(key);
        if (!file) files.set(key, (file = { name, ids: [] }));
        file.ids.push(id);
      }
      for (const [key, file] of [...files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
        out.push({ key: `a:${kindKey(kind)}:${key}`, name: file.name || "(no name)", depth: 0, parent: null, colour: kind.colour, side: side(kind), ids: file.ids, count: file.ids.length, more: 0 });
    });
    return out;
  }
  const held = new Map<number, number[]>(folders.map((f) => [f.id, []])), free: number[] = [];
  t.kinds.forEach((kind, k) => {
    const ids = mine[k]!, first = t.first[k]!;
    for (let n = 0, size = sizeOf(ids); n < size; n++) {
      const id = idAt(ids, n), folder = m.folder(thingKey(kind, kind.rows[id - first]!));
      (folder !== null ? (held.get(folder) ?? free) : free).push(id);
    }
  });
  for (const f of folders) out.push({ key: `f:${f.id}`, name: f.name, depth: 0, parent: null, colour: null, side: null, ids: held.get(f.id)!, count: held.get(f.id)!.length, more: 0, folder: f.id });
  if (free.length || !folders.length) out.push({ key: NO_FOLDER, name: "Not in a folder", depth: 0, parent: null, colour: null, side: null, ids: free, count: free.length, more: 0 });
  return out;
}

/** The things of the groups, without the headings. */
export const thingCount = (groups: readonly Group[]): number => groups.reduce((n, g) => n + (g.depth === 0 ? g.count : 0), 0);

// ---- lines -----------------------------------------------------------------------------------------------------------

/** The groups as lines: each group shown is its heading, then its things when it is open. A group under a closed one
 *  is not shown. */
export interface Layout {
  /** The groups whose heading is shown, and the line of each heading. */
  shown: readonly Group[];
  starts: readonly number[];
  open: readonly boolean[];
  lines: number;
}

export function layoutOf(groups: readonly Group[], closed: ReadonlySet<string>): Layout {
  const shown: Group[] = [], starts: number[] = [], open: boolean[] = [];
  let lines = 0;
  for (const g of groups) {
    if (g.parent !== null && closed.has(g.parent)) continue;
    const is = !closed.has(g.key);
    shown.push(g);
    starts.push(lines);
    open.push(is);
    lines += 1 + (is ? sizeOf(g.ids) : 0);
  }
  return { shown, starts, open, lines };
}

export type Line = { heading: true; group: Group; open: boolean } | { heading: false; group: Group; id: number };

/** What stands on line `line`; null past the end. */
export function lineAt(l: Layout, line: number): Line | null {
  if (!Number.isInteger(line) || line < 0 || line >= l.lines) return null;
  let low = 0, high = l.shown.length - 1;
  while (low < high) {
    const mid = (low + high + 1) >> 1;
    if (l.starts[mid]! <= line) low = mid;
    else high = mid - 1;
  }
  const group = l.shown[low]!, n = line - l.starts[low]! - 1;
  return n < 0 ? { heading: true, group, open: l.open[low]! } : { heading: false, group, id: idAt(group.ids, n) };
}

/** The line of thing `id`; -1 when the filter leaves it out or its group is closed. */
export function lineOf(l: Layout, id: number): number {
  if (id < 0) return -1;
  for (let g = 0; g < l.shown.length; g++) {
    if (!l.open[g]) continue;
    const n = placeOf(l.shown[g]!.ids, id);
    if (n >= 0) return l.starts[g]! + 1 + n;
  }
  return -1;
}

/** The groups that hold thing `id`, the outer one first: what is opened to show it. Empty when the filter leaves it out. */
export function groupsWith(groups: readonly Group[], id: number): string[] {
  const g = id < 0 ? undefined : groups.find((x) => placeOf(x.ids, id) >= 0);
  return g ? [...(g.parent !== null ? [g.parent] : []), g.key] : [];
}

/** The thing's line next after `from` going `by` (down 1, up -1), past the headings; -1 when there is none that way.
 *  `from` may be one before the first line or one after the last. */
export function stepLine(l: Layout, from: number, by: 1 | -1): number {
  for (let i = from + by; i >= 0 && i < l.lines; i += by) if (!lineAt(l, i)!.heading) return i;
  return -1;
}

/** The most things a range of lines chooses at once. */
export const RANGE_MOST = 20_000;

/** The things on the lines from `a` to `b` (either way round), with both; no more than `RANGE_MOST`, counted from `a`.
 *  `cut` when the lines held more: the page says so (`rangeCutWords`), so nothing is left out in silence. */
export function rangeOf(l: Layout, a: number, b: number): { ids: number[]; cut: boolean } {
  if (!Number.isInteger(a) || !Number.isInteger(b) || l.lines === 0) return { ids: [], cut: false };
  const within = (n: number) => Math.min(Math.max(n, 0), l.lines - 1);
  [a, b] = [within(a), within(b)];
  const ids: number[] = [], by = a <= b ? 1 : -1, more = (i: number) => (by > 0 ? i <= b : i >= b);
  let i = a;
  for (; more(i) && ids.length < RANGE_MOST; i += by) {
    const line = lineAt(l, i);
    if (line && !line.heading) ids.push(line.id);
  }
  // Cut only when a thing was left: the headings after the last one taken are not things.
  let cut = false;
  for (; more(i) && !cut; i += by) cut = lineAt(l, i)?.heading === false;
  return { ids, cut };
}

/** The things on the lines from `a` to `b`: `rangeOf`'s, for a caller that has no use for whether more were there. */
export const thingsBetween = (l: Layout, a: number, b: number): number[] => rangeOf(l, a, b).ids;

/** What the page says when a range was cut at the most. */
export const rangeCutWords = () =>
  `A range chooses at most ${RANGE_MOST.toLocaleString("en-US")} things at once: the first ${RANGE_MOST.toLocaleString("en-US")} from the line clicked before are chosen. The toolbar's "By name" and the Edit menu's "Choose all like this" choose every place of a model that is shown, however many`;
