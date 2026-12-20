// What the game's own picture says of itself (lib/api.ts `GameViewCounters`: measured in the tool that draws it, about
// twice a second while it draws), in the Performance window's and the status bar's own units. Pure but for the hook.
import { useEffect, useRef, useState } from "react";
import type { GameViewCounters } from "../../../lib/api";
import { fpsOf, type Reading } from "../useStageStats.ts";

/** After this long with no counters the game's picture is standing still: it draws when something changes. */
export const STILL_AFTER = 1500;

/** The game's counters as the page shows them: milliseconds for times, null for what the tool did not measure. */
export interface GameStats { cpu: number; gpu: number | null; calls: number; shown: number; instances: number; triangles: number; textures: number; textureBytes: number; meshBytes: number; pick: number | null }
export function gameStats(c: GameViewCounters): GameStats {
  return {
    cpu: c.frame_us / 1000, gpu: c.gpu_us === undefined ? null : c.gpu_us / 1000, calls: c.draw_calls, shown: c.instances_drawn, instances: c.instances,
    triangles: c.triangles_drawn, textures: c.textures, textureBytes: c.texture_bytes, meshBytes: c.mesh_bytes, pick: c.pick_us === undefined ? null : c.pick_us / 1000,
  };
}

/** The pictures a second between two of the tool's counters, by its own count of frames; null when `now` is not after
 *  `before` in the same start (the tool counts from 0 again when it starts again), and when the picture stood still
 *  between them (`STILL_AFTER`): the first frames after a rest are not spread over the rest. */
export function gameRate(before: (Reading & { start: number }) | null, now: Reading & { start: number }): number | null {
  if (!before || before.start !== now.start || now.frame < before.frame || now.at - before.at > STILL_AFTER) return null;
  return fpsOf([before, now]);
}

/** The game's pictures a second: from one arrival of `counters` to the next, 0 once none came for `STILL_AFTER`, null
 *  until two came. */
export function useGameRate(counters: GameViewCounters | null | undefined): number | null {
  const [rate, setRate] = useState<number | null>(null), last = useRef<(Reading & { start: number }) | null>(null);
  useEffect(() => {
    if (!counters) return void ((last.current = null), setRate(null));
    const now = { at: performance.now(), frame: counters.seq, start: counters.start }, was = last.current, said = gameRate(was, now);
    // A line after a pick is of the same frame: it is no news of how fast the picture is drawn.
    if (!was || was.start !== now.start || now.frame !== was.frame) last.current = now;
    // Another start's rate is not this one's: nothing is said until two of its own came.
    if (was && was.start !== now.start) setRate(null);
    else if (said !== null && said > 0) setRate(said);
    const still = setTimeout(() => setRate(0), STILL_AFTER);
    return () => clearTimeout(still);
  }, [counters]);
  return rate;
}
