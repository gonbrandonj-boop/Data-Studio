// How the edited view is seen (MapStage's `lens`), for the page: read after each picture, and told on only when what
// the page shows of it changed.

import { useEffect, useState, type RefObject } from "react";
import type { StageHandle } from "./MapStage";
import type { Lens } from "./cameraViews.ts";

const SHOWN = ["projection", "view", "walk", "speed"] as const;

/** `on`: the stage has a map. null until then. */
export function useLens(handle: RefObject<StageHandle | null>, on: boolean): Lens | null {
  const [lens, setLens] = useState<Lens | null>(null);
  useEffect(() => {
    const stage = handle.current;
    if (!on || !stage) return setLens(null);
    const read = () => {
      const now = stage.lens;
      setLens((was) => (was && SHOWN.every((k) => was[k] === now[k]) ? was : now));
    };
    read();
    return stage.watch(read);
  }, [handle, on]);
  return lens;
}
