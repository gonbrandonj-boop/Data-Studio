// The stage's saved views as its tools use them: keep the camera as it stands, come back to it, let one go. The views
// themselves are stageViews.ts's, kept per model until the studio is closed.

import { useState, type RefObject } from "react";
import type { ViewportHandle } from "../../components/ModelViewport";
import { keepView, viewSaid, viewsOf, type KeptViews } from "./stageViews.ts";

export interface StageViews {
  kept: KeptViews;
  /** Keeps the camera as it stands in this place; false when nothing is drawn. */
  keep: (slot: number) => boolean;
  /** The camera back where the place has it; false for an empty place. */
  recall: (slot: number) => boolean;
  drop: (slot: number) => void;
}

const PICTURE = 144;

/** `model`: the name stageViews.ts's `viewsKey` gives the model drawn; null while nothing is. */
export function useStageViews(view: RefObject<ViewportHandle | null>, model: string | null, zoom: number | null): StageViews | undefined {
  const [, again] = useState(0);
  if (model === null) return undefined;
  return {
    kept: viewsOf(model),
    keep: (slot) => {
      const at = view.current?.camera() ?? null;
      if (!at) return false;
      keepView(model, slot, { view: at, says: viewSaid(zoom), picture: view.current?.snapshot(PICTURE) ?? null });
      again((n) => n + 1);
      return true;
    },
    recall: (slot) => {
      const v = viewsOf(model)[slot];
      if (!v) return false;
      view.current?.setCamera(v.view);
      return true;
    },
    drop: (slot) => (keepView(model, slot, null), again((n) => n + 1)),
  };
}
