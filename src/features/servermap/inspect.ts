// The Details panel's Materials and References of what is chosen on a map's 3D page, as pure rules: the file a client
// row names, how many rows of the map name the same one, how its textures are to be read (InspectSections asks the
// client), which of them the client has, and what a server row refers to in the view the page holds. Nothing is made
// up here: a value is the map's own list's, the client's file's or the server map's view's, or it is not said.
// Pure: no imports but types and the library's kinds, so the tests run it.

import type { RefView, ServerMapView } from "../../lib/api";
import type { ArtUse } from "../../lib/legacy/libraryApi";
import type { MapSel, WorldDoc } from "../world/mapModel.ts";
import { KINDS, mapsWords } from "./library/library.ts";
import type { Kind } from "./shapes.ts";

/** A layer's rows by what each names: `name` as the map holds it, `key` the same for two rows of one file. null: the
 *  row names nothing (a number outside its list's names, an empty name). */
interface Named { rows: number; name: (row: number) => string | null; key: (row: number) => string | null }

function byIndex(names: readonly string[], rows: number, pick: (row: number) => number): Named {
  // Lower case once, and only when rows are compared: a field places one grass file hundreds of thousands of times.
  let lower: string[] | undefined;
  return { rows, name: (r) => names[pick(r)] || null, key: (r) => (lower ??= names.map((n) => n.toLowerCase()))[pick(r)] || null };
}
const said = (rows: number, name: (row: number) => string): Named => ({ rows, name, key: name });

/** What each layer's rows name, worked out once for a document: the list asks it of every row it draws, and of every
 *  row of the map when it is filtered by missing files. A document is never changed in place (an edit makes another). */
const NAMED = new WeakMap<WorldDoc, Map<string, Named | null>>();
function named(doc: WorldDoc, layer: string): Named | null {
  let of = NAMED.get(doc);
  if (!of) NAMED.set(doc, (of = new Map()));
  let n = of.get(layer);
  if (n === undefined) of.set(layer, (n = namedAnew(doc, layer)));
  return n;
}

function namedAnew(doc: WorldDoc, layer: string): Named | null {
  if (layer.startsWith("pl:")) {
    const list = doc.placements[Number(layer.slice(3))];
    return list ? byIndex(list.names, list.rows.length, (r) => list.rows[r]!.index) : null;
  }
  switch (layer) {
    case "objects": return byIndex(doc.objects.map((o) => o.model), doc.objects.length, (r) => r);
    // A MANI row moves a building of list 0 (mapModel `describe`).
    case "mani": return byIndex(doc.placements[0]?.names ?? [], doc.maniRows.length, (r) => doc.maniRows[r]!.building);
    case "music": return byIndex(doc.musicAssets, doc.musicZones.length, (r) => doc.musicZones[r]!.asset);
    case "sounds": return byIndex(doc.soundAssets, doc.sounds.length, (r) => doc.sounds[r]!.asset);
    case "effects": return said(doc.effects.length, (r) => String(doc.effects[r]!.sequence));
    // As the server map's view says an NPC without a name (server_maps/view.rs).
    case "npcs": return said(doc.npcs.length, (r) => `type ${doc.npcs[r]!.type}, id ${doc.npcs[r]!.id}`);
    default: return null;
  }
}
const at = (n: Named | null, row: number, of: "name" | "key"): string | null => (n && Number.isInteger(row) && row >= 0 && row < n.rows ? n[of](row) : null);

/** The file a client row names. `use`: where the library counts the maps that name it (`ArtUse.lists`: its list, its
 *  name there); null where no count is kept. */
export type PlaceFile =
  /** `path`: the model's in the client, under its list's folder as the map draws it (clientModels.ts). */
  | { kind: "model"; path: string; use: { list: string; name: string } }
  /** `path`: the name as the map's list holds it. Its folder is the client's sound loader's to say (atmosphere.ts `pathsOf`). */
  | { kind: "audio"; path: string; use: { list: string; name: string } }
  /** `path`: the map's own effect file; the row plays its sequence `sequence`. */
  | { kind: "effect"; path: string; sequence: number; use: null };

export function fileOf(doc: WorldDoc, sel: MapSel): PlaceFile | null {
  const name = at(named(doc, sel.layer), sel.row, "name");
  if (name === null) return null;
  if (sel.layer === "effects") return doc.effectFile ? { kind: "effect", path: `Effect\\${doc.effectFile}`, sequence: Number(name), use: null } : null;
  const kind = KINDS.find((k) => k.layer === (sel.layer === "mani" ? "pl:0" : sel.layer));
  if (!kind?.folder) return null;
  const use = { list: kind.list, name: name.toLowerCase() };
  return kind.source === "audio" ? { kind: "audio", path: name, use } : { kind: "model", path: `${kind.folder}\\${name.replace(/\//g, "\\")}`, use };
}

