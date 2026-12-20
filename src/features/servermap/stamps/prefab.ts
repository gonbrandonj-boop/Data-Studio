// Prefabs: what a stamp is (a village, a camp, a forest cluster), what it needs of the client (the model and sound
// files its rows name, the monsters and NPCs its server rows name), whether the open client has those files, and the
// groups of placements standing together on a map, each one a stamp waiting to be saved. Pure.

import { KINDS } from "../library/library.ts";
import type { Body } from "./stampRows.ts";

/** What a stamp can be said to be. A kind of the user's own is kept as typed. */
export const PREFAB_KINDS = ["Village", "Castle", "Camp", "Forest cluster", "Dungeon room", "Marketplace", "Defensive wall"] as const;

/** One file a stamp's rows name: the kind of the library it is of (library.ts KINDS), the file as the rows spell it
 *  (below the kind's folder), and how many of the rows name it. */
export interface Need { kind: string; label: string; folder: string | null; name: string; rows: number }
/** What a stamp needs: the client's files, the effect sequences (a map's own list), and the server's monsters and NPCs
 *  by their numbers. */
export interface Needs { files: Need[]; sequences: number[]; monsters: number[]; npcs: string[] }

const kindOfRow = (layer: string, list: number) => (layer === "place" ? KINDS.find((k) => k.list === `place${list}`) : layer === "objects" || layer === "sounds" ? KINDS.find((k) => k.id === layer) : undefined);
const whole = (s: string | undefined) => (s !== undefined && /^\d+$/.test(s.trim()) ? Number(s) : null);

/** What `body` needs, each file once (any case), in the order of the library's kinds and then by name. */
export function needsOf(body: Body): Needs {
  const files = new Map<string, Need>(), sequences = new Set<number>(), monsters = new Set<number>(), npcs = new Set<string>();
  for (const r of body.client) {
    if (r.layer === "effects") {
      const n = whole(r.name);
      if (n !== null) sequences.add(n);
      continue;
    }
    const kind = kindOfRow(r.layer, r.list);
    if (!kind || !r.name) continue;
    const key = `${kind.id}|${r.name.toLowerCase()}`, was = files.get(key);
    if (was) was.rows++;
    else files.set(key, { kind: kind.id, label: kind.label, folder: kind.folder, name: r.name, rows: 1 });
  }
  for (const r of body.server) {
    if (r.list === "monster_areas") for (const m of r.nested?.rows ?? []) {
      const id = whole(m.mob_id);
      if (id !== null) monsters.add(id);
    }
    if (r.list === "npcs" && whole(r.fields.type) !== null && whole(r.fields.id) !== null) npcs.add(`${Number(r.fields.type)}:${Number(r.fields.id)}`);
  }
  const order = (n: Need) => KINDS.findIndex((k) => k.id === n.kind);
  return {
    files: [...files.values()].sort((a, b) => order(a) - order(b) || a.name.toLowerCase().localeCompare(b.name.toLowerCase())),
    sequences: [...sequences].sort((a, b) => a - b),
    monsters: [...monsters].sort((a, b) => a - b),
    npcs: [...npcs].sort(),
  };
}

/** The files of `needs` the client does not have. `has`: each kind's files below its folder, in lower case; a kind it
 *  does not hold was not read, and its files are not counted missing (`unread` says how many those are). */
export function checked(needs: Needs, has: ReadonlyMap<string, ReadonlySet<string>>): { missing: Need[]; unread: number } {
  const missing: Need[] = [];
  let unread = 0;
  for (const n of needs.files) {
    const files = has.get(n.kind);
    if (!files) unread++;
    else if (!files.has(n.name.toLowerCase())) missing.push(n);
  }
  return { missing, unread };
}

/** One of each kind of the library, in words: the labels are of many. */
const ONE: Readonly<Record<string, string>> = { buildings: "building", shapes: "shape", trees: "tree", grass: "grass", vani3: "moving model", vani0: "moving model", dungeon: "dungeon piece", objects: "object", music: "music file", sounds: "sound" };
const MANY: Readonly<Record<string, string>> = { buildings: "buildings", shapes: "shapes", trees: "trees", grass: "grass", vani3: "moving models", vani0: "moving models", dungeon: "dungeon pieces", objects: "objects", music: "music files", sounds: "sounds" };
const ofKind = (k: number, kind: string) => `${k} ${(k === 1 ? ONE : MANY)[kind] ?? kind}`;

/** What a stamp needs, in a line: "14 files of the client (9 buildings, 5 shapes), 2 monsters, 1 NPC". */
export function needsWords(n: Needs): string {
  const by = new Map<string, number>();
  for (const f of n.files) by.set(f.kind, (by.get(f.kind) ?? 0) + 1);
  const count = (k: number, one: string, many = `${one}s`) => `${k} ${k === 1 ? one : many}`;
  const parts = [
    n.files.length ? `${count(n.files.length, "file")} of the client (${[...by].map(([kind, k]) => ofKind(k, kind)).join(", ")})` : "",
    n.sequences.length ? count(n.sequences.length, "effect sequence") : "",
    n.monsters.length ? count(n.monsters.length, "monster") : "",
    n.npcs.length ? count(n.npcs.length, "NPC") : "",
  ].filter(Boolean);
  return parts.length ? parts.join(", ") : "nothing of the client: its rows name no file";
}

