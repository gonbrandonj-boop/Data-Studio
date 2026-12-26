// A brush on a picture: dabs along a stroke, kept as how strongly each pixel was covered, so that passing twice over
// a place in one stroke paints it once. The stroke knows the part of the picture it changed and gives it whole when
// the brush is lifted; taken back before that, the picture is as it was. Pixels are RGBA, four bytes each, row by
// row from the top. No React, no three.js.

export interface Canvas { width: number; height: number; rgba: Uint8ClampedArray }
export type Rgba = [number, number, number, number];
export interface Brush {
  /** Across, in pixels of the picture. */
  size: number;
  /** 1: the whole brush paints at full strength; less: it fades from the middle outwards. */
  hardness: number;
  /** How much of the colour one stroke lays down, 0 to 1. */
  strength: number;
  colour: Rgba;
}
export interface Part { x: number; y: number; width: number; height: number }

export const MOST_BRUSH = 512;
/** Dabs are laid this fraction of the brush apart along a stroke. */
const SPACING = 0.2;

const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

/** How strongly a brush covers a pixel whose middle lies `far` pixels from the brush's middle: 0 to 1. */
export function coverage(brush: Brush, far: number): number {
  const reach = Math.max(0.5, brush.size / 2);
  const edge = clamp(reach + 0.5 - far, 0, 1);
  const soft = brush.hardness >= 1 ? 1 : clamp((reach - far) / Math.max(1e-6, reach * (1 - clamp(brush.hardness, 0, 1))), 0, 1);
  return Math.min(edge, soft);
}

/** "#rrggbb" of a colour, and back; null for text that is no such colour. */
export const hexOf = (c: Rgba | [number, number, number]): string => `#${[c[0], c[1], c[2]].map((v) => clamp(Math.round(v), 0, 255).toString(16).padStart(2, "0")).join("")}`;
export function rgbOf(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  return m ? [parseInt(m[1]!, 16), parseInt(m[2]!, 16), parseInt(m[3]!, 16)] : null;
}

/** The colour of the pixel (`x`, `y`); null outside the picture. */
export function colourAt(c: Canvas, x: number, y: number): Rgba | null {
  const [px, py] = [Math.floor(x), Math.floor(y)];
  if (px < 0 || py < 0 || px >= c.width || py >= c.height) return null;
  const at = (py * c.width + px) * 4;
  return [c.rgba[at]!, c.rgba[at + 1]!, c.rgba[at + 2]!, c.rgba[at + 3]!];
}

/** The pixel of a picture a UV names: the picture repeats, as the game draws it. */
export function pixelOf(c: Canvas, u: number, v: number): [number, number] {
  const wrap = (t: number) => t - Math.floor(t);
  return [wrap(u) * c.width, wrap(v) * c.height];
}

/** The rectangle `part` of `c`, row by row. */
export function cropped(c: Canvas, part: Part): Uint8Array {
  const out = new Uint8Array(part.width * part.height * 4);
  for (let y = 0; y < part.height; y++) {
    const from = ((part.y + y) * c.width + part.x) * 4;
    out.set(c.rgba.subarray(from, from + part.width * 4), y * part.width * 4);
  }
  return out;
}

/** One stroke of a brush on `canvas`, which it paints in place. */
export class Stroke {
  private readonly before: Uint8ClampedArray;
  private readonly covered: Uint8Array;
  private last: [number, number] | null = null;
  private box: [number, number, number, number] | null = null;
  readonly canvas: Canvas;
  readonly brush: Brush;

  constructor(canvas: Canvas, brush: Brush) {
    this.canvas = canvas;
    this.brush = { ...brush, size: clamp(brush.size, 1, MOST_BRUSH), strength: clamp(brush.strength, 0, 1) };
    this.before = canvas.rgba.slice();
    this.covered = new Uint8Array(canvas.width * canvas.height);
  }

  /** One dab with its middle at the pixel position (`x`, `y`). */
  private dab(x: number, y: number) {
    const { canvas: c, brush: b } = this;
    const reach = Math.max(0.5, b.size / 2) + 0.5;
    const [x0, y0] = [Math.max(0, Math.floor(x - reach)), Math.max(0, Math.floor(y - reach))];
    const [x1, y1] = [Math.min(c.width - 1, Math.ceil(x + reach)), Math.min(c.height - 1, Math.ceil(y + reach))];
    for (let py = y0; py <= y1; py++) {
      for (let px = x0; px <= x1; px++) {
        const cover = Math.round(coverage(b, Math.hypot(px + 0.5 - x, py + 0.5 - y)) * 255);
        const i = py * c.width + px;
        if (cover <= this.covered[i]!) continue;
        this.covered[i] = cover;
        const by = (cover / 255) * b.strength;
        for (let k = 0; k < 4; k++) c.rgba[i * 4 + k] = Math.round(this.before[i * 4 + k]! * (1 - by) + b.colour[k]! * by);
        this.box = this.box ? [Math.min(this.box[0], px), Math.min(this.box[1], py), Math.max(this.box[2], px), Math.max(this.box[3], py)] : [px, py, px, py];
      }
    }
  }

  /** The brush goes to (`x`, `y`). `joined`: it was drawn there from where it was, so the way between is painted
   *  too; false where it lands somewhere else (another part of the picture under the next place on a model). */
  to(x: number, y: number, joined = true) {
    const from = this.last;
    this.last = [x, y];
    if (!from || !joined) return this.dab(x, y);
    const far = Math.hypot(x - from[0], y - from[1]);
    const step = Math.max(1, this.brush.size * SPACING);
    const n = Math.max(1, Math.ceil(far / step));
    for (let k = 1; k <= n; k++) this.dab(from[0] + ((x - from[0]) * k) / n, from[1] + ((y - from[1]) * k) / n);
  }

  /** The part of the picture the stroke covered; null when it covered none. */
  part(): Part | null {
    return this.box ? { x: this.box[0], y: this.box[1], width: this.box[2] - this.box[0] + 1, height: this.box[3] - this.box[1] + 1 } : null;
  }

  /** The picture is as it was before the stroke. */
  takeBack() {
    this.canvas.rgba.set(this.before);
    this.box = null;
    this.last = null;
    this.covered.fill(0);
  }
}
