// The client half of a server map's tab: the edits of the client's world\<n>.wld made there (3D moves, its Edit view) are
// kept in the tab's own draft (clientKey), and the tab's Save stages them in the client's change list right after the
// server map's own save. Loaded by the map's tab, and by a table's Save only when such edits are kept.

import { errorMessage } from "../../lib/api";
import { clientKey } from "../../lib/drafts";
import { keepChanges } from "../../lib/legacy/editApi";
import { inTurn, mapEditApi, markOf, NO_DRAFT, type MapDraft } from "../../lib/legacy/mapEditApi";
import type { Say } from "../../lib/savers";
import { useApp } from "../../stores/app";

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
  const key = clientKey(tableId), half = useApp.getState().halves[tableId];
  if (!halfDraft(tableId).ops.length) return true;
  if (!half) return say("warn", "The client's map edits of this tab cannot be saved now: its client's world file is not known. Show the tab, then save again."), false;
  try {
    const saved = await inTurn(key, async () => {
      const d = halfDraft(tableId);
      if (!d.ops.length || !d.base || !d.seen) return null;
      const r = await mapEditApi.save(half.archiveId, half.entry, d.name ?? half.title, d.seen, d.base, d.ops, null);
      const left = { ...d, base: null, seen: null, ops: [] };
      useApp.getState().setDraft(key, left, markOf(left));
      return r;
    });
    if (!saved) return true;
    if (saved.changes) keepChanges({ ...saved.changes, replaced: [] });
    say("ok", saved.message);
    return true;
  } catch (e) {
    say("error", `${half.title} was not saved. Its edits are still in this tab. ${errorMessage(e)}`, "message");
    return false;
  }
}
