// What the texture viewer reads from a level's pixels (Direction D v31's "Pixel inspector" and "Histogram"): one
// pixel in words, the pixels round it, and how the level's values are spread. Pure: no React, no canvas. The pixels
// are the level as the studio decoded it, tightly packed RGBA with 8 bits a channel; nothing here changes them.

export interface Pixels {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
}

/** A pixel's four values, or null outside the level. */
export function pixelAt(level: Pixels, x: number, y: number): [number, number, number, number] | null {
  if (!Number.isInteger(x) || !Number.isInteger(y) || x < 0 || y < 0 || x >= level.width || y >= level.height) return null;
  const i = (y * level.width + x) * 4;
  return [level.rgba[i]!, level.rgba[i + 1]!, level.rgba[i + 2]!, level.rgba[i + 3]!];
}

const two = (v: number): string => v.toString(16).padStart(2, "0").toUpperCase();

/** A pixel as it is written in a style sheet: #RRGGBB, with its alpha as two more digits when it is not opaque. */
export const hexOf = (rgba: readonly number[]): string => `#${two(rgba[0] ?? 0)}${two(rgba[1] ?? 0)}${two(rgba[2] ?? 0)}${(rgba[3] ?? 255) < 255 ? two(rgba[3] ?? 0) : ""}`;

/** The square of pixels round (x, y), `radius` each way, row by row; a place outside the level is null. */
export function around(level: Pixels, x: number, y: number, radius: number): ([number, number, number, number] | null)[] {
  const out: ([number, number, number, number] | null)[] = [];
  for (let dy = -radius; dy <= radius; dy++) for (let dx = -radius; dx <= radius; dx++) out.push(pixelAt(level, x + dx, y + dy));
  return out;
}

/** A pinned pixel moved by (dx, dy), kept inside the level. */
export function moved(level: Pick<Pixels, "width" | "height">, x: number, y: number, dx: number, dy: number): { x: number; y: number } {
  const clamp = (v: number, most: number) => Math.max(0, Math.min(most - 1, v));
  return { x: clamp(x + dx, level.width), y: clamp(y + dy, level.height) };
}

export interface Histogram {
  /** How many pixels hold each value, 0 to 255, in each colour channel. */
  r: Uint32Array;
  g: Uint32Array;
  b: Uint32Array;
  /** Pixels counted, and of them the ones fully opaque (alpha 255) and fully clear (alpha 0). */
  total: number;
  opaque: number;
  clear: number;
  /** The largest count in any colour bin: what the drawing is scaled by. */
  most: number;
}

/** Every pixel of the level counted: no sampling, so a share that reads 0.0% is none or next to none. */
export function histogramOf(level: Pixels): Histogram {
  const r = new Uint32Array(256), g = new Uint32Array(256), b = new Uint32Array(256);
  const { rgba } = level;
  let opaque = 0, clear = 0;
  for (let i = 0; i + 3 < rgba.length; i += 4) {
    r[rgba[i]!]!++;
    g[rgba[i + 1]!]!++;
    b[rgba[i + 2]!]!++;
    const a = rgba[i + 3]!;
    if (a === 255) opaque++;
    else if (a === 0) clear++;
  }
  let most = 0;
  for (let v = 0; v < 256; v++) most = Math.max(most, r[v]!, g[v]!, b[v]!);
  return { r, g, b, total: Math.floor(rgba.length / 4), opaque, clear, most };
}

/** A bin's height as a share of the drawing, 0 to 1, by the square root of its count: a level that is mostly one
 *  colour still shows the rest of its values. */
export const barOf = (count: number, most: number): number => (most > 0 && count > 0 ? Math.sqrt(count / most) : 0);

/** A share in words, to one decimal: "87.9%". None at all is "0%", so "0.0%" always means a few. */
export function shareOf(part: number, total: number): string {
  if (total <= 0 || part <= 0) return "0%";
  if (part >= total) return "100%";
  return `${((part / total) * 100).toFixed(1)}%`;
}

/** A level's name in the list: the first is the base, the rest are its smaller copies. */
export const levelName = (n: number): string => (n === 0 ? "Base" : `Mip ${n}`);
