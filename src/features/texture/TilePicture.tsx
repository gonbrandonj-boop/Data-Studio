// A texture's own picture on its Files tile (Direction D v31's gallery cell shows the file, not only its kind). Until
// it is read, and where it cannot be drawn, the tile keeps the mark of its kind (`children`), so no tile is ever
// empty and none says a failure the file's Properties say better. Read through tilePeek.ts: a few at a time, kept
// while the client's index and change list stay the same.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api } from "../../lib/api";
import { useChanges } from "../../lib/legacy/changeLists";
import { TILE_SIDE, drawnPixels, tileAlpha, versionOf, type Peek } from "./peekRules";
import { tilePeeks } from "./tilePeek.ts";

const peeks = tilePeeks((archiveId, entry) => api.texturePeek(archiveId, entry, TILE_SIDE));

export function TilePicture({ archiveId, sha, entry, children }: {
  archiveId: number;
  /** The client's index as it is open: an entry's number means a file of that index only. */
  sha: string;
  entry: number;
  /** The mark of the file's kind. */
  children: ReactNode;
}) {
  const rows = useChanges((s) => s[archiveId]?.rows);
  const version = versionOf(sha, rows);
  const of = `${archiveId}|${version}|${entry}`;
  const [got, setGot] = useState<{ of: string; peek: Peek } | null>(null);
  useEffect(() => {
    let live = true;
    const { picture, leave } = peeks.ask(archiveId, version, entry);
    void picture.then((peek) => live && peek && setGot({ of, peek }));
    return () => {
      live = false;
      leave();
    };
  }, [archiveId, version, entry, of]);
  // A tile that comes back into view draws its kept picture at once, with no turn of the mark in between.
  const peek = (got?.of === of ? got.peek : null) ?? peeks.had(archiveId, version, entry);
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const c = canvas.current;
    if (!c || !peek) return;
    c.width = peek.width;
    c.height = peek.height;
    const data = new ImageData(peek.width, peek.height);
    data.data.set(drawnPixels(peek.pixels, tileAlpha(peek.pixels)));
    c.getContext("2d")?.putImageData(data, 0, 0);
  }, [peek]);
  if (!peek) return <>{children}</>;
  // The tile says the file's name itself: the picture adds its size alone.
  return <canvas ref={canvas} data-tile-picture role="img" aria-label={`${peek.fullWidth} × ${peek.fullHeight}`} className="files-tile-picture" style={{ imageRendering: peek.fullWidth <= 64 && peek.fullHeight <= 64 ? "pixelated" : undefined }} />;
}
