// An old client's .wld and TacticsZone.zon edited: the tab keeps its edits as a list, and each call
// applies them to the file as it is now (src-tauri legacy/map_edit.rs). Undo drops the last edit.

import { invoke } from "@tauri-apps/api/core";
import type { ClientChanges } from "./editApi";
import type { ClientRow, FolderNode } from "./openApi";
import { groundWords, type GroundOp } from "./groundApi.ts";
import { waterWords, type WaterOp } from "./waterOp.ts";

/** The server map's NPC a client NPC is taken out with (map_edit.rs `ServerNpc`): its type and id, and the x and z of
 *  its first point then. The client's map is not saved while the server's map still holds it (halves.ts
 *  `serverStillHolds`). */
export interface ServerNpc { kind: number; id: number; x: number; z: number }

/** `held`: what the edit's row or name held when it was first read, filled by that reading; the edit applies only
 * where its row still holds it. `was`: what the edit took the place of, filled by the same reading. */
export type MapOp =
  /** `also`: more values of the same row, set with it as one edit (a move or a turn in 3D). `was`: what `column` and
   *  each of `also` held before, in that order. */
  | { op: "set"; list: string; row: number; column: string; value: string; also?: { column: string; value: string }[]; held?: string; was?: string[] }
  | { op: "rename"; names: string; at: number; name: string; held?: string; was?: string }
  /** `place`: position, forward and up where it goes, instead of row `like`'s. */
  | { op: "add"; list: string; name: string; like: number | null; place?: number[]; held?: string }
  | { op: "delete"; list: string; at: number; held?: string }
  /** A new portal or NPC after the last: row `like`'s values (an NPC without its patrol points), else zeros. */
  | { op: "appendRow"; list: string; like: number | null; held?: string }
  /** The last portal, NPC, object or named box taken out; a placement or sound zone from anywhere (the rows after it move up).
   *  `withServer`: an NPC from anywhere in its list, with the server map's NPC taken out in the same step. */
  | { op: "removeRow"; list: string; row: number; held?: string; withServer?: ServerNpc }
  /** Rows `rows` of `list`, which all name file `from`, name file `name` instead: looked for by name in the map's own
   *  names, and added after the last when the map does not hold it (map_edit.rs `Op::Replace`). For `effects` both are
   *  sequence numbers. Refused whole when a row names another file than `from` by then. */
  | { op: "replace"; list: string; rows: number[]; from: string; name: string }
  /** A sound zone (`soundZones`, `names` its 1 to 4 sounds) or a named box (`areas`, `names` its one name, of type `kind`,
   *  else 0) after the last, over the box `minimum` to `maximum` (x, y, z). */
  | { op: "addBox"; list: string; minimum: number[]; maximum: number[]; names: string[]; kind?: number }
  | { op: "heights"; path: string; sha256: string | null }
  /** The field given a water layout of its own, with a tile size, a colour, a frame time or frames set in it, written
   *  when the map is saved (waterOp.ts; map_edit_water.rs). */
  | WaterOp
  /** The ground shaped, painted, a road laid or a rule run (groundApi.ts). */
  | GroundOp;

/** An edit not applied to the file as it is now, as its row no longer holds what it held; the words say which and
 * why. */
export interface MapRefused {
  op: MapOp;
  why: string;
}

interface MapColumn {
  key: string;
  label: string;
  kind: "u8" | "u16" | "u32" | "i32" | "f32" | "text" | "tail";
  /** False: the client's source does not say what it is; it is shown as a number. */
  known: boolean;
}

interface MapList {
  key: string;
  label: string;
  columns: MapColumn[];
  count: number;
  /** The name list its File column counts in. */
  names: string | null;
  /** A file can be added to it, or taken out with its places. */
  files: boolean;
}

interface MapNames {
  key: string;
  label: string;
  /** The client's folder it reads the names from, when it reads them as files. */
  folder: string | null;
  names: string[];
}

