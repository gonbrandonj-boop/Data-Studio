// What a client's map needs to be drawn, and what needs each thing: the model files its rows name, the textures those
// files name, and the other way round (which rows and which maps name a model, which models name a texture). Built
// from the map as the tab holds it and from what the client answers of each model (legacy_art_textures.rs `depends`).
// Pure: DependsPanel.tsx asks and draws.

import type { Depends, FileUse, MapDepends } from "../../../lib/legacy/libraryApi.ts";
import type { WorldDoc } from "../../world/mapModel";
import { fileNames } from "../library/browse.ts";
import { KINDS, type Kind } from "../library/library.ts";

/** The kinds whose rows name a model file. */
export const MODEL_KINDS: readonly Kind[] = KINDS.filter((k) => k.source === "models");
/** Models asked about in one call (the command takes 256). */
export const ASKED_AT_ONCE = 48;
/** Boxes drawn on one side of the picture; the count says the rest. */
export const MOST_DRAWN = 12;

/** A model file the map names: its kind, its name as the map spells it first, and the rows naming it. */
export interface Named { key: string; kind: Kind; name: string; rows: number[] }

export const modelKey = (kind: Pick<Kind, "list">, name: string): string => `${kind.list}|${name.toLowerCase()}`;

/** Every model file the map names, the one with the most rows first. A name is one file in either case of letters,
 *  as the client finds a file. */
export function namedModels(doc: WorldDoc): Named[] {
  const by = new Map<string, Named>();
  for (const kind of MODEL_KINDS)
    fileNames(doc, kind).forEach((name, row) => {
      if (!name) return;
      const key = modelKey(kind, name), was = by.get(key);
      if (was) was.rows.push(row);
      else by.set(key, { key, kind, name, rows: [row] });
    });
  return [...by.values()].sort((a, b) => b.rows.length - a.rows.length || a.name.localeCompare(b.name));
}

export interface ModelNode extends Named {
  /** What the client answered; undefined until it did. */
  needs?: Depends;
  /** The keys of its textures in `Graph.textures`. */
  textures: string[];
}
export interface TextureNode {
  key: string;
  /** The path the client would read, else the name as the model spells it. */
  label: string;
  there: boolean;
  /** The name gave a file to look for: one that did not is not "missing", the client was never asked. */
  asked: boolean;
  /** The keys of the map's models that name it. */
  models: string[];
}
export interface Graph { models: Map<string, ModelNode>; textures: Map<string, TextureNode> }

/** The graph of `named` with what was answered so far (`answers` by model key). */
export function graphOf(named: readonly Named[], answers: ReadonlyMap<string, Depends>): Graph {
  const models = new Map<string, ModelNode>(), textures = new Map<string, TextureNode>();
  for (const n of named) {
    const needs = answers.get(n.key), node: ModelNode = { ...n, needs, textures: [] };
    for (const t of needs?.textures ?? []) {
      const key = (t.path ?? `?${t.name}`).toLowerCase();
      let tex = textures.get(key);
      if (!tex) textures.set(key, (tex = { key, label: t.path ?? t.name, there: t.there, asked: t.path !== null, models: [] }));
      if (!tex.models.includes(n.key)) tex.models.push(n.key);
      if (!node.textures.includes(key)) node.textures.push(key);
    }
    models.set(n.key, node);
  }
  return { models, textures };
}

export interface Facts { models: number; asked: number; rows: number; textures: number; missingModels: number; unread: number; missingTextures: number; unnamed: number; shared: number }

export function factsOf(g: Graph): Facts {
  const models = [...g.models.values()], textures = [...g.textures.values()];
  return {
    models: models.length,
    asked: models.filter((m) => m.needs).length,
    rows: models.reduce((n, m) => n + m.rows.length, 0),
    textures: textures.length,
    // A model whose file was not looked for (no folder for its list) is not known, not missing.
    missingModels: models.filter(modelGone).length,
    unread: models.filter((m) => m.needs?.problem).length,
    missingTextures: textures.filter(textureGone).length,
    unnamed: textures.filter((t) => !t.asked).length,
    shared: textures.filter((t) => t.models.length > 1).length,
  };
}

