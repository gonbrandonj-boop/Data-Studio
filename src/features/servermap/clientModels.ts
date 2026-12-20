// Where an old client's placed models stand and what the studio view says of them. Pure: no imports but types, so the
// tests run it.

import type { WorldDoc } from "../world/mapModel";

/** Every slot's texture is stretched to this side, so that all fit in one texture array. */
export const SIDE = 256;
/** The slots the shader knows; a cell of a higher one is drawn grey. */
export const SLOTS = 32;

/** `rgba` (`w` x `h`) at SIDE x SIDE, the nearest texel each. */
export function stretched(rgba: Uint8Array, w: number, h: number): Uint8Array {
  const out = new Uint8Array(SIDE * SIDE * 4);
  for (let y = 0; y < SIDE; y++)
    for (let x = 0; x < SIDE; x++) {
      const from = (Math.floor((y * h) / SIDE) * w + Math.floor((x * w) / SIDE)) * 4, to = (y * SIDE + x) * 4;
      out[to] = rgba[from]!;
      out[to + 1] = rgba[from + 1]!;
      out[to + 2] = rgba[from + 2]!;
      out[to + 3] = 255;
    }
  return out;
}

/** The folder of each placement list (`PLACEMENT_LISTS`), and the group its models go in. Lists 4 and 5 share files. */
const LISTS = [
  { folder: "Entity\\Building", group: "building" },
  { folder: "Entity\\Shape", group: "shape" },
  { folder: "Entity\\Tree", group: "tree" },
  { folder: "Entity\\Grass", group: "grass" },
  { folder: "Entity\\VAni", group: "vani" },
  { folder: "Entity\\VAni", group: "vani" },
  { folder: "World\\Dungeon", group: "dungeon" },
] as const;
/** At most this much grass is drawn of one list; of a longer one every n-th row is kept. It is the most placements
 *  the studio writes into a map in all its lists together (studio-art `MAX_PLACES`), so the grass of a map the studio
 *  made or kept is drawn whole, as the game draws it: what is not in a view is left out of that view (livePlaces
 *  `cull`), and how far grass is drawn is the page's choice (Build > Performance). Only a list longer than any such
 *  map's is thinned. Until the views were culled this was 20,000, and map 1's 43,094 rows drew every third. */
export const GRASS_MOST = 100_000;
type V3 = { x: number; y: number; z: number };

/** three.js's matrix (column after column) of a placed model: the game's basis (forward f, right normalize(up x f), up
 *  f x right) with z negated. null when it gives no direction: the game draws none there either. */
export function placed(p: { position: V3; forward: V3; up: V3 }): number[] | null {
  const unit = (v: number[]) => {
    const l = Math.hypot(v[0]!, v[1]!, v[2]!);
    return l >= 1e-6 ? v.map((x) => x / l) : null; // NaN is not
  };
  const cross = (a: number[], b: number[]) => [a[1]! * b[2]! - a[2]! * b[1]!, a[2]! * b[0]! - a[0]! * b[2]!, a[0]! * b[1]! - a[1]! * b[0]!];
  const f = unit([p.forward.x, p.forward.y, p.forward.z]), up = [p.up.x, p.up.y, p.up.z], o = [p.position.x, p.position.y, p.position.z];
  const r = f && unit(cross(up, f));
  if (!f || !r || !o.every(Number.isFinite)) return null;
  const u = cross(f, r);
  return [r[0]!, r[1]!, -r[2]!, 0, u[0]!, u[1]!, -u[2]!, 0, -f[0]!, -f[1]!, f[2]!, 0, o[0]!, o[1]!, -o[2]!, 1];
}

/** A monster or NPC standing at the game's `at`, looking along (sin `angle`, cos `angle`); a body's own z points out of its back. */
export const standing = ([x, y, z]: [number, number, number], angle: number) =>
  placed({ position: { x, y, z }, forward: { x: -Math.sin(angle), y: 0, z: -Math.cos(angle) }, up: { x: 0, y: 1, z: 0 } })!;

/** A placement as a list row holds it. */
export interface Placement { position: V3; forward: V3; up: V3 }
/** The lists of a map whose rows place models; the moving buildings (MANI rows) when it gives them; the places its
 *  rules make (`ruled`), which are no rows of the file until it is saved. */
