// A picture of a model for an icon: what a 3D view drew, cut to the model and made a small square. No drawing and no
// app state here: the view renders, this module only counts (tests/ui/iconPicture.test.ts).

/** The side of the square a model's view sends for an icon; the studio makes it the icon's own size in its sheet
 *  (icon_sheet.rs `MAX_VIEW_SIDE` is the most it takes). */
export const VIEW_SIDE = 128;
/** The part of the square left clear on every side of the model. */
export const MARGIN = 1 / 16;
/** The most of the square that is left clear on a side: the model is then half the square. */
export const MOST_MARGIN = 1 / 4;
/** Alpha under this is nothing drawn. */
const CLEAR = 1 / 510;

export interface Box { x: number; y: number; width: number; height: number }

/** The pixels of a `width` wide RGBA picture that are not clear, as one box; null when all are. `one`: full alpha. */
export function drawnBox(pixels: ArrayLike<number>, width: number, one: number): Box | null {
  let left = width, right = -1, top = -1, bottom = -1;
  for (let i = 3, at = 0; i < pixels.length; i += 4, at++) {
    if (pixels[i]! / one < CLEAR) continue;
    const x = at % width, y = (at - x) / width;
    if (x < left) left = x;
    if (x > right) right = x;
    if (top < 0) top = y;
    bottom = y;
  }
  return right < 0 ? null : { x: left, y: top, width: right - left + 1, height: bottom - top + 1 };
}

/** A linear colour value (0 to 1) as the byte a picture file holds (sRGB). */
export function srgbByte(linear: number): number {
  const v = Math.min(1, Math.max(0, linear));
  return Math.round(255 * (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055));
}

/** How much of the source pixel `at` the span `from` to `to` covers. */
const covered = (at: number, from: number, to: number) => Math.min(at + 1, to) - Math.max(at, from);

/**
 * What is drawn in `pixels` as a `side` x `side` picture of plain sRGB RGBA bytes: cut to it, in the middle, its longer
 * side filling the square but for the margin (`margin` of the side left clear on every side). `pixels` is as a 3D view renders it: `width` x `height`, rows top down,
 * linear colour already multiplied by its alpha, each value 0 to `one`. Every pixel of the answer is the mean of the
 * view's pixels under it, so a clear pixel's black does not darken the model's rim. Null when nothing is drawn.
 */
export function squareOf(pixels: ArrayLike<number>, width: number, height: number, one: number, side: number, margin: number = MARGIN): Uint8ClampedArray | null {
  if (width < 1 || height < 1 || side < 1 || pixels.length !== width * height * 4) return null;
  const box = drawnBox(pixels, width, one);
  if (!box) return null;
  const room = Math.min(Math.max(margin, 0), MOST_MARGIN);
  const scale = (side * (1 - 2 * room)) / Math.max(box.width, box.height);
  return meanOf(pixels, width, one, box, side, scale, (side - box.width * scale) / 2, (side - box.height * scale) / 2);
}

/**
 * The middle square of `pixels` as a `side` x `side` picture, as it is framed: nothing is cut to the model and
 * nothing is moved (the icon capture's frame, where the framing is the user's own). Same pixels in and out as
 * `squareOf`. Null when the picture has no size; a picture with nothing drawn is all clear.
 */
export function frameOf(pixels: ArrayLike<number>, width: number, height: number, one: number, side: number): Uint8ClampedArray | null {
  if (width < 1 || height < 1 || side < 1 || pixels.length !== width * height * 4) return null;
  const across = Math.min(width, height);
  const box = { x: Math.floor((width - across) / 2), y: Math.floor((height - across) / 2), width: across, height: across };
  return meanOf(pixels, width, one, box, side, side / across, 0, 0);
}

/** `box` of the view's pixels drawn `scale` times as large with its corner at `left`, `top` of a `side` square. */
function meanOf(pixels: ArrayLike<number>, width: number, one: number, box: Box, side: number, scale: number, left: number, top: number): Uint8ClampedArray {
  const out = new Uint8ClampedArray(side * side * 4);
  const [x1, y1] = [box.x + box.width, box.y + box.height];
  for (let y = 0; y < side; y++) {
    const fromY = box.y + (y - top) / scale, toY = box.y + (y + 1 - top) / scale;
    for (let x = 0; x < side; x++) {
      const fromX = box.x + (x - left) / scale, toX = box.x + (x + 1 - left) / scale;
      let r = 0, g = 0, b = 0, a = 0;
      for (let sy = Math.max(box.y, Math.floor(fromY)); sy < Math.min(y1, Math.ceil(toY)); sy++) {
        const tall = covered(sy, fromY, toY);
        for (let sx = Math.max(box.x, Math.floor(fromX)); sx < Math.min(x1, Math.ceil(toX)); sx++) {
          const part = tall * covered(sx, fromX, toX);
          const i = (sy * width + sx) * 4;
          r += pixels[i]! * part, g += pixels[i + 1]! * part, b += pixels[i + 2]! * part, a += pixels[i + 3]! * part;
        }
      }
      const alpha = a / one / ((toX - fromX) * (toY - fromY));
      if (alpha < CLEAR) continue;
      const o = (y * side + x) * 4;
      out[o] = srgbByte(r / a), out[o + 1] = srgbByte(g / a), out[o + 2] = srgbByte(b / a), out[o + 3] = Math.round(Math.min(1, alpha) * 255);
    }
  }
  return out;
}

/** The sides a picture file of a model's view is saved at (view_png.rs takes up to 512). */
export const PNG_SIDES = [16, 32, 48, 64, 128, 256, 512] as const;
/** How the model is cut: to its edge, with the room an icon has, or with room to spare. */
export const PNG_CROPS = [
  { name: "tight", label: "To the model's edge", margin: 0 },
  { name: "icon", label: "A little room around it", margin: MARGIN },
  { name: "wide", label: "Room to spare", margin: 1 / 6 },
] as const;
export type PngCrop = (typeof PNG_CROPS)[number]["name"];

/** The name offered for the picture of the file `title` (a path in a client): its last part, ending in .png. */
export function pngName(title: string, side: number): string {
  const last = title.split(/[\\/]/).pop() ?? "";
  const stem = last.replace(/\.[^.]*$/, "").replace(/[<>:"|?*\x00-\x1f]/g, "_").trim();
  return `${stem || "model"}_${side}.png`;
}

/** What a `side` x `side` picture of RGBA bytes holds: how many pixels are clear, partly see-through and solid. */
export function alphaOf(picture: ArrayLike<number>): { clear: number; partly: number; solid: number } {
  const out = { clear: 0, partly: 0, solid: 0 };
  for (let i = 3; i < picture.length; i += 4) {
    const a = picture[i]!;
    if (a === 0) out.clear++;
    else if (a === 255) out.solid++;
    else out.partly++;
  }
  return out;
}

/** What was written, as view_png.rs answers it. */
export interface ViewSaved { bytes: number; side: number; clear: number; partly: number }

/** What was saved, in a sentence. */
export function savedWords(file: string, s: ViewSaved): string {
  const all = s.side * s.side;
  const n = (v: number) => v.toLocaleString("en-US");
  return `Saved ${file}: ${s.side}x${s.side} pixels, ${n(s.bytes)} bytes. ${n(s.clear)} of ${n(all)} pixels are clear and ${n(s.partly)} at the model's rim are partly see-through.`;
}
