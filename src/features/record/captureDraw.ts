// The icon capture's painting (Direction D v31, `capture27.jsx` `capCompose27`): the backdrop, the model's picture
// over it with its rim light and its shadow, and the result at the size asked for. Canvas work only: what is painted
// and where is captureRules.ts.

import { compassMarks, MASTER, RINGS, sparks, type Backdrop } from "./captureRules.ts";

type Paint = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

/** The backdrop on a square `side` wide: a round glow from a little above and left of the middle, and with `crest`
 *  the compass and the sparks in the backdrop's accent. Measured on the 512 picture and drawn to scale. A clear
 *  backdrop paints nothing. */
export function paintBackdrop(paint: Paint, side: number, b: Backdrop, crest: boolean): void {
  paint.clearRect(0, 0, side, side);
  if (b.clear) return;
  const k = side / MASTER;
  paint.save();
  paint.scale(k, k);
  const glow = paint.createRadialGradient(249, 234, 4, 255, 240, 323);
  glow.addColorStop(0, b.centre);
  glow.addColorStop(0.59, b.mid);
  glow.addColorStop(1, b.edge);
  paint.fillStyle = glow;
  paint.fillRect(0, 0, MASTER, MASTER);
  if (crest) {
    const c = MASTER / 2, marks = compassMarks();
    paint.strokeStyle = paint.fillStyle = `${b.accent}45`;
    paint.lineWidth = 1.35;
    for (const r of RINGS) (paint.beginPath(), paint.arc(c, c, r, 0, Math.PI * 2), paint.stroke());
    paint.beginPath();
    for (const [x1, y1, x2, y2] of marks.ticks) (paint.moveTo(x1, y1), paint.lineTo(x2, y2));
    paint.stroke();
    for (const d of marks.diamonds) {
      paint.beginPath();
      d.forEach(([x, y], i) => (i ? paint.lineTo(x, y) : paint.moveTo(x, y)));
      paint.closePath();
      paint.stroke();
    }
    for (const s of sparks()) {
      paint.beginPath();
      if (s.cross) (paint.moveTo(s.x - s.r * 2.4, s.y), paint.lineTo(s.x + s.r * 2.4, s.y), paint.moveTo(s.x, s.y - s.r * 2.4), paint.lineTo(s.x, s.y + s.r * 2.4), paint.stroke());
      else (paint.arc(s.x, s.y, s.r, 0, Math.PI * 2), paint.fill());
    }
  }
  paint.restore();
}

/** A canvas `side` square holding `rgba` (plain RGBA bytes, `side` x `side`). */
export function canvasOf(rgba: Uint8ClampedArray, side: number): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = c.height = side;
  const image = new ImageData(side, side);
  image.data.set(rgba);
  c.getContext("2d")?.putImageData(image, 0, 0);
  return c;
}

/**
 * The picture at 512: the backdrop, then the model (`drawn`: its framed picture, 512 x 512) with a glow of the
 * backdrop's accent behind it, a dark shadow under it, and once more plainly over both. A clear backdrop gives the
 * model alone, see-through round it, with nothing added.
 */
export function composeMaster(drawn: HTMLCanvasElement, b: Backdrop, crest: boolean): HTMLCanvasElement {
  const out = document.createElement("canvas");
  out.width = out.height = MASTER;
  const paint = out.getContext("2d", { willReadFrequently: true });
  if (!paint) return out;
  paintBackdrop(paint, MASTER, b, crest);
  if (!b.clear) {
    paint.save();
    paint.shadowColor = b.accent;
    paint.shadowBlur = 23;
    paint.drawImage(drawn, 0, 0);
    paint.shadowColor = "#00000099";
    paint.shadowBlur = 8;
    paint.shadowOffsetY = 6;
    paint.drawImage(drawn, 0, 0);
    paint.restore();
  }
  paint.drawImage(drawn, 0, 0);
  return out;
}

/** The 512 picture made `side` square, as plain RGBA bytes. Halved step by step, so a small icon is the mean of the
 *  large picture's pixels and not a few of them picked out. */
export function scaledTo(master: HTMLCanvasElement, side: number): Uint8ClampedArray {
  let from: HTMLCanvasElement = master;
  while (from.width / 2 >= side && from.width > 1) {
    const half = document.createElement("canvas");
    half.width = half.height = from.width / 2;
    const p = half.getContext("2d");
    if (!p) break;
    p.imageSmoothingEnabled = true;
    p.imageSmoothingQuality = "high";
    p.drawImage(from, 0, 0, half.width, half.height);
    from = half;
  }
  const out = document.createElement("canvas");
  out.width = out.height = side;
  const p = out.getContext("2d", { willReadFrequently: true });
  if (!p) return new Uint8ClampedArray(side * side * 4);
  p.imageSmoothingEnabled = true;
  p.imageSmoothingQuality = "high";
  p.drawImage(from, 0, 0, side, side);
  return p.getImageData(0, 0, side, side).data;
}