export interface MapEdit {
  title: string;
  seen: string;
  /** The SHA-256 of the file the edits began on. */
  base: string;
  ops: MapOp[];
  changed: boolean;
  notes: string[];
  /** The edits a reading of the file as it is now did not apply (absent when none). */
  refused?: MapRefused[];
  codePage: string;
  lists: MapList[];
  names: MapNames[];
  side: number | null;
  rows: string[][];
  /** Each row's identity across the tab's edits (map_ids.rs): a row the file held when the edits began by its place
   *  in that file (`12`), a row an edit added by that edit (`+3.0`), a row a rule laid (`~7`). Empty when the list's
   *  rows are no longer followed. */
  ids: string[];
  /** What the file the edits began on holds for each row, value by value; null for a row that is not in it. */
  asRead: (string[] | null)[];
}

/** What row `row` of `v` is to the file its edits began on: `added` (the file does not hold it), else the columns
 *  whose value the edits changed, each with what the file holds (`was`). Null when the row's identity is not known. */
export function rowChange(v: Pick<MapEdit, "rows" | "ids" | "asRead">, row: number): { added: true } | { added: false; was: Map<number, string> } | null {
  const id = v.ids[row];
  const now = v.rows[row];
  if (id === undefined || !now) return null;
  const read = v.asRead[row];
  if (!read) return { added: true };
  const was = new Map<number, string>();
  read.forEach((value, k) => {
    if (value !== now[k]) was.set(k, value);
  });
  return { added: false, was };
}

interface MapSaved {
  message: string;
  changes: ClientChanges | null;
  /** The save's number among those Undo can step back over (map_edit_steps.rs); absent when it staged nothing or
   *  was not kept (the message says why). */
  step?: number;
}

/** What stepping back over a save left: the change list, the map's SHA-256 now (the file the save's edits began
 *  on) and the client's index as read. */
export interface MapBack {
  changes: ClientChanges;
  base: string;
  seen: string;
  message: string;
}

/** What the history holds of saves Undo can step back over, under the budget set in Settings. `kept`: how many of
 *  the steps asked about still are. */
export interface HistoryHeld {
  saves: number;
  bytes: number;
  budgetMb: number;
  kept?: number;
}

/** What a save left when the program stopped before it ended: where its file stands, in words, and the edits it kept
 *  (none when what it kept does not read). */
export interface MapLeft {
  words: string;
  title: string;
  base: string;
  ops: MapOp[];
}

/** Those shown what the history memory holds (the History panel of each map, Settings) read it again when it changes:
 *  at each save into a change list (it may have needed another save's room), at each step back over one, and when
 *  its size is set. `memoryChanged` tells them; `onMemoryChanged` answers how to stop listening. */
const shown = new Set<() => void>();
export const memoryChanged = () => shown.forEach((told) => told());
export const onMemoryChanged = (told: () => void) => (shown.add(told), () => void shown.delete(told));
const telling = <T>(done: T): T => (memoryChanged(), done);

/** Every call names the tab's file (`name`, as its first reading had it) beside its place `entry`; one
 *  whose place holds another file now is refused (a conflict: the tab keeps its edits), never applied there. */
export const mapEditApi = {
  edit: (archiveId: number, entry: number, name: string | null, base: string | null, ops: MapOp[], list: string | null) =>
    invoke<MapEdit>("legacy_map_edit", { archiveId, entry, name, base, ops, list }),
  /** To the client's change list when `target` is null, else as a new file. */
  save: (archiveId: number, entry: number, name: string, seen: string, base: string, ops: MapOp[], target: string | null) =>
    invoke<MapSaved>("legacy_map_save", { archiveId, entry, name, seen, base, ops, target }).then(telling),
  /** Refused, in words, when the world file `target`, or a label file its save would write beside it, is there
   *  already: asked before a map is saved as new files into a folder the user chose. */
  targetFree: (archiveId: number, entry: number, name: string, base: string, ops: MapOp[], target: string) =>
    invoke<null>("legacy_map_target_free", { archiveId, entry, name, base, ops, target }),
  heightsOut: (archiveId: number, entry: number, name: string, base: string, ops: MapOp[], target: string) =>
    invoke<string>("legacy_map_heights_out", { archiveId, entry, name, base, ops, target }),
  /** What a save of the file left when the program stopped before it ended, or null; with `forget`, it is removed. */
  left: (archiveId: number, entry: number, name: string | null, forget: boolean) =>
    invoke<MapLeft | null>("legacy_map_save_left", { archiveId, entry, name, forget }),
  /** Steps back over save `step` of the file: the change list holds again what it held before that save. Refused,
   *  with nothing changed, when that save is no longer kept (`gone`) or the file is not as it left it (`conflict`). */
  stepBack: (archiveId: number, entry: number, name: string | null, step: number) =>
    invoke<MapBack>("legacy_map_step_back", { archiveId, entry, name, step }).then(telling),
  historyHeld: (steps: number[]) => invoke<HistoryHeld>("legacy_map_history_held", { steps }),
};

