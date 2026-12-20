// The client half of a server map's tab: the edits of the client's world\<n>.wld made there (3D moves, its Edit view) are
// kept in the tab's own draft (clientKey), and the tab's Save stages them in the client's change list right after the
// server map's own save. Loaded by the map's tab, and by a table's Save only when such edits are kept.

import { api, errorMessage } from "../../lib/api";
import { clientKey } from "../../lib/drafts";
import { keepChanges } from "../../lib/legacy/editApi";
import { afterSave, inTurn, mapEditApi, markOf, NO_DRAFT, stepOf, type MapDraft } from "../../lib/legacy/mapEditApi";
import type { Say } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { serverStillHolds } from "./halves";
import { logOf, savedOver } from "./tools/gestureLog";

/** Names the .wld of the map tab `tableId` in the store, where Save finds it with the tab behind another. Closing the
 *  table forgets it. */
export function giveHalf(tableId: number, half: { archiveId: number; entry: number; title: string }): void {
  const had = useApp.getState().halves[tableId];
  if (had?.archiveId === half.archiveId && had.entry === half.entry && had.title === half.title) return;
  useApp.setState((s) => ({ halves: { ...s.halves, [tableId]: half } }));
}

export const halfDraft = (tableId: number): MapDraft => (useApp.getState().drafts[clientKey(tableId)] as MapDraft | undefined) ?? NO_DRAFT;

/** Stages the client half's edits of the map tab `tableId` in its client's change list. True: staged, or none kept. */
export async function saveClientHalf(tableId: number, say: Say): Promise<boolean> {
  const key = clientKey(tableId), halfNow = () => useApp.getState().halves[tableId];
  try {
    // Asked in turn, after every edit asked before it: an edit still on its way is saved, not passed over.
    const saved = await inTurn(key, async () => {
      const d = halfDraft(tableId);
      if (!d.ops.length) return null;
      const half = halfNow();
      if (!half) throw new Error("Its client's world file is not known: show the tab, then save again.");
      // Edits the file was never read for cannot be proven against it: said, and never passed over as saved.
      if (!d.base || !d.seen) throw new Error("They were not read on the file yet: show the client's map in this tab, then save again.");
      // An NPC taken out of the middle of the client's list goes only with its server row: asked on the server's map
      // as it is saved, which this save follows (useSave.ts `stage`), so a row put back since holds the save.
      if (d.ops.some((op) => op.op === "removeRow" && op.withServer)) {
        // The server's map as the tab holds it is the one saved only while it has no edit of its own: asked in the
        // store, as it is now.
        if (useApp.getState().tables[tableId]?.state.dirty !== false)
          throw new Error("These edits take an NPC out together with its row of the server's map, and the server's map is not saved yet: save again once it is.");
        const why = serverStillHolds(d.ops, await api.serverMapView(tableId));
        if (why) throw new Error(why);
      }
      const r = await mapEditApi.save(half.archiveId, half.entry, d.name ?? half.title, d.seen, d.base, d.ops, null);
      // The save's step is kept with its edits: Undo steps back over it once no edit of the tab's own is left.
      const left = afterSave(d, stepOf(r));
      useApp.getState().setDraft(key, left, markOf(left));
      // The gestures of both halves among the saved edits go with them (gestureLog.ts).
      savedOver(logOf(tableId), d.ops.length, stepOf(r));
      return r;
    });
    if (!saved) return true;
    if (saved.changes) keepChanges({ ...saved.changes, replaced: [] });
    say("ok", saved.message);
    return true;
  } catch (e) {
    say("error", `${halfNow()?.title ?? "The client's map"} was not saved. Its edits are still in this tab. ${errorMessage(e)}`, "message");
    return false;
  }
}
