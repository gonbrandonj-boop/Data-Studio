// The editor's own record of a map's list of placed things, as pure rules: its folders, and for a thing the folder it
// is in and the label it was given. None of it is the game's: it is kept in the studio's own folder for the map
// (worldApi.outline), never in the client's or the server's files. A map's files know a thing only by its list and its
// row, and a row's number changes when a row before it is added or taken out, so each kept thing also says the name
// and the place its row had: by those it is found again (`matched`). One that is not found is kept, marked as gone
// (its row may be another thing's by then), and said.
// Pure: no imports but types, so the tests run it.

import { kindKey, thingKey, type PlaceKind } from "./placeLines.ts";

/** A folder, which is also a layer of the editor's own: `hidden`, its things are not drawn and not chosen in the
 *  picture; `locked`, they are not chosen there and not changed. Kept with the map, like the folder. */
export interface Folder { id: number; name: string; hidden?: boolean; locked?: boolean }
/** A thing the record says something of. `list`: its kind (`kindKey`); `name` and `at`: what its row held when this
 *  was kept; `of`: how many rows its list had then (0: not known). `gone`: no row of the map was it then, so `row` is
 *  only the one it had last and may be another thing's now. */
export interface Kept { list: string; row: number; name: string; at: [number, number, number] | null; folder: number | null; label: string; of: number; gone: boolean }

export const NAME_MOST = 80, LABEL_MOST = 120, FOLDERS_MOST = 2_000, KEPT_MOST = 200_000;
/** The longest name of a thing the studio keeps (its own rule, `studio-world` outline.rs). */
export const THING_NAME_MOST = 260;

const spot = (at: readonly number[] | null): [number, number, number] | null => (at && at.every(Number.isFinite) ? [at[0] ?? 0, at[1] ?? 0, at[2] ?? 0] : null);
/** Two places as the files hold them: a number kept as text comes back as the nearest f32's. */
const sameSpot = (a: readonly number[] | null, b: readonly number[] | null) => (!a || !b ? a === b : a.every((v, i) => Math.fround(v) === Math.fround(b[i] ?? NaN)));
const print = (name: string, at: readonly number[] | null) => `${name.toLowerCase()}|${at ? at.map(Math.fround).join(",") : ""}`;

export interface Matched {
  /** Each thing found, on the row that holds it now, by `thingKey`. */
  by: ReadonlyMap<string, Kept>;
  /** The record as it is to be kept: the found ones with their rows, names and places as they are now, then the ones
   *  not found, marked `gone` and otherwise unchanged. */
  kept: Kept[];
  /** Those of `kept` that no row of the map is: their kind is not on the map, or their row is gone. */
  lost: number;
  /** A row, a name or a place of the record differs from what was given: it is to be kept anew. */
  changed: boolean;
}

/** Where a kind's row `row` is among its things; -1 when it is not listed. */
function placeOfRow(kind: PlaceKind, row: number): number {
  let low = 0, high = kind.rows.length - 1;
  while (low <= high) {
    const mid = (low + high) >> 1, at = kind.rows[mid]!;
    if (at === row) return mid;
    if (at < row) low = mid + 1;
    else high = mid - 1;
  }
  return -1;
}

/** Each kept thing on the row that is it now. A thing is its own row while that row has its name and its place. Else
 *  it is the row of its kind with that name at that place (the nearest by number, when several are), which is where
 *  it went when rows before it were added or taken out. Else it is its own row still, when that has its name and its
 *  list has as many rows as when it was kept: it was moved. With another number of rows its row may hold the next
 *  thing of that name (a wood of one tree), so it is not found: a label never goes to another thing by a guess. And
 *  it is its own row still when that stands at its place and its list has as many rows as when it was kept, whatever
 *  the row names now: it was given another file (the Content Browser's replace, a renamed name). No row is two
 *  things. */
