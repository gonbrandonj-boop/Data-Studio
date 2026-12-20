// An effect looked at emitter by emitter: each emitter's values in the words its editor uses (effectEdit/fields.ts),
// its size, colour and speed over its life, which textures it steps through and which emitters use each texture, which
// emitters the preview shows, and what of the preview the game's own code proves and what is the studio's. Pure.

import { NO_KEYS_SIZE, TICK, LONGEST, MOST_PARTS, MOST_PICTURES } from "../effectMath.ts";
import { BLENDS, type EditRecord } from "../effectEdit/edits.ts";
import { GROUPS, otherOf, type FieldOf } from "../effectEdit/fields.ts";

/** An emitter as an opened effect's summary gives it (`RecordSummary`, eft.rs). */
export interface EmitterView {
  index: number;
  name: { text?: string };
  draw: string;
  emission: string;
  mesh: number | null;
  lifetimeRange: [number | null, number | null];
  textureFrames: (number | null)[];
  blend: { source: number; destination: number; sourceName: string | null; destinationName: string | null; drawnAs: [string, string] | null; additive: boolean };
  depthWrite: boolean;
  groundProjection: boolean;
  record: EditRecord;
  warnings: { code: string; message: string }[];
}

/** One value in words: what it is, what it holds, and a note on it. */
export type Line = [label: string, value: string, note?: string];
export interface Group {
  title: string;
  lines: Line[];
}

const EMISSION: Record<string, string> = {
  rate: "Pictures a second, picked by chance between the two rates at every step; at most 200 are born in one step",
  oneAfterDuration: "One picture, once the emission time has run out",
  onePerTickAfterDuration: "One picture at every step after the emission time: how many depends on the frame rate",
  nothing: "Nothing: its first step finds no picture and ends it",
};
const DRAWS: Record<string, string> = {
  billboard: "Flat pictures",
  meshPerParticle: "Its mesh, drawn once for each particle",
  meshSpawnPath: "Flat pictures, born along the path its mesh's last corner takes",
};

/** A number as the file holds it; one that is none (NaN in the file) says so. */
export const shown = (v: number | null | undefined): string => (v === null || v === undefined || !Number.isFinite(v) ? "not a number" : String(Math.fround(v) === v ? Number(v.toPrecision(7)) : v));

/** The value of `field` of `record` in words. */
export function valueOf(record: EditRecord, f: FieldOf): string {
  const raw = record[f.field] as unknown;
  const one = (v: number | null): string => {
    if (f.kind === "flag") return v === 0 ? "no" : v === 1 ? "yes" : `yes (the file holds ${shown(v)})`;
    const named = f.options?.find(([k]) => k === v)?.[1];
    return f.options ? (named ?? `${shown(v)}: not one the game knows`) : shown(v);
  };
  const text = Array.isArray(raw) ? (f.at !== undefined ? one(raw[f.at] as number) : (raw as number[]).map(one).join(", ")) : one(raw as number);
  return f.unit && f.kind !== "flag" ? `${text} ${f.unit}` : text;
}

const blendWords = (index: number, name: string | null) => `${index} ${name ?? BLENDS[index] ?? "(not in the game's table of 13)"}`;

/** Its size over its life: the keys, or the game's own size for an emitter without any. */
export function sizeLines(record: EditRecord): Line[] {
  if (record.sizeKeys.length === 0)
    return [["Size", `${NO_KEYS_SIZE} world units across, for its whole life`, `No size keys: the game gives every picture of this emitter ${NO_KEYS_SIZE} and draws it ${NO_KEYS_SIZE / 2} to each side of its middle (Episode 6's Game.exe, 0x5906a7 and 0x58d9b2)`]];
  return record.sizeKeys.map((k, i): Line => [
    `At ${shown(k.time)} s`,
    k.minimum === k.maximum ? `${shown(k.minimum)} across` : `${shown(k.minimum)} to ${shown(k.maximum)} across, by chance`,
    i === 0 ? "A picture is born at the first key's size" : "It grows or shrinks evenly to this from the key before",
  ]);
}

/** Its colour over its life: red, green, blue and how solid, each from 0 to 1. */
export function colourLines(record: EditRecord): Line[] {
  if (record.colorKeys.length === 0) return [["Colour", "none kept", "No colour keys: a picture starts black and unseen and brightens evenly over its life (0x59072c)"]];
  return record.colorKeys.map((k): Line => [`At ${shown(k.time)} s`, k.rgba.map(shown).join(", "), "Red, green, blue, and how solid it is"]);
}

/** A colour key as a CSS colour, for its swatch. */
export const swatch = (rgba: readonly (number | null)[]): string => {
  const byte = (v: number | null) => Math.round(Math.min(1, Math.max(0, v ?? 0)) * 255);
  return `rgba(${byte(rgba[0]!)}, ${byte(rgba[1]!)}, ${byte(rgba[2]!)}, ${Math.min(1, Math.max(0, rgba[3] ?? 0))})`;
};

/** Everything an emitter holds, in groups: how it is born, how it is drawn, how it moves and turns, its size, colour
 *  and speed over its life, and the values the game reads without a proven use. `signature`: the file's (EF3 has two
 *  more values). */