/** How many rows of `sel`'s layer name what it names (the same file, effect sequence or NPC), itself among them; 0
 *  when it names nothing. */
export function rowsLike(doc: WorldDoc, sel: MapSel): number {
  const n = named(doc, sel.layer), key = at(n, sel.row, "key");
  if (!n || key === null) return 0;
  let count = 0;
  for (let r = 0; r < n.rows; r++) if (n.key(r) === key) count++;
  return count;
}

// ---- the files a map names, and the ones the client does not have -----------------------------------------------------

/** The layer whose list of names a layer's rows name by number: a MANI row moves a building of list 0. */
const namesLayer = (layer: string) => (layer === "mani" ? "pl:0" : layer);

/** Every file the rows of a client's map can name, once each: the layer whose names hold it, its name in lower case,
 *  and the paths the client may have it at, in the order looked in. `audio`: the paths of a music (true) or a sound
 *  name (atmosphere.ts `pathsOf`). An effect row names a sequence of the map's one effect file: its name is "". */
export function filesNamed(doc: WorldDoc, audio: (name: string, music: boolean) => string[]): { layer: string; name: string; paths: string[] }[] {
  const out: { layer: string; name: string; paths: string[] }[] = [], seen = new Set<string>();
  const add = (layer: string, name: string, paths: string[]) => {
    const key = `${layer}|${name.toLowerCase()}`;
    if (name && !seen.has(key)) (seen.add(key), out.push({ layer, name: name.toLowerCase(), paths }));
  };
  for (const kind of KINDS) {
    if (!kind.folder) continue;
    const names = kind.layer.startsWith("pl:") ? (doc.placements[Number(kind.layer.slice(3))]?.names ?? []) : kind.layer === "objects" ? doc.objects.map((o) => o.model) : kind.layer === "music" ? doc.musicAssets : kind.layer === "sounds" ? doc.soundAssets : [];
    for (const name of names) add(kind.layer, name, kind.source === "audio" ? audio(name, kind.layer === "music") : [`${kind.folder}\\${name.replace(/\//g, "\\")}`]);
  }
  if (doc.effectFile) out.push({ layer: "effects", name: "", paths: [`Effect\\${doc.effectFile}`] });
  return out;
}

/** The word a missing file is known by (`filesNamed`'s layer and name). */
export const fileWord = (layer: string, name: string) => `${layer}|${name}`;

/** Row `row` of `layer` names a file the client does not have (`missing`: `fileWord`s), or, for a placed model, no
 *  file at all (a number outside its list's names). A row that names no file by its kind is not missing one. */
export function fileMissing(doc: WorldDoc, layer: string, row: number, missing: ReadonlySet<string>): boolean {
  // An effect row is a sequence of the map's one effect file: with none named it has no file to be a sequence of.
  if (layer === "effects") return !doc.effectFile || missing.has(fileWord("effects", ""));
  const n = named(doc, layer);
  if (!n || layer === "npcs" || !Number.isInteger(row) || row < 0 || row >= n.rows) return false;
  const key = n.key(row);
  return key === null ? layer.startsWith("pl:") || layer === "mani" : missing.has(fileWord(namesLayer(layer), key));
}

/** The number a row names its file by, in which list of names, and how many names that list has; null for a row that
 *  holds its file's name itself or names none. An effect row's number is a sequence of the map's effect file. */
export function assetIndex(doc: WorldDoc, sel: MapSel): { index: number; of: number | null; what: "name" | "sequence" } | null {
  const r = sel.row;
  if (sel.layer.startsWith("pl:")) {
    const list = doc.placements[Number(sel.layer.slice(3))], row = list?.rows[r];
    return list && row ? { index: row.index, of: list.names.length, what: "name" } : null;
  }
  const mani = sel.layer === "mani" ? doc.maniRows[r] : undefined, music = sel.layer === "music" ? doc.musicZones[r] : undefined;
  const sound = sel.layer === "sounds" ? doc.sounds[r] : undefined, effect = sel.layer === "effects" ? doc.effects[r] : undefined;
  if (mani) return { index: mani.building, of: doc.placements[0]?.names.length ?? 0, what: "name" };
  if (music) return { index: music.asset, of: doc.musicAssets.length, what: "name" };
  if (sound) return { index: sound.asset, of: doc.soundAssets.length, what: "name" };
  return effect ? { index: effect.sequence, of: null, what: "sequence" } : null;
}

