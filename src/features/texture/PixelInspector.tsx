// The texture viewer's reading of its pixels (Direction D v31's "Texture inspector"): the pixel under the pointer or
// the pinned one with the pixels round it, the level's histogram, and the levels as small pictures. All of it reads
// the level as the studio decoded it (texture/pixels.ts); nothing here changes the texture.
import { Check, Copy, Pin, PinOff } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button, IconButton, cx } from "../../components/ui/primitives";
import { useTheme } from "../../lib/useTheme.ts";
import { useApp } from "../../stores/app";
import { around, barOf, hexOf, histogramOf, levelName, pixelAt, shareOf, type Pixels } from "./pixels";

/** How many pixels are shown each way from the one read, and how large each is drawn. */
const RADIUS = 5;
const CELL = 10;
const SIDE = (RADIUS * 2 + 1) * CELL;

/** The pixels round the one read, each drawn as a square; a clear pixel shows the checker under it, and a place
 *  outside the level is left empty. The one read has a ring. */
function Around({ level, x, y }: { level: Pixels; x: number; y: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = ref.current?.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, SIDE, SIDE);
    around(level, x, y, RADIUS).forEach((p, i) => {
      if (!p) return;
      const cx0 = (i % (RADIUS * 2 + 1)) * CELL;
      const cy0 = Math.floor(i / (RADIUS * 2 + 1)) * CELL;
      if (p[3] < 255) {
        ctx.fillStyle = "#2a2a30";
        ctx.fillRect(cx0, cy0, CELL, CELL);
        ctx.fillStyle = "#1d1d22";
        ctx.fillRect(cx0, cy0, CELL / 2, CELL / 2);
        ctx.fillRect(cx0 + CELL / 2, cy0 + CELL / 2, CELL / 2, CELL / 2);
      }
      ctx.fillStyle = `rgb(${p[0]} ${p[1]} ${p[2]} / ${p[3] / 255})`;
      ctx.fillRect(cx0, cy0, CELL, CELL);
    });
    const c = RADIUS * CELL;
    ctx.lineWidth = 1;
    ctx.strokeStyle = "#000";
    ctx.strokeRect(c - 0.5, c - 0.5, CELL + 1, CELL + 1);
    ctx.strokeStyle = "#fff";
    ctx.strokeRect(c + 0.5, c + 0.5, CELL - 1, CELL - 1);
  }, [level, x, y]);
  return <canvas ref={ref} width={SIDE} height={SIDE} className="texture-around" aria-hidden />;
}

export interface Read {
  x: number;
  y: number;
}

/** One pixel in words: where it is, its colour as a style sheet writes it, and its four values. `pinned`: it stays
 *  while the pointer moves; `at` null: nothing is read. */
