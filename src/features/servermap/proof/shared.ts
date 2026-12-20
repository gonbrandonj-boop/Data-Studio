// What the proof panels share: their props, the level a dungeon's marks stand on, and drawing a group on the stage while
// a panel is open.
import { useEffect, type RefObject } from "react";
import type { GameViewCounters, ServerMapView } from "../../../lib/api";
import type { MapRef } from "../../../lib/legacy/worldApi";
import type { WorldDoc } from "../../world/mapModel";
import type { DrawnRow } from "../livePlaces";
import type { StageHandle } from "../MapStage";
import type { Floor } from "../shapes";
import type { Drawn } from "../walls/overlay";
import type { RowValues } from "../walls/wallsApi";

export interface ProofProps {
  map: MapRef;
  view: ServerMapView;
  /** The ground; null until it is read. */
  floor: Floor | null;
  handle: RefObject<StageHandle | null>;
  values: RowValues | null;
  /** The client's map with the tab's edits; null without one. */
  doc: WorldDoc | null;
  /** The rows the picture draws a model for now (livePlaces.ts `drawnRows`); null without a client's map. */
  placed: (() => DrawnRow[]) | null;
  /** What the game's own picture last measured of itself, while it is shown (perf/PerfPanel); null: nothing yet. */
  game?: GameViewCounters | null;
}

/** A dungeon's level: the server knows no heights, so marks stand where its areas do (as WallsTools does). */
export function groundOf(view: ServerMapView): number {
  const ys = view.areas.flatMap((a) => (a.box.y0 !== null && Number.isFinite(a.box.y0) ? [a.box.y0] : [])).sort((a, b) => a - b);
  return ys[ys.length >> 1] ?? 0;
}

/** Puts what `make` draws on the stage until it changes or the panel closes; `make` null draws nothing. */
export function useDrawn(handle: RefObject<StageHandle | null>, make: (() => Drawn) | null): void {
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !make) return;
    const d = make();
    stage.scene.add(d.group);
    stage.draw();
    return () => (d.dispose(), stage.draw());
  }, [handle, make]);
}

/** Flies the camera to a place of the map. */
export function flyTo(p: ProofProps, x: number, z: number, around = 32): void {
  p.handle.current?.goTo(x, p.floor?.floor(x, z, Infinity) ?? groundOf(p.view), z, around);
}