/** A save of the tab's edits that Undo can step back over: its number in the studio's history, the file its edits
 *  began on, and the edits as the tab kept them then. */
export interface SavedStep {
  step: number;
  base: string;
  ops: MapOp[];
  joined?: number[];
}

/** What a tab keeps of its edits, as the last answer left them: the file they began on, the client's index as read,
 * the edits, and the list shown; `refused`, the edits kept listed that were not applied. */
export interface MapDraft {
  base: string | null;
  /** The file the edits are for, by its name in the client, as their first reading had it. */
  name?: string;
  seen: string | null;
  ops: MapOp[];
  list: string | null;
  refused?: MapRefused[];
  /** The edits made by the same gesture as the one before them: Undo takes them back together. */
  joined?: number[];
  /** The gestures Undo took back, the last one last: Redo makes the last again. Any other edit empties it
   *  (`editInTurn`). Never sent to the file. */
  undone?: MapOp[][];
  /** The saves of this tab's edits that Undo can step back over, the oldest first: with no edit left to take back,
   *  Undo takes the last one out of the change list and its edits are the tab's again (`steppedBack`). Never sent to
   *  the file. */
  past?: SavedStep[];
}

/** `d` without its last gesture: the last edit, and those joined to it. Redo can make it again (`undone`). */
export function undoStep(d: MapDraft): MapDraft {
  if (d.ops.length === 0) return d;
  const joined = new Set(d.joined ?? []);
  let cut = d.ops.length - 1;
  while (cut > 0 && joined.has(cut)) cut--;
  // shortcut: an edit the backend did not apply shifts the marks after it; then Undo may take one edit too few or many.
  const ops = d.ops.slice(0, cut), kept = [...joined].filter((i) => i < ops.length);
  const { joined: _, ...rest } = d;
  return { ...rest, ops, ...(kept.length ? { joined: kept } : {}), undone: [...(d.undone ?? []), d.ops.slice(cut)] };
}

/** `d` with the gesture the last Undo took back made again, as one step. */
export function redoStep(d: MapDraft): MapDraft {
  const again = d.undone?.at(-1);
  if (!d.undone || !again) return d;
  const from = d.ops.length, joined = [...(d.joined ?? []), ...again.slice(1).map((_, i) => from + 1 + i)];
  const { joined: _, undone: __, ...rest } = d;
  const left = d.undone.slice(0, -1);
  return madeAgain({ ...rest, ops: [...d.ops, ...again], ...(joined.length ? { joined } : {}), ...(left.length ? { undone: left } : {}) });
}

/** The lists a Redo built: one the file refuses is not a typed edit to keep listed (`editInTurn`). */
const redone = new WeakSet<MapDraft>();
export const madeAgain = (d: MapDraft): MapDraft => (redone.add(d), d);

/** `d` once its edits are in the client's change list: none is left to save. What Undo took back before the save
 *  stays to be made again, on the saved map. `step`: the save's number when Undo can step back over it (it joins
 *  `past`); null when the save was staged but not kept, so no earlier save can be stepped back over either; "same"
 *  when it staged nothing (the file is as it was), so the earlier saves stand. The edits that were not applied stay
 *  listed. */
export function afterSave(d: MapDraft, step: number | null | "same" = null): MapDraft {
  const { joined, past, ...rest } = d;
  const saved: SavedStep[] | undefined =
    step === "same" ? past : typeof step === "number" && d.base && d.ops.length ? [...(past ?? []), { step, base: d.base, ops: d.ops, ...(joined?.length ? { joined } : {}) }] : undefined;
  return { ...rest, base: null, seen: null, ops: [], ...(saved?.length ? { past: saved } : {}) };
}

