// What a status bar says of the 3D picture: the pictures drawn in the last second, and the last one's triangles, draw
// calls, times and instances, read about twice a second from the stage's own count (MapStage's `info`, three.js's). The stage draws only when
// something changed, so a still picture says 0. While the game's own Direct3D picture (the game view) shows, the
// stage's count is of a picture that is not drawn, so nothing of it is said: the game's picture says its own
// (lib/api.ts `GameViewCounters`, perf/gameCounters.ts). Off, nothing is read; on, the count is only read: the stage is
// never made to draw.

import { useEffect, useState, type RefObject } from "react";
import type { StageHandle } from "./MapStage";

/** null: not known. `cpu`, `gpu`: the last picture's time on the page and on the graphics card, in milliseconds;
 *  `shown` of `instances`: the placed models in view (perf/stageInfo.ts). */
export interface StageStats { fps: number | null; triangles: number | null; calls: number | null; cpu: number | null; gpu: number | null; shown: number | null; instances: number | null; textures: number | null; geometries: number | null }
const NONE: StageStats = { fps: null, triangles: null, calls: null, cpu: null, gpu: null, shown: null, instances: null, textures: null, geometries: null };
const KEYS = Object.keys(NONE) as (keyof StageStats)[];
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
    const show = (next: StageStats) => setStats((was) => (KEYS.every((k) => was[k] === next[k]) ? was : next));
    const read = () => {
      const s = handle.current, mine = s?.mode === "studio" ? s : null; // the game's picture says its own (perf/gameCounters.ts)
      if (mine !== stage) [stage, readings] = [mine, []]; // another stage counts from its own start
      if (!mine) return show(NONE);
      readings = readingsWith(readings, { at: performance.now(), frame: mine.info.frame });
      const i = mine.info, tenth = (ms: number) => Math.round(ms * 10) / 10;
      // Nothing drawn yet: its counts are of no picture.
      if (i.frame === 0) return show({ ...NONE, fps: fpsOf(readings) });
      show({ fps: fpsOf(readings), triangles: i.triangles, calls: i.calls, cpu: tenth(i.cpu), gpu: i.gpu === null ? null : tenth(i.gpu), shown: i.shown, instances: i.instances, textures: i.textures, geometries: i.geometries });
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