const many = (n: number, one: string, more: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : more}`;

/** The facts in a sentence; while models are still asked about it says so, and claims nothing of them. */
export function factsWords(f: Facts): string {
  if (!f.models) return "This map names no model file.";
  const head = `${many(f.rows, "row", "rows")} of this map ${f.rows === 1 ? "names" : "name"} ${many(f.models, "model file", "model files")}`;
  if (f.asked < f.models) return `${head}. Reading what they need: ${f.asked.toLocaleString("en-US")} of ${f.models.toLocaleString("en-US")}…`;
  const lacks = [
    f.missingModels ? many(f.missingModels, "model file is", "model files are") : "",
    f.missingTextures ? many(f.missingTextures, "texture is", "textures are") : "",
  ].filter(Boolean);
  return (
    `${head}, which name ${many(f.textures, "texture", "textures")}; ${many(f.shared, "texture is", "textures are")} named by more than one model. ` +
    (lacks.length ? `Not in the client: ${lacks.join(" and ")} not there.` : f.unread || f.unnamed ? "The client has every one that could be looked for." : "The client has every one of them.") +
    (f.unread ? ` ${many(f.unread, "model file was", "model files were")} not read or not looked for, so their textures are not known.` : "") +
    (f.unnamed ? ` ${many(f.unnamed, "texture has", "textures have")} a name that gives no file to look for.` : "")
  );
}

/** A file the map itself names, beside its models: what it is for, the file, what names it, and whether the client
 *  has it. */
export interface MapLine { what: "Terrain" | "Effect" | "Music" | "Sound"; path: string; by: string; there: boolean }

/** What the map itself needs (libraryApi `MapDepends`) as lines: its terrain textures by slot, its effect file with
 *  the textures and meshes its effect rows draw with, its music and its sounds. */
export function mapLines(d: MapDepends): MapLine[] {
  const files = (what: MapLine["what"], by: string, all: readonly FileUse[]): MapLine[] => all.map((f) => ({ what, path: f.path, by, there: f.there }));
  const effect = d.effect;
  return [
    ...d.terrain.map((t): MapLine => ({ what: "Terrain", path: t.path, by: `${t.slots.length === 1 ? "slot" : "slots"} ${t.slots.join(", ")}`, there: t.there })),
    ...(effect ? files("Effect", "the map's effect file", [effect.file]) : []),
    ...(effect ? files("Effect", "a texture its effect rows draw with", effect.textures) : []),
    ...(effect ? files("Effect", "a mesh its effect rows draw with", effect.meshes) : []),
    ...files("Music", "a music name", d.music),
    ...files("Sound", "a sound name", d.sounds),
  ];
}

/** The lines in a sentence, with what of the effect file could not be told. */
export function mapWords(d: MapDepends): string {
  const lines = mapLines(d), gone = lines.filter((l) => !l.there).length;
  if (!lines.length) return "Beside its models this map names no file.";
  const effect = d.effect;
  return (
    `Beside its models this map names ${many(lines.length, "file", "files")}: ${many(d.terrain.length, "terrain texture", "terrain textures")}, ` +
    `${effect ? `its effect file with ${many(effect.textures.length, "texture", "textures")} and ${many(effect.meshes.length, "mesh", "meshes")}` : "no effect file"}, ` +
    `${many(d.music.length, "music file", "music files")} and ${many(d.sounds.length, "sound file", "sound files")}. ` +
    (gone ? `${many(gone, "is", "are")} not in the client.` : "The client has every one of them.") +
    (effect && !effect.file.there ? " The effect file is not in the client, so what its rows draw with is not known." : "") +
    (effect?.problem ? ` The effect file does not read (${effect.problem}), so what its rows draw with is not known.` : "") +
    (effect?.noSequence.length ? ` The effect file has no sequence ${effect.noSequence.join(", ")}, which the map's effect rows name.` : "")
  );
}

export type Only = "all" | "missing" | "shared";
export const ONLY_WORDS: Record<Only, string> = { all: "Everything", missing: "With something missing or not read", shared: "Textures of several models" };

/** The client was asked for the model's file and has none. One never looked for (its list has no folder) is not this. */
export const modelGone = (m: ModelNode): boolean => !!m.needs && !m.needs.there && m.needs.file !== null;
/** The client was asked for the texture and has none. One whose name gives no file is not this. */
export const textureGone = (t: TextureNode | undefined): boolean => !!t && t.asked && !t.there;

const lacking = (g: Graph, m: ModelNode): boolean => modelGone(m) || !!m.needs?.problem || m.textures.some((t) => textureGone(g.textures.get(t)));