/** How `afterSave` is told of a save's answer: its step, "same" when it staged nothing, null when it was not kept. */
export const stepOf = (saved: { changes: unknown; step?: number }): number | null | "same" => saved.step ?? (saved.changes ? null : "same");

/** Whether Undo has a save to step back over: the tab holds no edit of its own, and a save of its edits is kept. */
export const canStepBack = (d: MapDraft) => d.ops.length === 0 && !!d.past?.length;

/** `d` once its last save was stepped back over (`back`): that save's edits are the tab's own again, not saved, on the
 *  file they began on. What Redo could make again stays, behind them. */
export function steppedBack(d: MapDraft, back: Pick<MapBack, "base" | "seen">): MapDraft {
  const last = d.past?.at(-1);
  if (!last || d.ops.length) return d;
  return putBack(d, last, back);
}

/** `d` once save `over` was stepped back over, whatever `d` holds by now: the change list no longer holds that save,
 *  so its edits are never dropped. They are the tab's own again, on the file they began on, before any edit the tab
 *  took meanwhile (those were made on the saved map, which is the file with the save's edits). The saves kept after
 *  `over` cannot be stepped back over any more, and go. */
export function putBack(d: MapDraft, over: SavedStep, back: Pick<MapBack, "base" | "seen">): MapDraft {
  const { past, joined, ...rest } = d;
  const at = past?.findIndex((s) => s.step === over.step) ?? -1;
  const left = at < 0 ? [] : past!.slice(0, at);
  const marks = [...(over.joined ?? []), ...(joined ?? []).map((i) => i + over.ops.length)];
  return { ...rest, base: back.base, seen: back.seen, ops: [...over.ops, ...d.ops], ...(marks.length ? { joined: marks } : {}), ...(left.length ? { past: left } : {}) };
}

/** `d` without the saves Undo could step back over: the studio no longer keeps them. */
export function withoutPast(d: MapDraft): MapDraft {
  const { past: _, ...rest } = d;
  return rest;
}

/** `d` without the saves `gone` (their steps' numbers): the history memory no longer holds them, so neither they
 *  nor the saves before them can be stepped back over. The same `d` when it has none of them. */
export function withoutSteps(d: MapDraft, gone: readonly number[]): MapDraft {
  const last = d.past?.findLastIndex((s) => gone.includes(s.step)) ?? -1;
  if (last < 0) return d;
  const left = d.past!.slice(last + 1);
  return left.length ? { ...d, past: left } : withoutPast(d);
}

/** Whether a step back was refused because the studio no longer keeps that save (`gone`). */
export const isGone = (e: unknown) => typeof e === "object" && e !== null && (e as { code?: unknown }).code === "gone";

/** In turn: the tab `key` steps back over its last save, by `call`; what `call` answered, or null when there was no
 *  save to step back over. Refused, the tab keeps what it kept; a save the studio no longer holds is forgotten, with
 *  those before it, so Undo says there is nothing more to take back. */
export function backInTurn(key: string, kept: { get: () => MapDraft; set: (d: MapDraft) => void }, call: (step: SavedStep, d: MapDraft) => Promise<MapBack>): Promise<MapBack | null> {
  return inTurn(key, async () => {
    const d = kept.get(), last = d.past?.at(-1);
    if (!last || !canStepBack(d)) return null;
    const back = await call(last, d).catch((e: unknown) => {
      if (isGone(e)) kept.set(withoutPast(kept.get()));
      throw e;
    });
    // The save asked about, not whichever is the tab's last by now: the list has let it go, so its edits come back.
    kept.set(putBack(kept.get(), last, back));
    return back;
  });
}

/** `d` as a step of history that is not Undo or Redo here (the gesture log's, of both halves) leaves it: what Undo took
 *  back stays to be made again. `settled` tells it from a new edit by the list being another one. */
export const keepsRedo = (d: MapDraft): MapDraft => (d.undone ? { ...d, undone: [...d.undone] } : d);

/** `want` as an edit of `before` leaves the tab: any edit but a step of history ends what Redo could make again. */
function settled(before: MapDraft, want: MapDraft): MapDraft {
  if (!want.undone || want.undone !== before.undone || want.ops === before.ops) return want;
  const { undone: _, ...rest } = want;
  return rest;
}

