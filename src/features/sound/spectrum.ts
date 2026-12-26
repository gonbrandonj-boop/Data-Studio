// A sound's spectrum and levels, from its decoded samples. Pure: no React, no audio device. The spectrum is a guide to
// the eye (a Hann window and a 1,024-point transform of one channel), not a calibrated loudness meter.

/** The transform's length: a power of two. At 22,050 Hz one bin is about 21.5 Hz wide. */
export const FFT_SIZE = 1024;
/** The levels the colours run between: full scale is 0 dB. */
export const FLOOR_DB = -96;
export const TOP_DB = -8;
/** The lowest pitch drawn; under it the bins are too wide to say anything. */
export const LOW_HZ = 60;

export interface Spectrum {
  /** Slices of time, left to right. */
  columns: number;
  /** Pitches in a slice: `size / 2`, from 0 Hz up to half the rate. */
  bins: number;
  rate: number;
  size: number;
  /** `columns * bins` levels in dB (0 is a full-scale sine), column after column. */
  db: Float32Array;
}

/** In place, for a length that is a power of two. */
export function fft(re: Float32Array, im: Float32Array): void {
  const n = re.length;
  if (n < 2 || (n & (n - 1)) !== 0 || im.length !== n) throw new Error("the transform takes a power of two");
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) {
      const r = re[i]!, m = im[i]!;
      re[i] = re[j]!; im[i] = im[j]!;
      re[j] = r; im[j] = m;
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const turn = (-2 * Math.PI) / len, half = len >> 1;
    for (let start = 0; start < n; start += len) {
      for (let k = 0; k < half; k++) {
        const c = Math.cos(turn * k), s = Math.sin(turn * k);
        const a = start + k, b = a + half;
        const r = re[b]! * c - im[b]! * s, m = re[b]! * s + im[b]! * c;
        re[b] = re[a]! - r; im[b] = im[a]! - m;
        re[a] = re[a]! + r; im[a] = im[a]! + m;
      }
    }
  }
}

export function hann(n: number): Float32Array {
  const w = new Float32Array(n);
  for (let i = 0; i < n; i++) w[i] = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / (n - 1));
  return w;
}

/** The spectrum of one channel in at most `most` slices. A sound shorter than one window is one slice, the rest silence. */
export function spectrumOf(samples: Float32Array, rate: number, most = 640, size = FFT_SIZE): Spectrum {
  const bins = size >> 1;
  const steps = samples.length <= size ? 1 : Math.min(most, Math.ceil((samples.length - size) / (size / 4)) + 1);
  const hop = steps > 1 ? (samples.length - size) / (steps - 1) : 0;
  const window = hann(size);
  let sum = 0;
  for (const w of window) sum += w;
  const db = new Float32Array(steps * bins);
  const re = new Float32Array(size), im = new Float32Array(size);
  for (let c = 0; c < steps; c++) {
    const from = Math.round(c * hop);
    for (let i = 0; i < size; i++) {
      re[i] = (samples[from + i] ?? 0) * window[i]!;
      im[i] = 0;
    }
    fft(re, im);
    for (let b = 0; b < bins; b++) {
      const level = (2 * Math.hypot(re[b]!, im[b]!)) / sum; // a full-scale sine reads 1
      db[c * bins + b] = level > 1e-7 ? 20 * Math.log10(level) : -140;
    }
  }
  return { columns: steps, bins, rate, size, db };
}

/** The pitch at a height of the picture: `at` is 0 at the top (half the rate) and 1 at the bottom (LOW_HZ), by octaves. */
export function hertzAt(at: number, rate: number): number {
  const top = rate / 2, low = Math.min(LOW_HZ, top / 2);
  return top * Math.pow(low / top, Math.max(0, Math.min(1, at)));
}

/** Where a pitch stands in the picture: the reverse of `hertzAt`. Null when the sound cannot hold it. */
export function heightOf(hertz: number, rate: number): number | null {
  const top = rate / 2, low = Math.min(LOW_HZ, top / 2);
  if (hertz > top || hertz < low) return null;
  return Math.log(hertz / top) / Math.log(low / top);
}

/** The loudest level of a slice between two heights of the picture (rows cover many bins near the top). */
export function levelAt(s: Spectrum, column: number, fromAt: number, toAt: number): number {
  const c = Math.max(0, Math.min(s.columns - 1, column));
  const width = s.rate / s.size;
  const hi = Math.min(s.bins - 1, Math.round(hertzAt(fromAt, s.rate) / width));
  const lo = Math.max(1, Math.min(hi, Math.round(hertzAt(toAt, s.rate) / width)));
  let most = -140;
  for (let b = lo; b <= hi; b++) most = Math.max(most, s.db[c * s.bins + b]!);
  return most;
}

/** A level's colour, quiet to loud: nothing, deep blue, the accent's cyan, yellow, orange. Red, green, blue, alpha. */
export function shadeOf(db: number): [number, number, number, number] {
  const t = Math.max(0, Math.min(1, (db - FLOOR_DB) / (TOP_DB - FLOOR_DB)));
  const stops: [number, number, number, number, number][] = [
    [0, 24, 72, 168, 0],
    [0.3, 36, 104, 214, 150],
    [0.55, 72, 190, 236, 220],
    [0.8, 246, 220, 110, 245],
    [1, 250, 150, 60, 255],
  ];
  let i = 1;
  while (i < stops.length - 1 && t > stops[i]![0]) i++;
  const a = stops[i - 1]!, b = stops[i]!;
  const f = (t - a[0]) / (b[0] - a[0]);
  return [1, 2, 3, 4].map((k) => Math.round(a[k]! + (b[k]! - a[k]!) * f)) as [number, number, number, number];
}

export function hertzText(hertz: number): string {
  if (hertz < 1000) return `${Math.round(hertz)} Hz`;
  return `${Math.round(hertz / 100) / 10} kHz`;
}

/** The pitches named beside the picture: the ones this sound can hold. */
export const pitchMarks = (rate: number): number[] => [125, 500, 1000, 2000, 4000, 8000, 16000].filter((h) => h <= (rate / 2) * 0.92);

export interface Levels {
  /** The largest sample of any channel, in dB under full scale; -Infinity for silence. */
  peakDb: number;
  /** The root mean square over every channel. */
  rmsDb: number;
}

export function levelsOf(channels: readonly Float32Array[]): Levels {
  let peak = 0, squares = 0, count = 0;
  for (const ch of channels) {
    for (let i = 0; i < ch.length; i++) {
      const v = ch[i]!;
      if (v > peak) peak = v;
      else if (-v > peak) peak = -v;
      squares += v * v;
    }
    count += ch.length;
  }
  const db = (x: number) => (x > 0 ? 20 * Math.log10(x) : -Infinity);
  return { peakDb: db(peak), rmsDb: db(count ? Math.sqrt(squares / count) : 0) };
}

/** "−4.7 dB", or "silent". */
export const dbText = (db: number): string => (Number.isFinite(db) ? `${db <= -0.05 ? "−" : ""}${Math.abs(db).toFixed(1)} dB` : "silent");