export type PlacingDoc = Pick<WorldDoc, "placements" | "objects"> & Partial<Pick<WorldDoc, "maniRows" | "maniAssets">> & { ruled?: readonly RuledRows[] };

/** The places of one model of a rule (terrain/scatter.ts), as the save writes them into placement list `list`. */
export interface RuledRows { rule: string; of: number; list: number; name: string; rows: readonly Placement[] }
/** The layer a rule's places of its model `k` are drawn in: no row of the file, so nothing chooses or moves them as rows. */
export const ruledLayer = (rule: string, k: number) => `rule:${rule}:${k}`;

/** A rule's places as the save writes them (map_edit_ground.rs `rule`): each on the ground as `floor` gives it, raised by
 *  its lift, turned about the upright. One entry for each model of the rule that has a place; a place off the ground is
 *  left out here (the save refuses the rule). */
export function ruledRows(rules: readonly { rule: string; list: string; name: string; more?: readonly { list: string; name: string }[]; places: readonly { x: number; z: number; lift: number; turn: number; of?: number }[] }[], floor: (x: number, z: number) => number | null): RuledRows[] {
  const out: RuledRows[] = [];
  for (const r of rules) {
    const assets = [{ list: r.list, name: r.name }, ...(r.more ?? [])];
    assets.forEach((a, k) => {
      const list = /^place([0-6])$/.exec(a.list)?.[1], rows: Placement[] = [];
      if (list === undefined) return;
      for (const s of r.places) {
        if ((s.of ?? 0) !== k) continue;
        const y = floor(s.x, s.z);
        if (y !== null) rows.push({ position: { x: s.x, y: Math.fround(y + s.lift), z: s.z }, forward: { x: Math.fround(Math.sin(s.turn)), y: 0, z: Math.fround(Math.cos(s.turn)) }, up: { x: 0, y: 1, z: 0 } });
      }
      if (rows.length) out.push({ rule: r.rule, of: k, list: Number(list), name: a.name, rows });
    });
  }
  return out;
}
/** The layer and the group of the moving buildings. */
export const MANI = "mani";
/** The file of a motion the map names, as the game reads it (`data/entity/mani` in Episode 6's Game.exe), lowercase. */
export const motionFile = (name: string) => `Entity\\MAni\\${name}`.toLowerCase();

/** One list whose rows place models: its layer id (`pl:<k>` or `objects`), the group its models go in, how many rows it
 *  has, and of row i the file it names ("" for none), its placement and whether it is drawn at all (`kept`: grass past
 *  GRASS_MOST is thinned to every n-th row). */
export interface PlacingList {
  layer: string;
  group: string;
  count: number;
  /** The arrays its rows are read from: the same ones mean the same rows. */
  sources: readonly unknown[];
  file: (i: number) => string;
  placement: (i: number) => Placement;
  kept: (i: number) => boolean;
}

/** The lists of `doc` that place models, in the order LISTS gives, then the objects. */
export function placingLists(doc: PlacingDoc): PlacingList[] {
  const out: PlacingList[] = [];
  doc.placements.forEach((list, k) => {
    const into = LISTS[k];
    if (!into) return;
    const step = into.group === "grass" ? Math.max(1, Math.ceil(list.rows.length / GRASS_MOST)) : 1;
    // Made once a list, not once a row: a sync asks every row's file.
    const files = list.names.map((name) => (name ? `${into.folder}\\${name}`.toLowerCase() : ""));
    out.push({
      layer: `pl:${k}`,
      group: into.group,
      count: list.rows.length,
      sources: [list.rows, list.names],
      file: (i) => files[list.rows[i]!.index] ?? "",
      placement: (i) => list.rows[i]!.placement,
      kept: (i) => i % step === 0,
    });
  });
  // What the rules place: drawn as the models they will be, each rule's model in a layer of its own.
  for (const r of doc.ruled ?? []) {
    const into = LISTS[r.list], file = into ? `${into.folder}\\${r.name}`.toLowerCase() : "";
    if (into) out.push({ layer: ruledLayer(r.rule, r.of), group: into.group, count: r.rows.length, sources: [r.rows, r.name], file: () => file, placement: (i) => r.rows[i]!, kept: () => true });
  }
  const objects = doc.objects, files = new Map<string, string>();
  const file = (model: string) => files.get(model) ?? (files.set(model, `Entity\\Object\\${model}`.toLowerCase()), files.get(model)!);
  out.push({ layer: "objects", group: "shape", count: objects.length, sources: [objects], file: (i) => file(objects[i]!.model), placement: (i) => objects[i]!.placement, kept: () => true });
  // A moving building is list 0's building its row names, drawn at the row's own placement. The game passes over a row
  // whose building or motion is -1 (0x4240E0); one outside either list draws nothing here either.
  const moving = doc.maniRows, motions = doc.maniAssets ?? [], buildings = doc.placements[0]?.names ?? [];
  if (moving) {
    const built = buildings.map((name) => (name ? `${LISTS[0].folder}\\${name}`.toLowerCase() : ""));
    out.push({
      layer: MANI,
      group: MANI,
      count: moving.length,
      sources: [moving, buildings, motions],
      file: (i) => (motions[moving[i]!.animation] ? (built[moving[i]!.building] ?? "") : ""),
      placement: (i) => moving[i]!.placement,
      kept: () => true,
    });
  }
  return out;
}

