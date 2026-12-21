// A sound's trim and level as typed: the recipe the backend applies (`studio-media/src/sound/shape.rs`), the words for
// what a sound holds, and why a recipe typed is not one. Pure, so a UI test loads it.

/** What to keep of a sound and how loud to make it (`Shape`). */
export interface Shape {
  fromMs: number;
  /** null keeps the sound to its end. */
  toMs: number | null;
  /** The loudest sample, in dB below full scale (0 down to -60); null leaves the level as it is. */
  peakDb: number | null;
}

/** What a sound holds that matters when it is cut or levelled (`Levels`). */
export interface Levels {
  channels: number;
  sampleRate: number;
  bits: number;
  frames: number;
  milliseconds: number;
  /** null when the sound is silent. */
  peakDb: number | null;
  fullScale: number;
  clipped: number;
  /** The jump from the last sample back to the first, as a part of full scale. */
  seam: number;
  cues: number;
  loops: number;
}

/** The sound a trim acts on, the replacement waiting, and the recipe it was built with. */
export interface SoundLevels {
  base: Levels;
  built: Levels | null;
  shape: Shape | null;
}

/** The quietest level a sound is brought to, as the backend bounds it (`LOWEST_PEAK_DB`). */
export const LOWEST_PEAK_DB = -60;
/** The level offered first: just under full scale, so nothing is at the top. */
export const USUAL_PEAK_DB = "-1";

/** Milliseconds as seconds typed back: `1.25`, `0`, `12.005`. */
export const secondsText = (ms: number): string => String(ms / 1000);

/** Seconds as typed (`1.25`, `1,25`, `0:01.25`) in milliseconds; null when empty; NaN when it is no time. */
export function msOf(text: string): number | null {
  const t = text.trim().replace(",", ".");
  if (!t) return null;
  const m = /^(?:(\d{1,3}):)?(\d{1,5}(?:\.\d{0,3})?|\.\d{1,3})$/.exec(t);
  if (!m) return NaN;
  return Math.round((Number(m[1] ?? 0) * 60 + Number(m[2])) * 1000);
}

/**
 * The recipe typed: `null` when nothing is asked (both times empty or the whole sound, no level), a sentence when it
 * cannot be done, else the recipe. `length` is the length, in milliseconds, of the sound the trim acts on.
 */
export function shapeOf(typed: { from: string; to: string; level: boolean; peak: string }, length: number): Shape | string | null {
  const [from, to] = [msOf(typed.from), msOf(typed.to)];
  if (Number.isNaN(from) || Number.isNaN(to)) return "A time is seconds from the sound's start, such as 1.25 or 0:01.25.";
  const fromMs = from ?? 0;
  const toMs = to !== null && to < length ? to : null;
  if (fromMs >= length) return `The sound is ${secondsText(length)} s long: nothing would be left from ${secondsText(fromMs)} s on.`;
  if (to !== null && to <= fromMs) return "The end of the part kept must be after its start.";
  let peakDb: number | null = null;
  if (typed.level) {
    const text = typed.peak.trim().replace(",", ".").replace(/^[−–]/, "-");
    peakDb = /^-?\d{1,2}(\.\d{1,2})?$/.test(text) ? Number(text) : NaN;
    if (!(peakDb <= 0 && peakDb >= LOWEST_PEAK_DB)) return `The level is from 0 dB (full scale) down to ${LOWEST_PEAK_DB} dB.`;
  }
  return fromMs === 0 && toMs === null && peakDb === null ? null : { fromMs, toMs, peakDb };
}

const count = (n: number, one: string, many: string): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** A level in words: `-6.2 dB`, or `silent`. */
export const peakText = (db: number | null): string => (db === null ? "silent" : `${db <= -0.05 ? "−" : ""}${Math.abs(db).toFixed(1)} dB`);

/** A sound's length: `2.31 s, 50,820 samples at 22,050 Hz`. */
export const lengthText = (l: Levels): string =>
  `${(l.milliseconds / 1000).toFixed(2)} s, ${count(l.frames, "sample", "samples")} at ${l.sampleRate.toLocaleString("en-US")} Hz${l.channels === 2 ? ", for each of 2 channels" : ""}`;

/** What is at full scale, said only as far as it matters: a stretch of samples at the top was cut off when the sound was made. */
export function clippedText(l: Levels): string {
  if (l.clipped > 0) return `${count(l.clipped, "stretch", "stretches")} at full scale: the sound was too loud when it was made, and a new level does not mend that`;
  return l.fullScale > 0 ? `${count(l.fullScale, "sample", "samples")} at full scale, none in a row: not cut off` : "Nothing at full scale";
}

/** The jump from the sound's end back to its start, as a share of full scale. */
export const seamText = (l: Levels): string => `${Math.round(l.seam * 100)}% of full scale`;

/** A sound editor's marks in the file, or null when it holds none. */
export function marksText(l: Levels): string | null {
  if (l.cues + l.loops === 0) return null;
  const held = [l.cues ? count(l.cues, "cue point", "cue points") : "", l.loops ? count(l.loops, "loop", "loops") : ""].filter(Boolean).join(" and ");
  return `${held} of a sound editor. The game does not read them; a trim keeps them as they are.`;
}

/** The rows the panel shows of the sound a trim acts on. */
export function facts(l: Levels): [string, string][] {
  const marks = marksText(l);
  return [
    ["Length", lengthText(l)],
    ["Loudest sample", peakText(l.peakDb)],
    ["Full scale", clippedText(l)],
    ["End back to start", seamText(l)],
    ...(marks ? ([["Marks", marks]] as [string, string][]) : []),
  ];
}

/** What the recipe built, in one line. */
export const builtLine = (l: Levels): string => `${(l.milliseconds / 1000).toFixed(2)} s, loudest sample ${peakText(l.peakDb)}`;

/** Whether two recipes are the same one. */
export const sameShape = (a: Shape | null, b: Shape | null): boolean =>
  a === b || (!!a && !!b && a.fromMs === b.fromMs && a.toMs === b.toMs && a.peakDb === b.peakDb);
