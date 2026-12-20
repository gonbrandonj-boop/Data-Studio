// What the studio's history memory holds of the saves Undo can step back over (map_edit_steps.rs), read while the
// History panel is shown and again whenever the tab's own saves change or the memory did (mapEditApi.ts
// `memoryChanged`: a save, a step back, its size set). A save of the tab's that the memory let go
// (later saves needed its room) is forgotten by the tab in its turn, with the saves before it: Undo then stops where
// it really stops, and the panel says so before the user tries.

import { useEffect, useState } from "react";
import { errorMessage } from "../../lib/api";
import { inTurn, mapEditApi, markOf, onMemoryChanged, withoutSteps, type HistoryHeld, type MapDraft } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";

/** `on`: the panel is shown. `tabKey`: where the tab keeps its edits of the client's map. Null until read, and when the
 *  reading failed (`why` then says it). */
export function useHistoryHeld(on: boolean, tabKey: string | null, draft: MapDraft | null): { held: HistoryHeld | null; why: string | null } {
  const [held, setHeld] = useState<HistoryHeld | null>(null);
  const [why, setWhy] = useState<string | null>(null);
  const steps = (draft?.past ?? []).map((s) => s.step).join(",");
  // Read again when the memory changed: its size was set, or a save (another tab's too: it may have needed this
  // one's room) or a step back went through.
  const [told, setTold] = useState(0);
  useEffect(() => onMemoryChanged(() => setTold((n) => n + 1)), []);
  useEffect(() => {
    if (!on) return;
    let live = true;
    const asked = steps ? steps.split(",").map(Number) : [];
    mapEditApi.historyHeld(asked).then(
      (h) => {
        if (!live) return;
        setHeld(h);
        setWhy(null);
        // The memory lets the oldest go first: of the tab's own, the ones not kept are its oldest.
        const gone = asked.slice(0, Math.max(0, asked.length - (h.kept ?? 0)));
        if (!tabKey || gone.length === 0) return;
        void inTurn(tabKey, async () => {
          const now = useApp.getState().drafts[tabKey] as MapDraft | undefined;
          const left = now ? withoutSteps(now, gone) : now;
          if (now && left && left !== now) useApp.getState().setDraft(tabKey, left, markOf(left));
        });
      },
      (e: unknown) => {
        if (!live) return;
        setHeld(null);
        setWhy(errorMessage(e));
      },
    );
    return () => {
      live = false;
    };
  }, [on, steps, tabKey, told]);
  return { held: on ? held : null, why: on ? why : null };
}
