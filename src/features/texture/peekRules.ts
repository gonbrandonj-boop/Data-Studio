// A texture's small picture as the backend answers it (texture_peek, src-tauri commands/textures.rs): four
// little-endian u32s, then RGBA. What is read here is checked before it is drawn: a short or odd answer draws nothing.

export interface Peek { width: number; height: number; fullWidth: number; fullHeight: number; pixels: Uint8ClampedArray }

/** The longer side asked for: twice the widest the Properties draw it, for a sharp picture on a dense screen. */
export const PEEK_SIDE = 512;
/** The longer side asked for a Files tile: its art is 104 high and about as wide, drawn sharp on a dense screen. */
export const TILE_SIDE = 160;
/** A tile draws a picture with its alpha only when at least this share of it is solid enough to be seen: a texture
 *  whose alpha is a gloss or a mask and no see-through (a weapon's, for one) would else be an empty tile. */
export const TILE_SOLID_SHARE = 0.1, TILE_SOLID_ALPHA = 128;
/** Whether a tile draws the picture with its alpha (see `TILE_SOLID_SHARE`). The answer is never changed. */
export function tileAlpha(pixels: Uint8ClampedArray): boolean {
  let solid = 0;
  for (let i = 3; i < pixels.length; i += 4) if (pixels[i]! >= TILE_SOLID_ALPHA) solid++;
  return solid * 4 >= pixels.length * TILE_SOLID_SHARE;
}
/** What a tile's picture was read under: the client's index and the changes that wait in it, by their numbers. A file
 *  given new bytes (a Replace, an Import over it, a table kept: src-tauri legacy/changes.rs `stage` drops the older
 *  change of that file and stages one with a new number) is another version, and so is a change taken back, so a
 *  picture of the bytes before is never shown for the bytes after; a list read again as it was (the page shown
 *  again) is the same version and reads nothing anew. */
export const versionOf = (sha: string, rows: readonly { id: number }[] | undefined): string =>
  // A list not read yet is a version of its own: what was pictured before it was read may be bytes that wait, and
  // must not be taken later for the client's own once every change is taken back (an empty list).
  `${sha}:${rows ? rows.map((r) => r.id).join(".") : "?"}`;
/** The picture made to fit `most` on its longer side, by halving (each pixel the mean of four): the backend answers
 *  the smallest level that is at least as large as asked, which is up to twice that, and a texture with one level
 *  whole. The colours are averaged as they are, apart from the alpha, since a tile may draw them without it. */
export function fitted(peek: Peek | null, most: number): Peek | null {
  let p = peek;
  while (p && Math.max(p.width, p.height) > most) p = halved(p);
  return p;
}
function halved(p: Peek): Peek {
  const width = Math.max(1, p.width >> 1), height = Math.max(1, p.height >> 1);
  const pixels = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    const y0 = Math.min(y * 2, p.height - 1), y1 = Math.min(y * 2 + 1, p.height - 1);
    for (let x = 0; x < width; x++) {
      const x0 = Math.min(x * 2, p.width - 1), x1 = Math.min(x * 2 + 1, p.width - 1);
      const a = (y0 * p.width + x0) * 4, b = (y0 * p.width + x1) * 4, c = (y1 * p.width + x0) * 4, d = (y1 * p.width + x1) * 4, to = (y * width + x) * 4;
      for (let k = 0; k < 4; k++) pixels[to + k] = (p.pixels[a + k]! + p.pixels[b + k]! + p.pixels[c + k]! + p.pixels[d + k]! + 2) >> 2;
    }
  }
  return { ...p, width, height, pixels };
}
/** The largest side taken: a texture with one level only answers whole. */
const MOST = 8192;

/** The answer read, or null when it is not a picture: no size, a side of zero or past the largest, or fewer or more
 *  bytes than its size says. */
export function peekOf(answer: ArrayBuffer): Peek | null {
  if (answer.byteLength < 16) return null;
  const head = new DataView(answer, 0, 16);
  const [width, height, fullWidth, fullHeight] = [0, 4, 8, 12].map((at) => head.getUint32(at, true)) as [number, number, number, number];
  if (width < 1 || height < 1 || width > MOST || height > MOST || fullWidth < width || fullHeight < height) return null;
  if (answer.byteLength !== 16 + width * height * 4) return null;
  return { width, height, fullWidth, fullHeight, pixels: new Uint8ClampedArray(answer, 16) };
}

/** The picture's size in words: its own, and the smaller one drawn when that differs. */
export function peekSaid(p: Pick<Peek, "width" | "height" | "fullWidth" | "fullHeight">): string {
  const full = `${p.fullWidth} × ${p.fullHeight}`;
  return p.width === p.fullWidth && p.height === p.fullHeight ? full : `${full}, shown from its ${p.width} × ${p.height} level`;
}

/** The pixels as they are drawn: as the file has them, or every one solid when its alpha is left out (a texture
 *  whose alpha is no see-through, a weapon's for one, is then seen whole). The answer is never changed. */
export function drawnPixels(pixels: Uint8ClampedArray, alpha: boolean): Uint8ClampedArray {
  if (alpha) return pixels;
  const out = new Uint8ClampedArray(pixels);
  for (let i = 3; i < out.length; i += 4) out[i] = 255;
  return out;
}

/** Whether any pixel is see-through: the picture then says so, since the checker under it is not part of it. */
export function hasClear(pixels: Uint8ClampedArray): boolean {
  for (let i = 3; i < pixels.length; i += 4) if (pixels[i] !== 255) return true;
  return false;
}