/** The models to list: those whose name holds `text`, and of them those `only` asks for. */
export function modelsShown(g: Graph, text: string, only: Only): ModelNode[] {
  const want = text.trim().toLowerCase();
  return [...g.models.values()].filter(
    (m) =>
      (!want || m.name.toLowerCase().includes(want)) &&
      (only === "all" || (only === "missing" ? lacking(g, m) : m.textures.some((t) => (g.textures.get(t)?.models.length ?? 0) > 1))),
  );
}

/** The textures to list, the one the most models name first. */
export function texturesShown(g: Graph, text: string, only: Only): TextureNode[] {
  const want = text.trim().toLowerCase();
  return [...g.textures.values()]
    .filter((t) => (!want || t.label.toLowerCase().includes(want)) && (only === "all" || (only === "missing" ? textureGone(t) : t.models.length > 1)))
    .sort((a, b) => b.models.length - a.models.length || a.label.localeCompare(b.label));
}

/** A box of the picture: what it says, its tone, and the node a click goes to (none for a map or the rows). */
export interface Box { id: string; text: string; tone: "plain" | "missing" | "here"; to?: { kind: "model" | "texture"; key: string } }
export interface Picture { centre: Box; needs: Box[]; neededBy: Box[]; moreNeeds: number; moreNeededBy: number }

const leaf = (path: string): string => path.slice(Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/")) + 1);

/** The picture of one node: on its left what needs it (this map's rows and the client's maps for a model; the models
 *  for a texture), on its right what it needs. `maps`: the client's world files naming the model, null until read. */
export function pictureOf(g: Graph, at: { kind: "model" | "texture"; key: string }, maps: readonly string[] | null, most = MOST_DRAWN): Picture | null {
  if (at.kind === "texture") {
    const t = g.textures.get(at.key);
    if (!t) return null;
    const by = t.models.flatMap((k) => g.models.get(k) ?? []);
    return {
      centre: { id: t.key, text: leaf(t.label), tone: textureGone(t) ? "missing" : "plain" },
      needs: [],
      neededBy: by.slice(0, most).map((m) => ({ id: m.key, text: `${m.name} (${many(m.rows.length, "row", "rows")})`, tone: modelGone(m) ? "missing" : "plain", to: { kind: "model", key: m.key } })),
      moreNeeds: 0,
      moreNeededBy: Math.max(0, by.length - most),
    };
  }
  const m = g.models.get(at.key);
  if (!m) return null;
  const tex = m.textures.flatMap((k) => g.textures.get(k) ?? []);
  const here: Box = { id: "rows", text: `This map: ${many(m.rows.length, "row", "rows")}`, tone: "here" };
  const others = (maps ?? []).map((file): Box => ({ id: `map:${file}`, text: file, tone: "plain" }));
  return {
    centre: { id: m.key, text: m.name, tone: modelGone(m) ? "missing" : "plain" },
    needs: tex.slice(0, most).map((t) => ({ id: t.key, text: leaf(t.label), tone: textureGone(t) ? "missing" : "plain", to: { kind: "texture", key: t.key } })),
    neededBy: [here, ...others.slice(0, most - 1)],
    moreNeeds: Math.max(0, tex.length - most),
    moreNeededBy: Math.max(0, others.length - (most - 1)),
  };
}

/** Where the picture's boxes stand, in a drawing `width` wide: what needs the node on the left, the node in the middle,
 *  what it needs on the right, each column centred on the tallest. */
export function layoutOf(p: Picture, width: number, row = 22): { height: number; boxW: number; left: { box: Box; x: number; y: number }[]; right: { box: Box; x: number; y: number }[]; centre: { x: number; y: number } } {
  const boxW = Math.floor((width - 48) / 3);
  const rows = Math.max(1, p.neededBy.length + (p.moreNeededBy ? 1 : 0), p.needs.length + (p.moreNeeds ? 1 : 0));
  const height = rows * row;
  const column = (boxes: Box[], x: number, slots: number) => boxes.map((box, i) => ({ box, x, y: Math.round((height - slots * row) / 2 + i * row) }));
  return {
    height,
    boxW,
    left: column(p.neededBy, 0, p.neededBy.length + (p.moreNeededBy ? 1 : 0)),
    right: column(p.needs, width - boxW, p.needs.length + (p.moreNeeds ? 1 : 0)),
    centre: { x: Math.round((width - boxW) / 2), y: Math.round((height - row) / 2) },
  };
}
