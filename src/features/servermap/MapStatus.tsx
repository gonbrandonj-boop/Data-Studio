// The status bar of a server map's 3D page: frames a second and triangles of the picture drawn, how much is placed,
// the ground under the pointer (written by the page as the pointer moves) and whether everything is saved.

import type { RefObject } from "react";
import { formatCount } from "../../lib/format";
import { StatusCell } from "../workspace/Workspace";
import type { StageHandle } from "./MapStage";
import { useStageStats } from "./useStageStats";
import { lensWords, speedWords, type Lens } from "./cameraViews.ts";

const NOT_KNOWN = "not reported";

export function MapStatus({ handle, on, objects, coords, saved, lens }: { handle: RefObject<StageHandle | null>; on: boolean; objects: number; coords: RefObject<HTMLSpanElement | null>; /** What is not saved; "" when all is. */ saved: string; /** How the edited view is seen; null while there is none. */ lens: Lens | null }) {
  const stats = useStageStats(handle, on);
  return (
    <>
      <StatusCell name="FPS" title="Pictures drawn in the last second. The picture is drawn when something changes, so a still view draws none">{stats.fps === null ? NOT_KNOWN : formatCount(stats.fps)}</StatusCell>
      <StatusCell name="Objects" title="Everything placed on the map: the client's places and the server's rows">{formatCount(objects)}</StatusCell>
      <StatusCell name="Triangles" title="Triangles in the last picture drawn">{stats.triangles === null ? NOT_KNOWN : formatCount(stats.triangles)}</StatusCell>
      {lens && <StatusCell name="View" title="How the edited view is seen: the View menu changes it">{lensWords(lens)}</StatusCell>}
      {lens && <StatusCell name="Speed" title="The fly keys' speed: the wheel sets it while the right button is held, and the View menu">{speedWords(lens.speed)}</StatusCell>}
      <StatusCell name="Coordinates" title="The ground under the pointer, in the game's steps: x, height, z"><span ref={coords}>move the pointer over the map</span></StatusCell>
      <StatusCell name="Save status" title={saved ? "Save keeps the server map and the client's map together (Ctrl+S)" : undefined}><span className={saved ? "text-warn" : undefined}>{saved || "All saved"}</span></StatusCell>
    </>
  );
}