/** What is known of the client's files (useMissingFiles). */
export interface FilesKnown { missing: ReadonlySet<string>; known: boolean; problem: string | null }

/** The Details panel's lines on the file a client row names: its path in the client, the number it is named by, and
 *  whether the client has it. `lacks`: the row names a file that is not there, or none where it must name one. Empty
 *  for a row that names no file by its kind (a portal, a named box, an NPC). */
export function assetLines(doc: WorldDoc, sel: MapSel, files: FilesKnown, audio: (name: string, music: boolean) => string[]): { lines: [string, string][]; lacks: boolean } {
  const file = fileOf(doc, sel), index = assetIndex(doc, sel), lines: [string, string][] = [];
  if (!file && !index) return { lines, lacks: false };
  if (file?.kind === "model") lines.push(["Asset path", file.path]);
  if (file?.kind === "audio") lines.push(["Asset path", audio(file.path, sel.layer === "music").join("  or  ")]);
  if (file?.kind === "effect") lines.push(["Asset path", file.path]);
  if (index) lines.push([index.what === "sequence" ? "Sequence" : "Asset index", index.of === null ? String(index.index) : `${index.index} (the list has ${index.of.toLocaleString("en-US")} name${index.of === 1 ? "" : "s"})`]);
  const unnamed = !file && sel.layer !== "effects", lacks = fileMissing(doc, sel.layer, sel.row, files.missing);
  // No music (a number past the names) is a zone's own choice, not a file that is not there.
  if (unnamed && !lacks) return { lines, lacks: false };
  lines.push([
    "Asset file",
    unnamed ? "none: its number is outside the list's names"
    : !file ? "none: the map names no effect file"
    : files.problem ? `not asked: ${files.problem}`
    : !files.known ? "asking the client…"
    : lacks ? "NOT in the client"
    : "in the client",
  ]);
  return { lines, lacks };
}

// ---- materials --------------------------------------------------------------------------------------------------------

/** How a row's textures are read from the client, or why it has none (`read` null). */
export type MaterialPlan =
  | { read: "model"; path: string }
  | { read: "effect"; path: string; sequence: number }
  | { read: "npc"; type: number; id: number }
  | { read: null; why: string };

export function materialPlan(doc: WorldDoc, sel: MapSel): MaterialPlan {
  const file = fileOf(doc, sel);
  if (file?.kind === "model") return { read: "model", path: file.path };
  if (file?.kind === "effect") return { read: "effect", path: file.path, sequence: file.sequence };
  if (file?.kind === "audio" || sel.layer === "music" || sel.layer === "sounds" || sel.layer === "soundZones") return { read: null, why: "Music and sounds have no textures." };
  const npc = sel.layer === "npcs" ? doc.npcs[sel.row] : undefined;
  if (npc) return { read: "npc", type: npc.type, id: npc.id };
  if (sel.layer === "effects" && doc.effects[sel.row]) return { read: null, why: "The map names no effect file, so this effect's textures cannot be read." };
  return { read: null, why: "This row names no model: no texture is drawn for it." };
}

/** One texture file a model or effect draws with. `path`: what the client is asked for (null: the studio could not
 *  spell one, `why`); `found`: the client has it. */
export interface Material { name: string; path: string | null; found: boolean; why: string | null }

/** One row for each texture file of an opened model or effect (`ModelInfo.textures`), in the file's order; `slots`:
 *  only these of them (an effect sequence's). A file named twice is one row. */
export function materialsOf(textures: readonly RefView[], slots?: readonly number[]): Material[] {
  const out = new Map<string, Material>();
  for (const t of slots ? slots.flatMap((i) => textures[i] ?? []) : textures) {
    const key = (t.path ?? t.name).toLowerCase();
    if (!out.has(key)) out.set(key, { name: t.name, path: t.path, found: t.resolved !== null, why: t.problem });
  }
  return [...out.values()];
}

/** The textures (their numbers in the effect file's list) the emitters of sequence `sequence` step through, once each,
 *  as legacy_art_textures.rs gathers them; null when the file has no such sequence. `effect`: an opened .EFT's
 *  summary (`ModelInfo.effect`: eft.rs `EftSummary`). */