export function matched(kept: readonly Kept[], kinds: readonly PlaceKind[]): Matched {
  const of = new Map(kinds.map((k) => [kindKey(k), k])), by = new Map<string, Kept>(), taken = new Set<string>();
  const prints = new Map<PlaceKind, Map<string, number[]>>();
  const printsOf = (kind: PlaceKind) => {
    let p = prints.get(kind);
    if (p) return p;
    prints.set(kind, (p = new Map()));
    for (let i = 0; i < kind.rows.length; i++) {
      const key = print(kind.names[i]!, spot(kind.at(i))), rows = p.get(key);
      if (rows) rows.push(i);
      else p.set(key, [i]);
    }
    return p;
  };
  const out: Kept[] = [], lost: Kept[] = [];
  let changed = false;
  const lose = (k: Kept) => {
    if (!k.gone) changed = true;
    lost.push(k.gone ? k : { ...k, gone: true });
  };
  const put = (k: Kept, kind: PlaceKind, i: number) => {
    const row = kind.rows[i]!, name = kind.names[i]!, at = spot(kind.at(i)), key = thingKey(kind, row);
    // A name the studio does not keep (the row was renamed past its limit) would have the whole record refused.
    if ([...name].length > THING_NAME_MOST) return lose(k);
    const now = k.row === row && k.name === name && sameSpot(k.at, at) && k.of === kind.total && !k.gone ? k : { ...k, row, name, at, of: kind.total, gone: false };
    if (now !== k) changed = true;
    taken.add(key);
    by.set(key, now);
    out.push(now);
  };
  // The ones that are their own row first, so none of them loses its row to one that looks for a new one.
  const later: [Kept, PlaceKind][] = [];
  for (const k of kept) {
    const kind = of.get(k.list), i = kind ? placeOfRow(kind, k.row) : -1;
    if (!kind) lose(k);
    else if (i >= 0 && kind.names[i]!.toLowerCase() === k.name.toLowerCase() && sameSpot(k.at, spot(kind.at(i))) && !taken.has(thingKey(kind, k.row))) put(k, kind, i);
    else later.push([k, kind]);
  }
  for (const [k, kind] of later) {
    const free = (i: number) => !taken.has(thingKey(kind, kind.rows[i]!));
    // One kept with no place is known by its own row only: a name alone is every thing of that name.
    const like = k.at ? (printsOf(kind).get(print(k.name, k.at)) ?? []).filter(free) : [];
    const near = like.reduce<number>((best, i) => (best < 0 || Math.abs(kind.rows[i]! - k.row) < Math.abs(kind.rows[best]! - k.row) ? i : best), -1);
    const own = placeOfRow(kind, k.row);
    if (near >= 0) put(k, kind, near);
    else if (own >= 0 && free(own) && k.of > 0 && k.of === kind.total && (kind.names[own]!.toLowerCase() === k.name.toLowerCase() || (k.at !== null && sameSpot(k.at, spot(kind.at(own)))))) put(k, kind, own);
    else lose(k);
  }
  return { by, kept: [...out, ...lost], lost: lost.length, changed };
}

/** A kept thing of row `row` of `kind` as it stands now, saying `say` of it; null when that leaves nothing to keep. */
export function keptOf(kind: PlaceKind, i: number, was: Kept | undefined, say: Partial<Pick<Kept, "folder" | "label">>): Kept | null {
  const next: Kept = { list: kindKey(kind), row: kind.rows[i]!, name: kind.names[i]!, at: spot(kind.at(i)), folder: was?.folder ?? null, label: was?.label ?? "", of: kind.total, gone: false, ...say };
  return next.folder === null && next.label === "" ? null : next;
}

/** The record with `say` said of each of `things` (a kind and the place of a thing among its things). `kept` is
 *  `Matched.kept`, `by` its map. */
export function said(kept: readonly Kept[], by: ReadonlyMap<string, Kept>, things: readonly { kind: PlaceKind; i: number }[], say: Partial<Pick<Kept, "folder" | "label">>): Kept[] {
  const next = new Map<Kept, Kept | null>(), added: Kept[] = [];
  for (const { kind, i } of things) {
    const was = by.get(thingKey(kind, kind.rows[i]!)), now = keptOf(kind, i, was, say);
    if (was) next.set(was, now);
    else if (now) added.push(now);
  }
  return [...kept.flatMap((k) => (next.has(k) ? (next.get(k) ?? []) : [k])), ...added];
}