export const NO_DRAFT: MapDraft = { base: null, seen: null, ops: [], list: null };

/** What the tab keeps once the edits a stopped save kept (`left`) are brought back: they are its edits again, on the
 *  file they began on, so one that changed since is asked about as any other. The edits it keeps listed, not applied,
 *  stay listed. Null when the tab has edits of its own: they are never replaced. */
export const broughtBack = (d: MapDraft, left: MapLeft): MapDraft | null =>
  d.ops.length ? null : { ...NO_DRAFT, list: d.list, name: left.title, base: left.base, ops: left.ops, ...(d.refused?.length ? { refused: d.refused } : {}), ...(d.past?.length ? { past: d.past } : {}) };

/** How a tab with edits kept is marked (the Edit view's and the 3D view's). */
export const UNSAVED = "edits that are not saved";

/** How the tab keeping `d` is marked: an edit kept listed but not applied is not saved either. */
export const markOf = (d: MapDraft) => (d.ops.length || d.refused?.length ? UNSAVED : null);

/** How a view names its lists (and name lists) and their columns, by their keys. */
interface MapLabels {
  list: (key: string) => string;
  column: (list: string, key: string) => string;
}

/** The labels of the view `v`; the keys themselves where it has none. */
export const labelsOf = (v: MapEdit | null): MapLabels => ({
  list: (k) => v?.lists.find((l) => l.key === k)?.label ?? v?.names.find((n) => n.key === k)?.label ?? k,
  column: (l, c) => v?.lists.find((x) => x.key === l)?.columns.find((x) => x.key === c)?.label ?? c,
});

/** ` (was "5")` after a value whose edit keeps what it took the place of. */
const before = (was: string | undefined) => (was === undefined ? "" : ` (was "${was}")`);

/** What `op` writes where, in words to type it again from, as the Rust side words a refused edit:
 * `Row 1 of Buildings: X "7.25" (was "5")`. */
export function opWords(op: MapOp, labels: MapLabels = labelsOf(null)): string {
  switch (op.op) {
    case "set": {
      const values = [{ column: op.column, value: op.value }, ...(op.also ?? [])];
      return `Row ${op.row} of ${labels.list(op.list)}: ${values.map((v, k) => `${labels.column(op.list, v.column)} "${v.value}"${before(op.was?.[k])}`).join(", ")}`;
    }
    case "rename":
      return `Name ${op.at} of ${labels.list(op.names)}: renamed "${op.name}"${before(op.was)}`;
    case "add":
      return `${labels.list(op.list)}: "${op.name}" added${op.like === null || op.place ? "" : ` where row ${op.like} is`}`;
    case "delete":
      return `File ${op.at} of ${labels.list(op.list)}: taken out`;
    case "appendRow":
      return `${labels.list(op.list)}: a new row added after the last${op.like === null ? "" : `, like row ${op.like}`}`;
    case "removeRow":
      return `Row ${op.row} of ${labels.list(op.list)}: taken out${op.withServer ? " with its row of the server's map" : ""}`;
    case "replace":
      return `${op.rows.length === 1 ? `Row ${op.rows[0]}` : `${op.rows.length} rows`} of ${labels.list(op.list)}: "${op.from}" replaced by "${op.name}"`;
    case "addBox":
      return `${labels.list(op.list)}: a new box of ${op.names.map((n) => `"${n}"`).join(", ")} added after the last`;
    case "heights":
      return `Heights from ${op.path}`;
    case "water":
      return waterWords(op);
    default:
      return groundWords(op);
  }
}

/** The lists that take a new row after the last and lose their last: the server finds each row by its place. */
export const ROW_LISTS = ["portals", "npcs"] as const;

/** Whether a call was refused because the file changed since the edits began (`conflict`). */
export const isConflict = (e: unknown) => typeof e === "object" && e !== null && (e as { code?: unknown }).code === "conflict";

/** `d` with the base `base` when it has none: an edit made on a view goes with the reading the view shows,
 * so it is never tied to whatever row the file has there by then. */
export const onBase = (d: MapDraft, base: string | null): MapDraft => (d.base ? d : { ...d, base });