export function sequenceSlots(effect: Record<string, unknown> | null, sequence: number): number[] | null {
  const records = (effect?.records ?? []) as { textureFrames?: (number | null)[] }[];
  const entries = ((effect?.sequences ?? []) as { entries?: { effectId: number }[] }[])[sequence]?.entries;
  if (!entries) return null;
  const out: number[] = [];
  for (const e of entries) for (const t of records[e.effectId]?.textureFrames ?? []) if (t !== null && !out.includes(t)) out.push(t);
  return out;
}

// ---- references -------------------------------------------------------------------------------------------------------

/** One flat row of a section; `title`: its tooltip. */
export interface Line { label: string; value: string; title?: string }

/** How many of the client's maps name `file`, as the library counts them; null where none is kept. */
export const mapsUsing = (file: PlaceFile | null, use: Pick<ArtUse, "lists">): number | null => (file?.use ? (use.lists[file.use.list]?.[file.use.name] ?? 0) : null);

const rowsWords = (n: number) => (n === 1 ? "this row only" : `${n.toLocaleString("en-US")} rows`);

/** What a client row refers to: its file, the rows of this map that name the same one, and the client's maps that do.
 *  `use`: the library's counts, or the words said while there are none (still counted, or why not). `all`: "Choose all
 *  like this" (tools/picked.ts `likeThis`) chooses just those rows: the others of a placed model or an object. */
export function placeRefs(doc: WorldDoc, sel: MapSel, use: Pick<ArtUse, "lists" | "maps" | "unread"> | string): { lines: Line[]; all: boolean } {
  const file = fileOf(doc, sel), like = rowsLike(doc, sel), lines: Line[] = [];
  if (file?.kind === "model") lines.push({ label: "File", value: file.path });
  if (file?.kind === "audio") lines.push({ label: "Name", value: file.path, title: `${file.path}, as the map's list names it` });
  if (file?.kind === "effect") lines.push({ label: "File", value: `${file.path}, sequence ${file.sequence}` });
  if (!file && sel.layer === "npcs" && like > 0) lines.push({ label: "NPC", value: at(named(doc, "npcs"), sel.row, "name")! });
  if (like > 0) lines.push({ label: "On this map", value: rowsWords(like), title: "The rows of its kind on this map that name the same" });
  if (file?.use === null) lines.push({ label: "In the client", value: "not counted", title: "A sequence is a number in this map's own effect file: other maps' files are not compared" });
  else if (file && typeof use === "string") lines.push({ label: "In the client", value: use });
  else if (file && typeof use !== "string")
    lines.push({ label: "In the client", value: mapsWords(mapsUsing(file, use))!, title: `Counted over the client's ${use.maps.toLocaleString("en-US")} maps${use.unread.length ? `; ${use.unread.length} more could not be read` : ""}` });
  return { lines, all: like > 1 && (sel.layer.startsWith("pl:") || sel.layer === "objects") };
}

/** What a server row refers to, from the view the page holds: an NPC's type and id with its name, an area's monsters
 *  with the areas of this map that hold each, where a portal leads. Empty for a row that refers to nothing there. */
export function rowRefs(view: ServerMapView, list: Kind, row: number): Line[] {
  if (list === "npcs") {
    const n = view.npcs[row];
    if (!n) return [];
    const number = `type ${n.kind}, id ${n.id}`, same = view.npcs.filter((o) => o.kind === n.kind && o.id === n.id).length;
    // Without a name the view's text is the numbers again (server_maps/view.rs).
    const name = n.text !== number ? n.text : view.namesFailed ? `not read: ${view.namesFailed}` : view.namesLate ? "still being read" : "none known";
    return [{ label: "NPC", value: number }, { label: "Name", value: name }, { label: "On this map", value: rowsWords(same), title: "The NPC rows of this map with this type and id" }];
  }
  if (list === "monster_areas") {
    const a = view.areas[row];
    if (!a) return [];
    const here = new Map<number, number>();
    for (const [count, id] of a.monsters) here.set(id, (here.get(id) ?? 0) + count);
    const areasWith = (id: number) => view.areas.filter((o) => o.monsters.some(([, i]) => i === id)).length;
    return [{ label: "Monsters", value: a.text }, ...[...here].map(([id, count]) => ({ label: `Monster ${id}`, value: `${count} here, in ${areasWith(id)} of ${view.areas.length} areas`, title: `The monster areas of this map that hold monster ${id}` }))];
  }
  if (list === "portals") {
    const p = view.portals[row];
    return p ? [{ label: "Leads", value: p.text }] : [];
  }
  return [];
}
