// The Content Browser's replace: the edits that make rows of the open map name another file of their kind, and the
// same edits drawn over the page's document as the backend writes them (world_write/replaced.rs), so the picture and
// the list show the new file at once. A row is replaced by the file's *name*: the backend looks it up in this map's
// own names and adds it after the last when the map does not hold it, so no index of another map is ever taken for
// this one's. Pure.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import { objectFileRow, objectShownRow, type WorldDoc } from "../../world/mapModel.ts";
import { fileNames } from "./browse.ts";
import type { Kind } from "./library";

type Replace = Extract<MapOp, { op: "replace" }>;
type Rows = Pick<WorldDoc, "placements" | "objects" | "skippedObjects" | "effects">;
type Sounds = Pick<WorldDoc, "musicAssets" | "musicZones" | "soundAssets" | "sounds">;

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
/** The index of `name` in `names` (any case), and the names with it after the last when they do not hold it. */
function named(names: readonly string[], name: string): [number, string[]] {
  const found = names.findIndex((n) => same(n, name));
  return found >= 0 ? [found, names as string[]] : [names.length, [...names, name]];
}

/** The edits that make rows `rows` of `kind`'s list (as the page numbers them) name `name`: one for each file they
 *  name now, as each says what its rows name. `same`: the rows that name it already, which no edit touches. */
export function replaceOps(doc: WorldDoc, kind: Kind, rows: readonly number[], name: string): { ops: Replace[]; rows: number; same: number } {
  const names = fileNames(doc, kind), by = new Map<string, { from: string; rows: number[] }>();
  let alike = 0;
  for (const row of [...new Set(rows)].sort((a, b) => a - b)) {
    const from = names[row];
    if (from === undefined) continue;
    if (same(from, name)) {
      alike++;
      continue;
    }
    const group = by.get(from.toLowerCase());
    // An object's row in the file is past the rows the client passes over.
    const at = kind.list === "objects" ? objectFileRow(doc, row) : row;
    if (group) group.rows.push(at);
    else by.set(from.toLowerCase(), { from, rows: [at] });
  }
  const ops = [...by.values()].map((g): Replace => ({ op: "replace", list: kind.list, rows: g.rows, from: g.from, name }));
  return { ops, rows: ops.reduce((n, o) => n + o.rows.length, 0), same: alike };
}

/** `ops` after the edits of draft `d`, on the reading `read` when it has none yet: one step of the tab's edits, so the
 *  edits after the first are joined to it (`MapDraft.joined`) and one Undo takes them all back. */
export const withOps = (read: string, ops: readonly MapOp[]) => <D extends { base: string | null; ops: MapOp[]; joined?: number[] }>(d: D): D => {
  const first = d.ops.length, more = ops.slice(1).map((_, i) => first + 1 + i);
  return { ...d, base: d.base ?? read, ops: [...d.ops, ...ops], ...(more.length ? { joined: [...(d.joined ?? []), ...more] } : {}) };
};

/** Rows `rows` of `all` with `put` on each, when every one of them is there and `names` it as `from`; else null: the
 *  backend refuses the whole edit then, and nothing is drawn. */
function each<T>(all: readonly T[], rows: readonly number[], is: (row: T) => boolean, put: (row: T) => T): T[] | null {
  if (rows.length === 0 || rows.some((r) => !all[r] || !is(all[r]!))) return null;
  const at = new Set(rows);
  return all.map((row, i) => (at.has(i) ? put(row) : row));
}

/** `doc` with the placements, objects or effects of `op` naming their new file (move3d `withMoves` draws them); `doc`
 *  itself for any other edit, or one the backend would refuse. */
export function withReplaced<D extends Rows>(doc: D, op: MapOp): D {
  if (op.op !== "replace") return doc;
  const { list, rows, from, name } = op;
  const k = /^place([0-6])$/.exec(list)?.[1];
  if (k !== undefined) {
    const at = Number(k), was = doc.placements[at];
    if (!was || !name) return doc;
    const [index, names] = named(was.names, name);
    // As the backend reads it (replaced.rs): a row names `from` when the name its number stands for is `from`.
    const next = each(was.rows, rows, (r) => was.names[r.index] !== undefined && same(was.names[r.index]!, from), (r) => ({ ...r, index }));
    return next ? { ...doc, placements: doc.placements.map((p, i) => (i === at ? { names, rows: next } : p)) } : doc;
  }
  if (list === "objects") {
    const shown = rows.map((r) => objectShownRow(doc, r));
    if (!name || shown.some((r) => r === null)) return doc;
    // The name as the map spells it, when it holds one.
    const spelt = doc.objects.find((o) => same(o.model, name))?.model ?? name;
    const next = each(doc.objects, shown as number[], (o) => same(o.model, from), (o) => ({ ...o, model: spelt }));
    return next ? { ...doc, objects: next } : doc;
  }
  if (list === "effects") {
    const was = Number(from), sequence = Number(name);
    if (!/^\d+$/.test(from.trim()) || !/^\d+$/.test(name.trim()) || sequence > 0x7fffffff) return doc;
    const next = each(doc.effects, rows, (e) => e.sequence === was, (e) => ({ ...e, sequence }));
    return next ? { ...doc, effects: next } : doc;
  }
  return doc;
}

/** `doc` with the music zones or sounds of `op` naming their new file (`atmosphereOf` draws them); `doc` itself for
 *  any other edit, or one the backend would refuse. */
export function withReplacedSound<D extends Sounds>(doc: D, op: MapOp): D {
  if (op.op !== "replace") return doc;
  const { list, rows, from, name } = op;
  if (list === "music" && name) {
    const [asset, musicAssets] = named(doc.musicAssets, name);
    const next = each(doc.musicZones, rows, (z) => doc.musicAssets[z.asset] !== undefined && same(doc.musicAssets[z.asset]!, from), (z) => ({ ...z, asset }));
    return next ? { ...doc, musicAssets, musicZones: next } : doc;
  }
  if (list === "sounds" && name) {
    const [asset, soundAssets] = named(doc.soundAssets, name);
    const next = each(doc.sounds, rows, (s) => doc.soundAssets[s.asset] !== undefined && same(doc.soundAssets[s.asset]!, from), (s) => ({ ...s, asset }));
    return next ? { ...doc, soundAssets, sounds: next } : doc;
  }
  return doc;
}