/** The files a map's lists name, each with its places by group. Grass beyond GRASS_MOST is thinned. */
export function modelsOf(doc: Pick<WorldDoc, "placements" | "objects" | "field" | "layout">): Map<string, Map<string, number[]>> {
  const out = new Map<string, Map<string, number[]>>();
  const add = (file: string, group: string, matrix: number[] | null) => {
    if (!matrix || !file) return;
    const key = file.toLowerCase(), groups = out.get(key) ?? new Map<string, number[]>();
    const into = groups.get(group);
    // Pushed, not copied: a map can place one file tens of thousands of times.
    if (into) for (const v of matrix) into.push(v);
    else groups.set(group, [...matrix]);
    out.set(key, groups);
  };
  for (const list of placingLists(doc))
    for (let i = 0; i < list.count; i++) if (list.kept(i)) add(list.file(i), list.group, placed(list.placement(i)));
  const layout = layoutFile(doc);
  if (layout) add(layout, "dungeon", [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  return out;
}

/** The file a dungeon is drawn with (lowercase), where it stands as it is; null for a field or a dungeon that names none. */
export const layoutFile = (doc: Pick<WorldDoc, "field" | "layout">): string | null => (!doc.field && doc.layout ? `World\\Dungeon\\${doc.layout}`.toLowerCase() : null);

/** "2 models, 1 motion and 1 texture are missing; 1 vertex model stands on its first frame". A model whose frames did
 *  not read is there and drawn, so it is not called missing; a motion file is not called a model. */
export function missingText(missing: string[]): string {
  const still = missing.filter((m) => /: its frames\b/.test(m)).length, gone = missing.filter((m) => !/: its frames\b/.test(m));
  // By the file's name, the words before the reason: a reason may name another file.
  const named = (m: string) => m.split(": ")[0]!;
  const motions = gone.filter((m) => /^entity\\mani\\/i.test(m)).length, textures = gone.filter((m) => !/^(entity\\mani\\|the )/i.test(m) && /\.(dds|tga|bmp|jpg|png)\b/i.test(named(m))).length;
  const count = (n: number, what: string) => (n === 0 ? [] : [`${n} ${what}${n === 1 ? "" : "s"}`]);
  // What is not a file's name ("the coverage textures of ...", "the models: ...") is not called a model.
  const other = gone.filter((m) => /^the /.test(m)).length;
  const kinds = [...count(gone.length - textures - motions - other, "model"), ...count(motions, "motion"), ...count(textures, "texture"), ...count(other, "other thing")];
  const listed = kinds.length > 1 ? `${kinds.slice(0, -1).join(", ")} and ${kinds.at(-1)}` : (kinds[0] ?? "");
  return [listed && `${listed} ${gone.length === 1 ? "is" : "are"} missing`, still > 0 && `${count(still, "vertex model")[0]} ${still === 1 ? "stands" : "stand"} on ${still === 1 ? "its" : "their"} first frame`].filter(Boolean).join("; ");
}