/** Why `things` cannot be said anything of in a record of `kept` things; null when they can. The studio refuses a
 *  whole record that breaks one of its rules, so one thing over a limit would keep every later change from being
 *  kept: it is refused here, alone, and said. */
export function notSaid(kept: number, things: readonly { kind: PlaceKind; i: number }[]): string | null {
  if (kept + things.length > KEPT_MOST) return `A map keeps folders and labels for at most ${KEPT_MOST.toLocaleString("en-US")} things`;
  const long = things.find(({ kind, i }) => [...(kind.names[i] ?? "")].length > THING_NAME_MOST);
  return long ? `"${long.kind.names[long.i]!.slice(0, 40)}…" has a name longer than ${THING_NAME_MOST} characters: no folder or label is kept for it` : null;
}

/** A label as it is kept; a string that says why it is refused comes back as `{ why }`. */
export function cleanLabel(text: string): string | { why: string } {
  const label = text.trim();
  return [...label].length > LABEL_MOST ? { why: `A label is at most ${LABEL_MOST} characters` } : label;
}

/** The folders with a new one named `name`, or why not. */
export function folderAdded(folders: readonly Folder[], name: string): Folder[] | { why: string } {
  const clean = name.trim();
  if (!clean) return { why: "Type the folder's name first" };
  if ([...clean].length > NAME_MOST) return { why: `A folder's name is at most ${NAME_MOST} characters` };
  if (folders.some((f) => f.name.toLowerCase() === clean.toLowerCase())) return { why: `A folder named "${clean}" is there already` };
  if (folders.length >= FOLDERS_MOST) return { why: `A map has at most ${FOLDERS_MOST.toLocaleString("en-US")} folders` };
  return [...folders, { id: folders.reduce((most, f) => Math.max(most, f.id), 0) + 1, name: clean }];
}

/** The folders with folder `id` named `name`, or why not. */
export function folderNamed(folders: readonly Folder[], id: number, name: string): Folder[] | { why: string } {
  const rest = folders.filter((f) => f.id !== id), made = folderAdded(rest, name);
  if (!Array.isArray(made)) return made as { why: string };
  return folders.map((f) => (f.id === id ? { ...f, name: name.trim() } : f));
}

/** The folders with folder `id` hidden or shown, locked or unlocked. A flag that is off is not kept at all, so a
 *  folder that is neither is in the record as it was before folders were layers. */
export function folderSet(folders: readonly Folder[], id: number, say: { hidden?: boolean; locked?: boolean }): Folder[] {
  return folders.map((f) => {
    if (f.id !== id) return f;
    const { hidden, locked } = { hidden: !!f.hidden, locked: !!f.locked, ...say };
    return { id: f.id, name: f.name, ...(hidden ? { hidden } : {}), ...(locked ? { locked } : {}) };
  });
}

export interface Layers { hidden: ReadonlySet<string>; locked: ReadonlySet<string> }
const NO_KEYS: ReadonlySet<string> = new Set();
export const NO_LAYERS: Layers = { hidden: NO_KEYS, locked: NO_KEYS };

/** `own` and what the folders add: the one same set when either is empty. */
export const withLayer = (own: ReadonlySet<string>, layer: ReadonlySet<string>): ReadonlySet<string> => (layer.size === 0 ? own : own.size === 0 ? layer : new Set([...own, ...layer]));
/** `keys` without what the folders hold: the page keeps only what it hid or locked itself. */
export const lessLayer = (keys: ReadonlySet<string>, layer: ReadonlySet<string>): ReadonlySet<string> => (layer.size === 0 ? keys : new Set([...keys].filter((k) => !layer.has(k))));

/** The things the folders hide and lock, by their keys on the page (`Matched.by`'s). One same answer while no folder
 *  is hidden or locked, so the page does nothing more for a map with none. */
