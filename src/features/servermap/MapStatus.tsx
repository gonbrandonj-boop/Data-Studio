// The status bar of a server map's 3D page: frames a second, the time and triangles of the picture drawn, how much is
// placed, the ground under the pointer (written by the page as the pointer moves) and whether everything is saved. The
// rest of what is counted (draw calls, instances in view, memory, requests) is in Build > Performance: the bar is as
// wide as the window, and what is not saved must stay in sight.

import type { RefObject } from "react";
import { formatCount } from "../../lib/format";
import { StatusCell } from "../workspace/Workspace";
import type { StageHandle } from "./MapStage";
import { useStageStats } from "./useStageStats";
import { lensWords, speedWords, type Lens } from "./cameraViews.ts";
import type { GameViewCounters } from "../../lib/api";
import { gameStats, useGameRate } from "./perf/gameCounters.ts";

const NOT_KNOWN = "not reported";

export function MapStatus({ handle, on, objects, coords, saved, lens, game }: { handle: RefObject<StageHandle | null>; on: boolean; objects: number; coords: RefObject<HTMLSpanElement | null>; /** What is not saved; "" when all is. */ saved: string; /** How the edited view is seen; null while there is none. */ lens: Lens | null; /** The game's own picture's counters while it is the one shown; null: the studio's picture is. */ game?: GameViewCounters | null }) {
  const studio = useStageStats(handle, on), rate = useGameRate(game);
  // The game's picture says its own: pictures a second by its count of frames, its process's time and its card's.
  const g = game ? gameStats(game) : null, tenth = (ms: number) => Math.round(ms * 10) / 10;
  const stats = g ? { ...studio, fps: rate, cpu: tenth(g.cpu), gpu: g.gpu === null ? null : tenth(g.gpu), triangles: g.triangles } : studio;
  return (
    <>
      <StatusCell name="FPS" title="Pictures drawn in the last second. The picture is drawn when something changes, so a still view draws none">{stats.fps === null ? NOT_KNOWN : formatCount(stats.fps)}</StatusCell>
      <StatusCell name="Objects" title="Everything placed on the map: the client's places and the server's rows">{formatCount(objects)}</StatusCell>
      <StatusCell name="Frame" title="How long the last picture took: the page's work, then the graphics card's where the browser measures it. 60 a second leave 16.7 ms for both. More in Build > Performance">{stats.cpu === null ? NOT_KNOWN : `${stats.cpu.toFixed(1)} ms${stats.gpu === null ? "" : ` + ${stats.gpu.toFixed(1)} ms`}`}</StatusCell>
      <StatusCell name="Triangles" title="Triangles in the last picture drawn">{stats.triangles === null ? NOT_KNOWN : formatCount(stats.triangles)}</StatusCell>
      {lens && <StatusCell name="View" title="How the edited view is seen: the View menu changes it">{lensWords(lens)}</StatusCell>}
      {lens && <StatusCell name="Speed" title="The fly keys' speed: the wheel sets it while the right button is held, and the View menu">{speedWords(lens.speed)}</StatusCell>}
      <StatusCell name="Coordinates" title="The ground under the pointer, in the game's steps: x, height, z"><span ref={coords}>move the pointer over the map</span></StatusCell>
      <StatusCell name="Save status" title={saved ? "Save keeps the server map and the client's map together (Ctrl+S)" : undefined}><span className={saved ? "text-warn" : undefined}>{saved || "All saved"}</span></StatusCell>
    </>
  );
}