export function emitterGroups(e: EmitterView, signature: string): Group[] {
  const r = e.record, field = (f: FieldOf): Line => [f.label, valueOf(r, f), f.hint];
  const [spawn, picture, ...rest] = GROUPS.map((g) => ({ title: g.title, lines: g.fields.map(field) }));
  const out: Group[] = [
    { title: "Spawn behaviour and lifetime", lines: [["Emits", EMISSION[e.emission] ?? e.emission], ...spawn!.lines] },
    {
      title: "Blend mode and picture",
      lines: [
        ["Draws", DRAWS[e.draw] ?? e.draw],
        ["Blend", e.blend.drawnAs ? `${e.blend.drawnAs[0]} over ${e.blend.drawnAs[1]}${e.blend.additive ? " (adds light)" : ""}` : "none the game can make: the emitter is not drawn", `Source ${blendWords(e.blend.source, e.blend.sourceName)}, destination ${blendWords(e.blend.destination, e.blend.destinationName)}: numbers into the game's table of Direct3D blends (0x75AF2C)`],
        ...picture!.lines.filter(([label]) => !label.startsWith("Blend")),
        ["Textures", e.textureFrames.length ? `${e.textureFrames.length}, one after another` : "none: drawn in plain white"],
      ],
    },
    { title: "Particle size", lines: sizeLines(r) },
    { title: "Colour", lines: colourLines(r) },
    ...rest,
  ];
  if (r.velocityKeys.length) out.push({ title: "Speed over its life", lines: r.velocityKeys.map((k): Line => [`At ${shown(k.time)} s`, `${shown(k.value)} times its speed`]) });
  out.push({ title: "Kept as the file holds them", lines: otherOf(signature).map(field) });
  return out;
}

/** The emitters that step through each texture of the file, by the texture's number; a texture no emitter names has
 *  none. */
export function textureUse(emitters: readonly Pick<EmitterView, "textureFrames">[], textures: number): number[][] {
  const out: number[][] = Array.from({ length: textures }, () => []);
  emitters.forEach((e, i) => new Set(e.textureFrames).forEach((slot) => slot !== null && out[slot] && out[slot]!.push(i)));
  return out;
}

/** The emitters the preview leaves out: all but `solo` when one plays alone, else the ones switched off. */
export function leftOut(count: number, off: ReadonlySet<number>, solo: number | null): ReadonlySet<number> {
  if (solo === null || solo < 0 || solo >= count) return off;
  return new Set(Array.from({ length: count }, (_, i) => i).filter((i) => i !== solo));
}

/** How many emitters the preview plays, in words. An emitter whose blend is none the game can make is drawn by
 *  neither the game nor the preview: it is not counted as playing, and the words say so. */
export function playWords(emitters: readonly { blend: { drawnAs: unknown } }[], hidden: ReadonlySet<number>): string {
  const total = emitters.length, undrawn = emitters.filter((e) => e.blend.drawnAs === null).length;
  const playing = emitters.filter((e, i) => e.blend.drawnAs !== null && !hidden.has(i)).length;
  const said = playing === total ? `All ${total} play in the preview` : `${playing} of ${total} play in the preview`;
  return undrawn ? `${said}; ${undrawn} ${undrawn === 1 ? "has a blend the game cannot make and is" : "have a blend the game cannot make and are"} not drawn` : said;
}

/** `off` with emitter `index` switched: on when it was off. */
export const switched = (off: ReadonlySet<number>, index: number): ReadonlySet<number> => {
  const next = new Set(off);
  if (!next.delete(index)) next.add(index);
  return next;
};

export interface Fact {
  what: string;
  /** Where it is proven, or why it is not. */
  by: string;
}

/** What of the preview Episode 6's game code proves (each with where), and what is the studio's own approximation. */
export const PREVIEW_FACTS: { verified: Fact[]; approximate: Fact[] } = {
  verified: [
    { what: "The file's layout, value by value", by: "the game's loader, 0x58B9B0" },
    { what: `A picture without size keys is ${NO_KEYS_SIZE} across`, by: "0x5906a7 (the number at 0x748344); half of it to each side, 0x58d9b2" },
    { what: "Size, colour and speed go evenly from key to key", by: "0x58fd6e to 0x58fe7e" },
    { what: "How many pictures are born at a step, and the 200 at most", by: "the emitter's update, 0x591750, up to 0x59047f" },
    { what: "Without colour keys a picture starts unseen and brightens over its life", by: "0x59072c" },
    { what: "The blends, by their numbers", by: "the table at 0x75AF2C, set at 0x58f1c4 and 0x58f206" },
    { what: "Chances are the C runtime's rand()", by: "0x407F10: the first number plus the distance times rand() / 32767" },
  ],
  approximate: [
    { what: `Time moves in steps of 1/${Math.round(1 / TICK)} s here`, by: "the game steps once for each frame it draws, so its picture differs with the frame rate" },
    { what: "Which chances fall where", by: "the game's rand() is shared with everything else it does: no two plays there are alike" },
    { what: "Pictures the file lays on the ground (EF3 value 2) stand here", by: "the game's ground projection is not drawn by the studio" },
    { what: "How pictures flat on the ground or upright are turned, and a mirrored texture's corners", by: "the game's own matrices and corner order were not read" },
    { what: "Whether a picture hides behind things", by: "the game's depth test for pictures was not read" },
    { what: `At most ${LONGEST} seconds, ${MOST_PARTS.toLocaleString("en-US")} emitters and ${MOST_PICTURES.toLocaleString("en-US")} pictures at once`, by: "the studio's own limits; the game has none" },
    { what: "An effect placed on a map plays again and again in the studio's pictures", by: "the game plays it once, unless an emitter goes on without end (0x45dd29 to 0x45ddfa)" },
    { what: "Episodes 4, 5 and 8", by: "only Episode 6's game was read; the other clients' files are read by the same rules" },
  ],
};