/** What the tab keeps once `v` answers `want`: the edits as applied, and every edit refused before or now kept listed. */
export function keptAfter(want: MapDraft, v: MapEdit): MapDraft {
  const refused = [...(want.refused ?? []), ...(v.refused ?? [])];
  const name = want.name ?? v.title; // pinned by the first reading, as `base` is
  return { ...want, base: v.base, ...(name && { name }), seen: v.seen, ops: v.ops, ...(refused.length ? { refused } : {}) };
}

const turns = new Map<string, Promise<unknown>>();

/** Runs `job` once every job asked before it for the tab `key` has ended, one asked by a view of the tab
 * that closed meanwhile too: a tab's edits reach the file one at a time, in the order they were made. */
export function inTurn<T>(key: string, job: () => Promise<T>): Promise<T> {
  const run = (turns.get(key) ?? Promise.resolve()).then(job);
  const ended = run.then(
    () => undefined,
    () => undefined,
  );
  turns.set(key, ended);
  void ended.then(() => turns.get(key) === ended && turns.delete(key));
  return run;
}

/** In turn: `next` of what the tab `key` keeps, applied by `call` and kept once applied. A refused edit leaves what is
 * kept as it was, and its words in the error. An edit refused because the file changed under it (by
 * this tab's own save too) is kept listed in `refused`, with what was typed (in `labels`) and why. */
export function editInTurn(
  key: string,
  kept: { get: () => MapDraft; set: (d: MapDraft) => void },
  next: (d: MapDraft) => MapDraft,
  call: (d: MapDraft) => Promise<MapEdit>,
  labels?: MapLabels,
): Promise<[MapEdit, MapDraft]> {
  return inTurn(key, async () => {
    const before = kept.get();
    const want = settled(before, next(before));
    const v = await call(want).catch((e: unknown) => {
      // A Redo the file refuses is not a typed edit to list: its gesture stays where Redo finds it.
      const added = isConflict(e) && !redone.has(want) ? want.ops.filter((o) => !before.ops.includes(o)) : [];
      const why = (e as { message?: unknown }).message;
      const listed = added.map((op) => ({ op, why: `${opWords(op, labels)}. Not applied: ${typeof why === "string" ? why : String(e)}` }));
      if (listed.length) kept.set({ ...before, refused: [...(before.refused ?? []), ...listed] });
      throw e;
    });
    const now = keptAfter(want, v);
    kept.set(now);
    return [v, now];
  });
}

/** The path of folder `at` below the client's root, its names joined by `\`. */
function below(nodes: FolderNode[], at: number): string {
  const names: string[] = [];
  for (let n: number | null = at; n !== null && nodes[n]?.parent !== null && nodes[n]; n = nodes[n]!.parent) names.unshift(nodes[n]!.name);
  return names.join("\\");
}

/** The folder of `nodes` whose path below the client's root is `path` (any case), as `OriginalAssetPath` joins it. */
export function folderOf(nodes: FolderNode[], path: string): number | null {
  const want = path.toLowerCase();
  const at = nodes.findIndex((_, i) => below(nodes, i).toLowerCase() === want);
  return at < 0 ? null : at;
}

/** Folder `at` and every folder below it, each with its path below `at` (`""` for `at`): a name may hold folders. */
export function foldersUnder(nodes: FolderNode[], at: number): { index: number; path: string }[] {
  const out = [{ index: at, path: "" }];
  for (let i = 0; i < out.length; i++)
    nodes.forEach((n, k) => n.parent === out[i]!.index && out.push({ index: k, path: out[i]!.path ? `${out[i]!.path}\\${n.name}` : n.name }));
  return out;
}

/** The entry `folder\name` names: its folder (with any folders the name holds), then its file, any case. */
export async function entryNamed(
  load: { tree: () => Promise<FolderNode[]>; folder: (folder: number) => Promise<ClientRow[]> },
  folder: string,
  name: string,
): Promise<ClientRow | null> {
  const full = `${folder}\\${name}`.replace(/\//g, "\\");
  const cut = full.lastIndexOf("\\");
  const at = folderOf(await load.tree(), full.slice(0, cut));
  if (at === null) return null;
  const file = full.slice(cut + 1).toLowerCase();
  return (await load.folder(at)).find((r) => r.name.toLowerCase() === file) ?? null;
}
