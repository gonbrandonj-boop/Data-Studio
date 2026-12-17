// What the effect editor does to an effect's values: its steps back and forth, its keys, the changes of many emitters
// at once, and what is sent to be saved. Pure: no React, no three.js. A number the file holds as NaN is null here.

import type { EftRecord } from "../effectMath.ts";
import type { Sequence, Summary } from "../effectStage.ts";

/** An emitter with all its values, as `effect_values` gives it. */
export interface EditRecord extends EftRecord {
  name: number[];
  destinationBlend: number;
  sourceBlend: number;
  meshIndex: number;
  unknown44: number;
  ef3RenderFields: [number, number];
}

/** An effect's values (`EffectValues`, effect_edit.rs). */
export interface Values {
  /** The SHA-256 of the file they are from. */
  base: string;
  signature: string;
  meshes: string[];
  textures: string[];
  records: EditRecord[];
  sequences: { name: number[]; entries: { effectId: number; time: number }[] }[];
}

/** The work on an effect: what the file holds, what it is now, and the steps back and forth. */
export interface Draft {
  file: Values;
  now: Values;
  past: Values[];
  future: Values[];
  /** The field the last step changed, and when: typing on in it is one step. */
  last?: [field: string, at: number];
}

/** Steps kept to go back. */
const STEPS = 200;
/** Changes of one field that follow within this many ms are one step: a number typed, a color dragged. */
const ONE_STEP = 1000;

export const begin = (file: Values): Draft => ({ file, now: file, past: [], future: [] });

export function changed(d: Draft, now: Values, field = "", at = 0): Draft {
  if (now === d.now) return d;
  const on = field !== "" && d.last?.[0] === field && at - d.last[1] < ONE_STEP;
  return { file: d.file, now, past: on ? d.past : [...d.past, d.now].slice(-STEPS), future: [], last: [field, at] };
}

export const undone = (d: Draft): Draft => (d.past.length ? { file: d.file, now: d.past.at(-1)!, past: d.past.slice(0, -1), future: [d.now, ...d.future] } : d);
export const redone = (d: Draft): Draft => (d.future.length ? { file: d.file, now: d.future[0]!, past: [...d.past, d.now], future: d.future.slice(1) } : d);

/** The draft an answer that came later still belongs to: null when it is gone, or is of another file by now. */
export const stillOn = (now: Draft | null | undefined, asked: Draft): Draft | null => (now?.file.base === asked.file.base ? now : null);

export const withRecord = (v: Values, index: number, part: Partial<EditRecord>): Values => ({ ...v, records: v.records.map((r, i) => (i === index ? { ...r, ...part } : r)) });

// ---- keys ----------------------------------------------------------------------------------------------------------

/** Numbers of a key, its time last. */
export type Row = number[];
export type KeyList = "colorKeys" | "sizeKeys" | "velocityKeys";

export function rowsOf(r: EftRecord, list: KeyList): Row[] {
  if (list === "colorKeys") return r.colorKeys.map((k) => [...k.rgba, k.time]);
  if (list === "sizeKeys") return r.sizeKeys.map((k) => [k.minimum, k.maximum, k.time]);
  return r.velocityKeys.map((k) => [k.value, k.time]);
}

export function withRows(v: Values, index: number, list: KeyList, rows: Row[]): Values {
  if (list === "colorKeys") return withRecord(v, index, { colorKeys: rows.map((r) => ({ rgba: r.slice(0, 4) as [number, number, number, number], time: r[4]! })) });
  if (list === "sizeKeys") return withRecord(v, index, { sizeKeys: rows.map(([minimum, maximum, time]) => ({ minimum: minimum!, maximum: maximum!, time: time! })) });
  return withRecord(v, index, { velocityKeys: rows.map(([value, time]) => ({ value: value!, time: time! })) });
}

const timeOf = (row: Row): number => row.at(-1) ?? 0;
/** As the file holds it: a sum of two times is not longer than the four bytes it goes into. */
const f32 = (n: number): number => Number(Math.fround(n).toPrecision(7));

/** A key behind key `at`, between it and the next: its values half way to the next's, or with `copy` its own. `first`:
 *  the one a list without any starts with. */
export function addedKey(rows: Row[], at: number, first: Row, copy = false): Row[] {
  const from = rows[at];
  if (!from) return [first];
  const to = rows[at + 1];
  const half = from.map((v, i) => (to && !copy ? f32((v + to[i]!) / 2) : v));
  half[half.length - 1] = f32(to ? (timeOf(from) + timeOf(to)) / 2 : timeOf(from) + 0.1);
  return [...rows.slice(0, at + 1), half, ...rows.slice(at + 1)];
}