export function layersOf(folders: readonly Folder[], by: ReadonlyMap<string, Kept>): Layers {
  const hides = new Set(folders.filter((f) => f.hidden).map((f) => f.id)), locks = new Set(folders.filter((f) => f.locked).map((f) => f.id));
  if (!hides.size && !locks.size) return NO_LAYERS;
  const hidden = new Set<string>(), locked = new Set<string>();
  for (const [key, k] of by) {
    if (k.folder === null) continue;
    if (hides.has(k.folder)) hidden.add(key);
    if (locks.has(k.folder)) locked.add(key);
  }
  return { hidden: hidden.size ? hidden : NO_KEYS, locked: locked.size ? locked : NO_KEYS };
}

// ---- Undo and Redo of the folders and labels ----

/** One change of the folders, of what is in them or of a label, as Undo takes it back: the folders and the kept
 *  things as they were before it, and what it was, in words. `merge`: a change of the same kind to the same thing
 *  made right after it is one step with it (a label typed in two goes). */
export interface OutlineStep { about: string; folders: readonly Folder[]; things: readonly Kept[]; merge?: string }
/** The steps Undo takes back, the oldest first, and the ones Redo makes again, the next last. */
export interface OutlineSteps { undo: readonly OutlineStep[]; redo: readonly OutlineStep[] }
export const NO_STEPS: OutlineSteps = { undo: [], redo: [] };
/** The most steps kept: past it the oldest is let go, and Undo stops there. */
export const STEPS_MOST = 200;

type Arranged = { folders: readonly Folder[]; things: readonly Kept[] };

/** The steps with one more: the record was `before`, and the change is `about`. What Redo could make again is gone. */
export function stepMade(steps: OutlineSteps, before: Arranged, about: string, merge?: string): OutlineSteps {
  const top = steps.undo.at(-1);
  if (merge && top?.merge === merge) return { undo: [...steps.undo.slice(0, -1), { ...top, about }], redo: [] };
  const step: OutlineStep = { about, folders: before.folders, things: before.things, ...(merge ? { merge } : {}) };
  return { undo: [...steps.undo, step].slice(-STEPS_MOST), redo: [] };
}

/** One step taken back (`verb` "Undo") or made again ("Redo") on the record as it is `now`: the steps then, and the
 *  folders and things the record gets. Null when there is no such step. */
export function stepTaken(steps: OutlineSteps, verb: "Undo" | "Redo", now: Arranged): { steps: OutlineSteps; to: Arranged; about: string } | null {
  const [from, onto] = verb === "Undo" ? [steps.undo, steps.redo] : [steps.redo, steps.undo];
  const step = from.at(-1);
  if (!step) return null;
  // The other way holds the record as it is now, under the same words; it merges with nothing.
  const other: OutlineStep = { about: step.about, folders: now.folders, things: now.things };
  const [left, more] = [from.slice(0, -1), [...onto, other]];
  return { steps: verb === "Undo" ? { undo: left, redo: more } : { undo: more, redo: left }, to: { folders: step.folders, things: step.things }, about: step.about };
}

/** A folder's name for a step's words; its number when it is no folder of the record. */
export const folderName = (folders: readonly Folder[], id: number): string => folders.find((f) => f.id === id)?.name ?? `folder ${id}`;

/** What a change of folder `id`'s layer says, in words: the flags that change, as the folder's row shows them. */
export function layerWords(folders: readonly Folder[], id: number, say: { hidden?: boolean; locked?: boolean }): string | null {
  const f = folders.find((x) => x.id === id);
  if (!f) return null;
  const did = [say.hidden !== undefined && say.hidden !== !!f.hidden && (say.hidden ? "hidden" : "shown"), say.locked !== undefined && say.locked !== !!f.locked && (say.locked ? "locked" : "unlocked")].filter(Boolean);
  return did.length ? `Folder "${f.name}" ${did.join(" and ")}` : null;
}

/** The record without folder `id`: its things are in no folder, and one that has no label either is not kept. */
export function folderRemoved(folders: readonly Folder[], kept: readonly Kept[], id: number): { folders: Folder[]; kept: Kept[] } {
  return {
    folders: folders.filter((f) => f.id !== id),
    kept: kept.flatMap((k) => (k.folder !== id ? [k] : k.label ? [{ ...k, folder: null }] : [])),
  };
}
