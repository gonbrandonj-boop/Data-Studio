// What a status bar says of the 3D picture: the pictures drawn in the last second, and the last one's triangles and
// draw calls, read about twice a second from three.js's own count (MapStage's `info`). The stage draws only when
// something changed, so a still picture says 0. The game's own Direct3D picture (the game view) reports no frame time
// and no counts to the page (lib/api.ts `GameViewState`, `GameViewInfo`): while it shows, nothing is known and nothing
// is guessed. Off, nothing is read; on, the count is only read: the stage is never made to draw.

import { useEffect, useState, type RefObject } from "react";
import type { StageHandle } from "./MapStage";

/** null: not known. */
export interface StageStats { fps: number | null; triangles: number | null; calls: number | null }
const NONE: StageStats = { fps: null, triangles: null, calls: null };
/** How often the count is read, and over how long the pictures are counted, in ms. */
const EVERY = 500, OVER = 1000;

/** The stage's count of pictures drawn (`frame`) at a time (`at`, ms). */
export interface Reading { at: number; frame: number }

/** `readings` with `now`, without those older than the one the last second is counted from. */
export function readingsWith(readings: readonly Reading[], now: Reading): Reading[] {
  const all = [...readings, now];
  while (all.length > 2 && now.at - all[1]!.at >= OVER) all.shift();
  return all;
}

/** Pictures drawn a second, from the oldest reading to the newest; null with fewer than two, or no time between them. */
export function fpsOf(readings: readonly Reading[]): number | null {
  const first = readings[0], last = readings.at(-1);
  if (!first || !last || last.at <= first.at) return null;
  return Math.round(((last.frame - first.frame) * 1000) / (last.at - first.at));
}

export function useStageStats(handle: RefObject<StageHandle | null>, on: boolean): StageStats {
  const [stats, setStats] = useState(NONE);
  useEffect(() => {
    if (!on) return;
    let stage: StageHandle | null = null, readings: Reading[] = [];
    const show = (next: StageStats) => setStats((was) => (was.fps === next.fps && was.triangles === next.triangles && was.calls === next.calls ? was : next));
    const read = () => {
      const s = handle.current, mine = s?.mode === "studio" ? s : null; // the game's picture says nothing of itself
      if (mine !== stage) [stage, readings] = [mine, []]; // another stage counts from its own start
      if (!mine) return show(NONE);
      readings = readingsWith(readings, { at: performance.now(), frame: mine.info.frame });
      show({ fps: fpsOf(readings), triangles: mine.info.triangles, calls: mine.info.calls });
    };
    read();
    const timer = setInterval(read, EVERY);
    return () => {
      clearInterval(timer);
      setStats(NONE);
    };
  }, [handle, on]);
  return on ? stats : NONE;
}
