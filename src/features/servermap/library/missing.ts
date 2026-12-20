// The missing-dependency report of the open map: every file its rows name that the client does not have, every row
// that names no file at all, every model or effect whose textures the client lacks, each with the rows that
// depend on it, and every terrain texture the client's terrain detail folder lacks, with its slots. Only a reading:
// nothing is taken out of the map for what is not there. Pure.

import type { WorldDoc } from "../../world/mapModel";
import { fileNames } from "./browse.ts";
import { KINDS, type Kind } from "./library.ts";

/** The most models asked about at once, and the most the report asks about (libraryApi `missingTextures`). */
export const ASKED_AT_ONCE = 256;

export interface MissingLine {
  /** What is missing: the file itself, a number outside the list's names, or textures the file draws with. */
  what: "file" | "no name" | "textures";
  kind: Kind;
  /** The file, as the map spells it; "" for rows that name none. */
  name: string;
  /** The rows of the map that depend on it, as the page numbers them. */
  rows: number[];
  /** The texture files not in the client. */
  textures: string[];
}

/** The kinds whose rows name a model: the ones a texture is drawn for. Each kind is a list of the map. */
export const MODEL_KINDS: readonly Kind[] = KINDS.filter((k) => k.source === "models");

/** The models the map's rows name, once each, to ask the client for their textures: the list and the name. */
export function modelsAsked(doc: WorldDoc): { kind: Kind; list: string; name: string }[] {
  const out: { kind: Kind; list: string; name: string }[] = [];
  for (const kind of MODEL_KINDS) {
    const seen = new Set<string>();
    for (const name of fileNames(doc, kind)) {
      if (!name || seen.has(name.toLowerCase())) continue;
      seen.add(name.toLowerCase());
      out.push({ kind, list: kind.list, name });
    }
  }
  return out;
}

/** The effect sequences the map's rows name, once each. */
export const sequencesAsked = (doc: WorldDoc): number[] => [...new Set(doc.effects.map((e) => e.sequence))].filter((s) => Number.isInteger(s) && s >= 0).sort((a, b) => a - b);

/** The report. `missing`: the files not in the client as `word(layer, name)` says them (inspect.ts `fileWord`);
 *  `textures`: the texture files the client lacks for a model (`<list>|<name in lower case>`) or an effect sequence
 *  (`effects|<n>`), where the client was asked. The files first, then the rows with no name, then the textures. */
export function reportOf(doc: WorldDoc, missing: ReadonlySet<string>, word: (layer: string, name: string) => string, textures: ReadonlyMap<string, readonly string[]>): MissingLine[] {
  const files: MissingLine[] = [], bare: MissingLine[] = [], drawn: MissingLine[] = [];
  for (const kind of KINDS) {
    const names = fileNames(doc, kind), by = new Map<string, MissingLine>(), none: number[] = [];
    names.forEach((name, row) => {
      if (name === undefined || name === "") return void (kind.source !== "sequences" && none.push(row));
      const key = name.toLowerCase(), line = by.get(key);
      if (line) line.rows.push(row);
      else by.set(key, { what: "file", kind, name, rows: [row], textures: [] });
    });
    if (none.length) bare.push({ what: "no name", kind, name: "", rows: none, textures: [] });
    for (const [key, line] of by) {
      const lacks = kind.source === "sequences" ? missing.has(word("effects", "")) : missing.has(word(kind.layer, key));
      if (lacks) files.push(line);
      const t = textures.get(`${kind.list}|${key}`);
      if (!lacks && t?.length) drawn.push({ ...line, what: "textures", textures: [...t] });
    }
  }
  const most = (a: MissingLine, b: MissingLine) => b.rows.length - a.rows.length || a.name.localeCompare(b.name);
  return [...files.sort(most), ...bare, ...drawn.sort(most)];
}

/** A line of the report in words. `effectFile`: the map's effect file, which an effect row is a sequence of. */
export function lineWords(l: MissingLine, effectFile: string): string {
  const rows = `${l.rows.length} ${l.rows.length === 1 ? "row" : "rows"}`;
  const file = l.kind.source === "sequences" ? `Effect\\${effectFile}, sequence ${l.name}` : l.kind.folder ? `${l.kind.folder}\\${l.name}` : l.name;
  if (l.what === "no name") return `${l.kind.label}: ${rows} name no file (a number outside the list's names)`;
  if (l.what === "file") return `${l.kind.label}: ${l.kind.source === "sequences" ? `Effect\\${effectFile || "(no effect file named)"}` : file} is not in the client (${rows})`;
  return `${l.kind.label}: ${file} draws with ${l.textures.length === 1 ? "a texture" : `${l.textures.length} textures`} not in the client: ${l.textures.join(", ")} (${rows})`;
}

/** A terrain texture the client's terrain detail folder lacks (libraryApi `DetailMissing`): no row of the map names
 *  it, its terrain slots do. */
export interface TerrainLine { slots: number[]; name: string; path: string; elsewhere: string[] }

/** The most namesakes of a missing terrain texture said by their paths. */
const NAMESAKES_SAID = 3;

/** A terrain line in words: the file the game reads, the slots that name it, and where files of that name stand, as a
 *  file of the right name in another folder is not the terrain's texture. */
export function terrainWords(l: TerrainLine): string {
  const slots = `${l.slots.length === 1 ? "slot" : "slots"} ${l.slots.join(", ")}`;
  const more = l.elsewhere.length - NAMESAKES_SAID;
  const elsewhere = l.elsewhere.length === 0 ? "" : `; a file of that name stands at ${l.elsewhere.slice(0, NAMESAKES_SAID).join(", ")}${more > 0 ? ` and ${more} more` : ""}, where the game does not read a terrain texture`;
  return `Terrain: ${l.path} is not in the client (${slots}${elsewhere})`;
}

/** The whole report as text, to copy: the rows' lines, then the terrain's. */
export function reportText(title: string, lines: readonly MissingLine[], effectFile: string, unchecked: string | null, terrain: readonly TerrainLine[] = []): string {
  const count = lines.length + terrain.length;
  const head = count === 0 ? `${title}: nothing the map names is missing from the client.` : `${title}: ${count} missing ${count === 1 ? "dependency" : "dependencies"}.`;
  return [head, ...lines.map((l) => `- ${lineWords(l, effectFile)}`), ...terrain.map((l) => `- ${terrainWords(l)}`), ...(unchecked ? [`Not checked: ${unchecked}`] : [])].join("\n");
}