export function PixelInspector({ level, at, pinned, onUnpin, caption }: { level: Pixels | null; at: Read | null; pinned: boolean; onUnpin: () => void; caption: string }) {
  const toast = useApp((s) => s.toast);
  const rgba = level && at ? pixelAt(level, at.x, at.y) : null;
  const hex = rgba ? hexOf(rgba) : null;
  return (
    <section aria-label="Pixel inspector">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <h3 className="mb-0!">Pixel inspector</h3>
        <Button
          icon={pinned ? PinOff : Pin}
          aria-pressed={pinned}
          disabled={!pinned}
          title={pinned ? "Let the pixel go: the pointer is read again (P)" : "Click the picture, or press P on it, to keep one pixel while the pointer moves"}
          className={cx("h-6! px-2! text-2xs!", pinned && "border-gold/60! bg-bg-4! text-gold!")}
          onClick={onUnpin}
        >
          {pinned ? "Pinned" : "Not pinned"}
        </Button>
      </div>
      {level && at && rgba && hex ? (
        <div className="flex gap-3">
          <Around level={level} x={at.x} y={at.y} />
          <div className="min-w-0 flex-1">
            <div className="font-mono text-xs text-text-1 tabular" aria-live="off">
              <span className="text-text-3">X</span> <b className="font-semibold text-text-0">{at.x}</b> <span className="ml-2 text-text-3">Y</span> <b className="font-semibold text-text-0">{at.y}</b>
            </div>
            <div className="mt-2 flex items-center gap-2">
              <span aria-hidden className="texture-chip" style={{ backgroundColor: `rgb(${rgba[0]} ${rgba[1]} ${rgba[2]} / ${rgba[3] / 255})` }} />
              <span className="min-w-0 flex-1 truncate font-mono text-xs font-semibold text-text-0" title={hex} data-selectable>{hex}</span>
              <IconButton
                icon={Copy}
                label={`Copy ${hex}`}
                className="h-6! w-6!"
                onClick={() => void navigator.clipboard.writeText(hex).then(() => toast("ok", `${hex} is on the clipboard`), () => toast("error", `${hex} could not be copied: the clipboard did not take it`))}
              />
            </div>
            <dl className="texture-values mt-2.5" aria-label="The pixel's values, 0 to 255">
              {(["R", "G", "B", "A"] as const).map((c, i) => (
                <div key={c}>
                  <dt data-channel={c}>{c}</dt>
                  <dd>{rgba[i]}</dd>
                </div>
              ))}
            </dl>
          </div>
        </div>
      ) : (
        <p className="text-xs leading-relaxed text-text-2">Move the pointer over the picture to read a pixel. Click it, or press P, to keep it while the pointer moves; the arrow keys then move it one pixel at a time.</p>
      )}
      <p className="mt-2.5 text-2xs text-text-3">{caption}</p>
    </section>
  );
}

/** How the level's values are spread: each colour channel a line over its 256 values, by the square root of the
 *  count. Under it, how much of the level is fully opaque and fully clear. Every pixel is counted. */
export function HistogramPanel({ level }: { level: Pixels | null }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const h = useMemo(() => (level ? histogramOf(level) : null), [level]);
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth, height = canvas.clientHeight;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, height);
    if (!h) return;
    const css = getComputedStyle(document.documentElement);
    const lines: [Uint32Array, string][] = [
      [h.r, css.getPropertyValue("--color-err").trim() || "#f66"],
      [h.g, css.getPropertyValue("--color-ok").trim() || "#6c6"],
      [h.b, css.getPropertyValue("--color-info").trim() || "#69f"],
    ];
    for (const [bins, colour] of lines) {
      ctx.beginPath();
      for (let v = 0; v < 256; v++) {
        const x = (v / 255) * (w - 1) + 0.5;
        const y = height - 1 - barOf(bins[v]!, h.most) * (height - 3);
        if (v === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = colour;
      ctx.lineWidth = 1.1;
      ctx.stroke();
      ctx.lineTo(w - 0.5, height);
      ctx.lineTo(0.5, height);
      ctx.closePath();
      ctx.globalAlpha = 0.1;
      ctx.fillStyle = colour;
      ctx.fill();
      ctx.globalAlpha = 1;
    }
  }, [h, theme]);
  return (
    <section aria-label="Histogram">
      <div className="mb-2 flex items-baseline justify-between gap-2">
        <h3 className="mb-0!">Histogram</h3>
        <span className="text-2xs text-text-3" title="Red, green and blue, each over its values 0 to 255; a line's height is the square root of how many pixels hold the value, so a level that is mostly one colour still shows the rest">RGB · √ count</span>
      </div>
      <canvas ref={ref} className="texture-histogram" role="img" aria-label={h ? `Histogram of ${h.total.toLocaleString("en-US")} pixels: ${shareOf(h.opaque, h.total)} fully opaque, ${shareOf(h.clear, h.total)} fully clear` : "Histogram: the level is being decoded"} />
      <div className="mt-1 flex justify-between font-mono text-2xs text-text-3 tabular" aria-hidden>
        <span>0</span>
        <span>128</span>
        <span>255</span>
      </div>
      <div className="mt-2 flex justify-between text-xs text-text-2">
        <span title="Pixels whose alpha is 255">
          Opaque <b className="ml-1 font-semibold text-text-0 tabular">{h ? shareOf(h.opaque, h.total) : "…"}</b>
        </span>
        <span title="Pixels whose alpha is 0">
          Clear <b className="ml-1 font-semibold text-text-0 tabular">{h ? shareOf(h.clear, h.total) : "…"}</b>
        </span>
      </div>
    </section>
  );
}

