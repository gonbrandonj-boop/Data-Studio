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
/** At most this much grass is drawn: a field can place hundreds of thousands. Every n-th is kept. */
export const GRASS_MOST = 20000;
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
  doc.placements.forEach((list, k) => {
    const into = LISTS[k];
    if (!into) return;
    const step = into.group === "grass" ? Math.max(1, Math.ceil(list.rows.length / GRASS_MOST)) : 1;
    list.rows.forEach((row, i) => {
      const name = list.names[row.index];
      if (i % step === 0 && name) add(`${into.folder}\\${name}`, into.group, placed(row.placement));
    });
  });
  for (const o of doc.objects) add(`Entity\\Object\\${o.model}`, "shape", placed(o.placement));
  if (!doc.field && doc.layout) add(`World\\Dungeon\\${doc.layout}`, "dungeon", [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  return out;
}

/** "2 models and 1 texture are missing" */
export function missingText(missing: string[]): string {
  const textures = missing.filter((m) => /\.(dds|tga|bmp|jpg|png)\b/i.test(m)).length, models = missing.length - textures;
  const count = (n: number, what: string) => (n === 0 ? [] : [`${n} ${what}${n === 1 ? "" : "s"}`]);
  return `${[...count(models, "model"), ...count(textures, "texture")].join(" and ")} ${missing.length === 1 ? "is" : "are"} missing`;
}