/** What the check found, in a line. */
export function checkedWords(n: Needs, c: { missing: Need[]; unread: number }): string {
  if (!n.files.length) return "";
  const names = c.missing.slice(0, 4).map((m) => m.name).join(", "), more = c.missing.length > 4 ? ` and ${c.missing.length - 4} more` : "";
  if (c.missing.length) return `${c.missing.length} of its ${n.files.length} files ${c.missing.length === 1 ? "is" : "are"} not in this client: ${names}${more}. Put down, those rows draw nothing.`;
  return c.unread ? `${n.files.length - c.unread} of its ${n.files.length} files are in this client; the others' folders were not read.` : `All ${n.files.length} of its files are in this client.`;
}

// ---- groups of placements standing together ----

/** A placed row of the client's map: its layer and row as the page chooses it, its place, and the library's kind. */
export interface Thing { layer: string; row: number; x: number; z: number; kind: string }
/** Things standing together: its middle, how far its furthest thing is from it, how many of each kind, and what it
 *  looks like. */
export interface Group { things: Thing[]; x: number; z: number; radius: number; counts: Record<string, number>; guess: (typeof PREFAB_KINDS)[number] }

/** The most things grouped at once: a field of grass is not walked. */
export const MOST_THINGS = 20000;

/** The groups among `things`: two things belong together when they stand within `reach` of each other, or of a thing
 *  that does (so a street of houses is one group). Only groups of `least` things or more, the largest first; `most`
 *  things at most in one (a larger one is the whole map's scatter, not a piece of it). */
export function groupsOf(things: readonly Thing[], reach: number, least: number, most = 400): Group[] {
  const all = things.slice(0, MOST_THINGS), parent = all.map((_, i) => i), size = Math.max(reach, 0.01);
  const find = (i: number): number => {
    while (parent[i] !== i) i = parent[i] = parent[parent[i]!]!;
    return i;
  };
  const cells = new Map<string, number[]>(), key = (x: number, z: number) => `${Math.floor(x / size)},${Math.floor(z / size)}`;
  all.forEach((t, i) => {
    const cx = Math.floor(t.x / size), cz = Math.floor(t.z / size);
    for (let dx = -1; dx <= 1; dx++)
      for (let dz = -1; dz <= 1; dz++)
        for (const j of cells.get(`${cx + dx},${cz + dz}`) ?? []) if (Math.hypot(all[j]!.x - t.x, all[j]!.z - t.z) <= reach) parent[find(i)] = find(j);
    const k = key(t.x, t.z);
    cells.set(k, [...(cells.get(k) ?? []), i]);
  });
  const by = new Map<number, Thing[]>();
  all.forEach((t, i) => by.set(find(i), [...(by.get(find(i)) ?? []), t]));
  const out: Group[] = [];
  for (const list of by.values()) {
    if (list.length < least || list.length > most) continue;
    const x = list.reduce((n, t) => n + t.x, 0) / list.length, z = list.reduce((n, t) => n + t.z, 0) / list.length;
    const counts: Record<string, number> = {};
    for (const t of list) counts[t.kind] = (counts[t.kind] ?? 0) + 1;
    out.push({ things: list, x, z, radius: Math.max(...list.map((t) => Math.hypot(t.x - x, t.z - z))), counts, guess: guessOf(counts) });
  }
  return out.sort((a, b) => b.things.length - a.things.length || a.x - b.x || a.z - b.z);
}

/** What a group looks like by what it is made of: mostly trees and grass, a forest cluster; dungeon pieces, a dungeon
 *  room; six buildings or more, a village; else a camp. A guess to begin with: the kind is the user's to say. */
export function guessOf(counts: Readonly<Record<string, number>>): (typeof PREFAB_KINDS)[number] {
  const n = (k: string) => counts[k] ?? 0, all = Object.values(counts).reduce((a, b) => a + b, 0);
  if (n("dungeon") * 2 > all) return "Dungeon room";
  if ((n("trees") + n("grass")) * 2 > all) return "Forest cluster";
  return n("buildings") >= 6 ? "Village" : "Camp";
}

/** A group in a line: "Village? 14 rows (9 buildings, 5 shapes), 120 across, at 512, 840". */
export function groupWords(g: Group): string {
  const parts = KINDS.filter((k) => g.counts[k.id]).map((k) => ofKind(g.counts[k.id]!, k.id));
  return `${g.guess}? ${g.things.length} rows (${parts.join(", ")}), ${Math.round(g.radius * 2)} across, at ${Math.round(g.x)}, ${Math.round(g.z)}`;
}
