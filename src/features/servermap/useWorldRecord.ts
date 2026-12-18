// Keeps a map tab's history (worldApi.record): once when the tab opens, and each time the tab goes from unsaved work to
// none, which a Save does. A record with nothing changed adds nothing, so an Undo back to what was saved adds nothing.

import { useEffect, useRef } from "react";
import { errorMessage } from "../../lib/api";
import { clientKey } from "../../lib/drafts";
import { worldApi, type MapRef } from "../../lib/legacy/worldApi";
import { useApp } from "../../stores/app";
import { RECORDED } from "./proof/proofApi";

export function useWorldRecord(map: MapRef | null): void {
  const unsaved = useApp((s) => (map ? !!s.tables[map.tableId]?.state.dirty || !!s.pending[clientKey(map.tableId)] : false));
  const key = map && `${map.tableId}:${map.archiveId}:${map.entry}`;
  const was = useRef<{ key: string | null; unsaved: boolean } | null>(null);
  useEffect(() => {
    const before = was.current;
    was.current = { key, unsaved };
    if (!map || unsaved || (before && before.key === key && !before.unsaved)) return;
    // The proof tools read the walked mark again.
    worldApi.record(map).then((r) => {
      if (r.note) useApp.getState().toast("warn", r.note);
      window.dispatchEvent(new Event(RECORDED));
    }, (e: unknown) => useApp.getState().toast("warn", `The map's history was not kept: ${errorMessage(e)}`));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, unsaved]);
}
