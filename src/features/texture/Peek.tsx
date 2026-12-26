// A texture's small picture in its file's Properties (Direction D v31's quick look). It is read anew for each file
// and keeps nothing open: the texture's editor, when it is open too, is not touched (texture_peek).
import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { PEEK_SIDE, drawnPixels, hasClear, peekOf, peekSaid, type Peek } from "./peekRules";

/** The squares under a see-through picture, in the texture editor's two greys (TextureEditor.tsx checkerPattern). */
const SQUARES = { backgroundColor: "#1d1d22", backgroundImage: "conic-gradient(#2a2a30 25%, transparent 0 50%, #2a2a30 0 75%, transparent 0)", backgroundSize: "16px 16px" } as const;

type Got = { of: string; peek: Peek; clear: boolean } | { of: string; failed: string };

/** Whether the picture is drawn with its alpha: the choice last made, for the next file too. */
let keptAlpha = true;

export function TexturePeek({ archiveId, entry, name }: { archiveId: number; entry: number; name: string }) {
  const of = `${archiveId}:${entry}`;
  const [got, setGot] = useState<Got | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  // As the texture editor starts: with its alpha. Kept from file to file for as long as the studio runs.
  const [alpha, setAlphaNow] = useState(keptAlpha);
  const setAlpha = (to: (was: boolean) => boolean) => setAlphaNow((was) => (keptAlpha = to(was)));
  useEffect(() => {
    let live = true;
    api.texturePeek(archiveId, entry, PEEK_SIDE).then(
      (answer) => {
        if (!live) return;
        const peek = peekOf(answer);
        setGot(peek ? { of, peek, clear: hasClear(peek.pixels) } : { of, failed: "The picture's answer was not a picture." });
      },
      (e: unknown) => live && setGot({ of, failed: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [archiveId, entry, of]);
  const mine = got?.of === of ? got : null;
  const peek = mine && "peek" in mine ? mine.peek : null;
  useEffect(() => {
    const c = canvas.current;
    if (!c || !peek) return;
    c.width = peek.width;
    c.height = peek.height;
    const data = new ImageData(peek.width, peek.height);
    data.data.set(drawnPixels(peek.pixels, alpha));
    c.getContext("2d")?.putImageData(data, 0, 0);
  }, [peek, alpha]);
  if (mine && "failed" in mine) return <p data-texture-peek="failed" role="status" className="mb-3 text-2xs text-text-2">The picture could not be drawn: {mine.failed}</p>;
  return (
    <figure data-texture-peek={peek ? "drawn" : "reading"} aria-busy={!peek || undefined} className="mb-3">
      <div style={SQUARES} className="flex h-[200px] items-center justify-center overflow-hidden rounded-md border border-line">
        {peek ? <canvas ref={canvas} role="img" aria-label={`${name}, ${peekSaid(peek)}`} className="max-h-full max-w-full object-contain" style={{ imageRendering: peek.fullWidth <= 64 && peek.fullHeight <= 64 ? "pixelated" : undefined }} /> : <span role="status" className="text-2xs text-[#9aa3b2]">Reading…</span>}
      </div>
      {peek && mine && "clear" in mine && (
        <figcaption className="mt-1.5 flex items-center gap-2 text-2xs text-text-2 tabular">
          <span className="min-w-0 flex-1">
            {peekSaid(peek)}
            {mine.clear && <span className="text-text-3">{alpha ? " · see-through where the squares show" : " · drawn without its alpha"}</span>}
          </span>
          {mine.clear && (
            <button type="button" data-peek-alpha aria-pressed={alpha} onClick={() => setAlpha((x) => !x)} title={alpha ? "Alpha is on: the picture is drawn with its alpha, as the texture editor starts. Press to see its colours alone" : "Alpha is off: the picture's colours alone. Press to draw it with its alpha"}
              className="shrink-0 rounded-sm border border-line px-1.5 py-0.5 text-2xs font-medium text-text-1 hover:text-text-0 aria-pressed:border-gold/50 aria-pressed:bg-gold/10 aria-pressed:text-text-0">
              Alpha
            </button>
          )}
        </figcaption>
      )}
    </figure>
  );
}