export const removedKey = (rows: Row[], at: number): Row[] => rows.filter((_, i) => i !== at);

/** The values of key `at` change places with its neighbour's; the times stay, so they still go up. */
export function movedKey(rows: Row[], at: number, by: 1 | -1): Row[] {
  const [a, b] = [rows[at], rows[at + by]];
  if (!a || !b) return rows;
  return rows.map((r, i) => (i === at ? [...b.slice(0, -1), timeOf(a)] : i === at + by ? [...a.slice(0, -1), timeOf(b)] : r));
}

/** Value `column` of key `at`; another time puts the key where it belongs. */
export function setKey(rows: Row[], at: number, column: number, value: number): Row[] {
  const next = rows.map((r, i) => (i === at ? r.map((v, c) => (c === column ? value : v)) : r));
  return column === (rows[at]?.length ?? 0) - 1 ? next.sort((a, b) => timeOf(a) - timeOf(b)) : next;
}

/** Whether two keys have one time, which the game cannot go between. */
export const clash = (rows: Row[]): boolean => rows.some((r, i) => i > 0 && timeOf(r) <= timeOf(rows[i - 1]!));

// ---- color --------------------------------------------------------------------------------------------------------

const part = (n: number) => Math.round(Math.min(1, Math.max(0, n || 0)) * 255);
export const hexOf = (rgb: number[]): string => `#${[0, 1, 2].map((i) => part(rgb[i]!).toString(16).padStart(2, "0")).join("")}`;
export const rgbOf = (hex: string): [number, number, number] => [1, 3, 5].map((i) => f32(parseInt(hex.slice(i, i + 2), 16) / 255)) as [number, number, number];

/** A color turned by `degrees` around the color circle; as bright and as strong as before, also above 1. */
export function hueTurned([r, g, b]: [number, number, number], degrees: number): [number, number, number] {
  const [high, low] = [Math.max(r, g, b), Math.min(r, g, b)];
  const span = high - low;
  if (!(span > 0)) return [r, g, b];
  const sixth = high === r ? (g - b) / span : high === g ? 2 + (b - r) / span : 4 + (r - g) / span;
  const to = (((sixth + degrees / 60) % 6) + 6) % 6;
  const at = (n: number) => {
    const k = (n + to) % 6;
    return f32(high - span * Math.max(0, Math.min(k, 4 - k, 1)));
  };
  return [at(5), at(3), at(1)];
}

// ---- many emitters at once -----------------------------------------------------------------------------------------

export type Scope = "emitter" | "sequence" | "all";
export type Change = "hue" | "opacity" | "size" | "time";

/** The emitters a change is for. */
export function reachOf(v: Values, scope: Scope, emitter: number, sequence: number): number[] {
  if (scope === "emitter") return v.records[emitter] ? [emitter] : [];
  if (scope === "all") return v.records.map((_, i) => i);
  return [...new Set((v.sequences[sequence]?.entries ?? []).map((e) => e.effectId))].filter((i) => v.records[i]);
}

/** The sequences other than `sequence` that start one of `emitters` too. */
export const alsoIn = (v: Values, emitters: number[], sequence: number): number[] => v.sequences.flatMap((s, i) => (i !== sequence && s.entries.some((e) => emitters.includes(e.effectId)) ? [i] : []));

/** `by`: degrees for the hue, else a factor. The times are those of the keys, the life, the emission and a picture's; of a
 *  sequence or the whole effect when each emitter starts, too. */
export function changedAll(v: Values, change: Change, by: number, scope: Scope, emitter: number, sequence: number): Values {
  if (change === "hue" ? by % 360 === 0 : by === 1) return v;
  const reach = new Set(reachOf(v, scope, emitter, sequence));
  const times = (n: number) => (n === null ? n : f32(n * by)); // a NaN of the file's stays one
  const turned = (rgb: [number, number, number]) => (rgb.includes(null!) ? rgb : hueTurned(rgb, by));
  const one = (r: EditRecord): EditRecord => {
    if (change === "hue") return { ...r, colorKeys: r.colorKeys.map((k) => ({ ...k, rgba: [...turned([k.rgba[0], k.rgba[1], k.rgba[2]]), k.rgba[3]] })) };
    if (change === "opacity") return { ...r, colorKeys: r.colorKeys.map((k) => ({ ...k, rgba: [k.rgba[0], k.rgba[1], k.rgba[2], times(k.rgba[3])] })) };
    if (change === "size") return { ...r, sizeKeys: r.sizeKeys.map((k) => ({ ...k, minimum: times(k.minimum), maximum: times(k.maximum) })) };
    const later = <K extends { time: number }>(keys: K[]): K[] => keys.map((k) => ({ ...k, time: times(k.time) }));
    return {
      ...r,
      ...{ colorKeys: later(r.colorKeys), sizeKeys: later(r.sizeKeys), velocityKeys: later(r.velocityKeys) },
      ...{ minimumLifetime: times(r.minimumLifetime), maximumLifetime: times(r.maximumLifetime), emissionDuration: times(r.emissionDuration), frameInterval: times(r.frameInterval) },
    };
  };
  const starts = change === "time" && scope !== "emitter";
  return {
    ...v,
    records: v.records.map((r, i) => (reach.has(i) ? one(r) : r)),
    sequences: v.sequences.map((s, i) => (starts && (scope === "all" || i === sequence) ? { ...s, entries: s.entries.map((e) => ({ ...e, time: times(e.time) })) } : s)),
  };
}