/** Above this many pixels a level's small picture is drawn only once the level itself was decoded for the view: a
 *  base of 2048 x 2048 is 16 MB of pixels, too much to fetch for a picture 40 wide. */
const MOST_FOR_THUMB = 1024 * 1024;
const THUMB = 40;

function LevelThumb({ fetch, n, size, shown }: { fetch: (n: number) => Promise<Pixels>; n: number; size: [number, number]; shown: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [drawn, setDrawn] = useState(false);
  const wanted = shown || size[0] * size[1] <= MOST_FOR_THUMB;
  useEffect(() => {
    if (!wanted) {
      // A large level that is not shown has no picture: one drawn for an earlier texture must not stay.
      ref.current?.getContext("2d")?.clearRect(0, 0, THUMB, THUMB);
      setDrawn(false);
      return;
    }
    let live = true;
    void fetch(n).then(
      (level) => {
        const ctx = ref.current?.getContext("2d");
        if (!live || !ctx) return;
        const from = document.createElement("canvas");
        from.width = level.width;
        from.height = level.height;
        from.getContext("2d")?.putImageData(new ImageData(new Uint8ClampedArray(level.rgba), level.width, level.height), 0, 0);
        const k = Math.min(THUMB / level.width, THUMB / level.height);
        const w = Math.max(1, level.width * k), h = Math.max(1, level.height * k);
        ctx.clearRect(0, 0, THUMB, THUMB);
        // A small level is shown pixel by pixel, as it is; a large one is smoothed down.
        ctx.imageSmoothingEnabled = k < 1;
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(from, (THUMB - w) / 2, (THUMB - h) / 2, w, h);
        setDrawn(true);
      },
      () => live && setDrawn(false), // the view says why a level does not decode; its tile stays plain
    );
    return () => void (live = false);
  }, [fetch, n, wanted]);
  return <canvas ref={ref} width={THUMB} height={THUMB} className={cx("texture-thumb", !drawn && "opacity-40")} aria-hidden />;
}

/** The texture's levels as small pictures: the base, then each smaller copy, with its size and whether the file
 *  holds it or the studio made it for the preview. The one on screen is the selection. */
export function LevelList({ levels, fileLevels, level, onLevel, fetch }: { levels: readonly [number, number][]; fileLevels: number; level: number; onLevel: (n: number) => void; fetch: (n: number) => Promise<Pixels> }) {
  return (
    <ul className="texture-levels" aria-label="Levels">
      {levels.map(([w, h], n) => (
        <li key={n}>
          <button type="button" aria-pressed={n === level} aria-label={`${levelName(n)}, level ${n}: ${w} by ${h}, ${n < fileLevels ? "stored in the file" : "made for the preview"}`} onClick={() => onLevel(n)}>
            <LevelThumb fetch={fetch} n={n} size={[w, h]} shown={n === level} />
            <span className="min-w-0 flex-1">
              <b>{levelName(n)}</b>
              <small className="tabular">
                {w} × {h}
              </small>
            </span>
            <small className={cx(n < fileLevels ? "text-text-2" : "text-text-3")}>{n < fileLevels ? "file" : "generated"}</small>
            <Check size={14} className={cx("shrink-0 text-gold", n !== level && "invisible")} aria-hidden />
          </button>
        </li>
      ))}
    </ul>
  );
}