// ---- what is saved -------------------------------------------------------------------------------------------------

const LISTS = { colorKeys: 1, sizeKeys: 1, velocityKeys: 1, textureIds: 1, name: 1 };

interface RecordEdit {
  index: number;
  values: Record<string, (number | null)[]>;
  colorKeys?: Row[];
  sizeKeys?: Row[];
  velocityKeys?: Row[];
  textureIds?: number[];
}
export interface Edits {
  records: RecordEdit[];
  starts: [sequence: number, entry: number, time: number][];
  textures: string[];
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** What `now` has other than `file`, and nothing else (`Edits`, effect/edit.rs). */
export function editsOf(file: Values, now: Values): Edits {
  const records = now.records.flatMap((r, index): RecordEdit[] => {
    const was = file.records[index]!;
    if (r === was) return [];
    const edit: RecordEdit = { index, values: {} };
    for (const [field, value] of Object.entries(r)) {
      const old = was[field as keyof EditRecord];
      if (!(field in LISTS) && !same(value, old)) edit.values[field] = Array.isArray(value) ? value : [value as number];
    }
    for (const list of ["colorKeys", "sizeKeys", "velocityKeys"] as const) if (!same(r[list], was[list])) edit[list] = rowsOf(r, list);
    if (!same(r.textureIds, was.textureIds)) edit.textureIds = r.textureIds;
    return Object.keys(edit).length > 2 || Object.keys(edit.values).length ? [edit] : [];
  });
  const starts = now.sequences.flatMap((s, i) => s.entries.flatMap((e, k): Edits["starts"] => (same(e.time, file.sequences[i]!.entries[k]!.time) ? [] : [[i, k, e.time]])));
  return { records, starts, textures: now.textures.slice(file.textures.length) };
}

export const isDirty = (d: Draft): boolean => {
  const { records, starts, textures } = editsOf(d.file, d.now);
  return records.length + starts.length + textures.length > 0;
};

// ---- what is played ------------------------------------------------------------------------------------------------

/** The game's blends by number (`BLEND_NAMES`, eft.rs). */
export const BLENDS = ["ZERO", "ONE", "SRCCOLOR", "INVSRCCOLOR", "SRCALPHA", "INVSRCALPHA", "DESTALPHA", "INVDESTALPHA", "DESTCOLOR", "INVDESTCOLOR", "SRCALPHASAT", "BOTHSRCALPHA", "BOTHINVSRCALPHA"];

const FACTORS = [...BLENDS.slice(0, 11), "SRCALPHA", "INVSRCALPHA"];
/** What the game draws with (`blend`, eft.rs): the last two, as a source, are a pair; a number not in the list draws
 *  nothing. */
export function drawnAs(source: number, destination: number): [string, string] | null {
  if (source === 11) return ["SRCALPHA", "INVSRCALPHA"];
  if (source === 12) return ["INVSRCALPHA", "SRCALPHA"];
  const [s, d] = [FACTORS[source], FACTORS[destination]];
  return s && d ? [s, d] : null;
}

const listed = (at: number, names: string[]): number | null => (at >= 0 && at < names.length ? at : null);

/** An emitter as the player reads it. */
export const summaryOf = (r: EditRecord, v: Values): Summary => ({
  mesh: listed(r.meshIndex, v.meshes),
  textureFrames: r.textureIds.map((id) => listed(id, v.textures)),
  blend: { drawnAs: drawnAs(r.sourceBlend, r.destinationBlend) },
  depthWrite: r.ef3RenderFields[0] !== 0,
  record: r,
});

/** Names in the file are bytes of Windows-1252; a name's closing 0 is not part of it. */
const ansi = new TextDecoder("windows-1252");
export const textOf = (name: number[]): string => ansi.decode(new Uint8Array(name)).replace(/\0.*$/s, "");

export const sequencesOf = (v: Values): Sequence[] => v.sequences.map((s) => ({ name: { text: textOf(s.name) }, entries: s.entries }));
