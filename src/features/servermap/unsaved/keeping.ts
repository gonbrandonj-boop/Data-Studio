// Keeps a map tab's unsaved edits on the disk as they are made (world_unsaved.rs), so a studio that stops before a
// Save does not take them with it. Watches the store, not a page: a tab behind another, saved or edited from
// elsewhere, is kept all the same. A half is kept once it is live (lib/legacy/unsavedKept.ts); its Save, or every edit
// taken back, removes what was kept.

import { errorMessage } from "../../../lib/api";
import { clientKey } from "../../../lib/drafts";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { inKeptTurn, isLive, liveMap, liveTables, setLive } from "../../../lib/legacy/unsavedKept";
import { worldApi, type Half, type MapRef } from "../../../lib/legacy/worldApi";
import { useApp } from "../../../stores/app";
import { editsOf, waitFor } from "./unsaved";

interface Seen {
  draft: MapDraft | undefined;
  revision: number | undefined;
  dirty: boolean | undefined;
  timers: Partial<Record<Half, number>>;
  /** How long the last keeping took, in ms. */
  took: number;
  /** The last failure told of each half, keeping or removing, so one that repeats is told once. */
  said: Record<string, string>;
}
const seen = new Map<number, Seen>();
let watching = false;

const draftNow = (tableId: number) => useApp.getState().drafts[clientKey(tableId)] as MapDraft | undefined;

function seenOf(tableId: number): Seen {
  let s = seen.get(tableId);
  if (!s) seen.set(tableId, (s = { draft: undefined, revision: undefined, dirty: undefined, timers: {}, took: 0, said: {} }));
  return s;
}

/** Whether the tab holds anything of `half` to keep now. */
function holds(tableId: number, half: Half): boolean {
  if (half === "client") return editsOf(draftNow(tableId)) > 0;
  return useApp.getState().tables[tableId]?.state.dirty === true;
}

/** Writes what the tab holds of `half` now: its edits, or nothing kept when it has none. */
function write(tableId: number, half: Half): void {
  const s = seenOf(tableId);
  window.clearTimeout(s.timers[half]);
  delete s.timers[half];
  // Which of the two was asked, for the words of a failure: edits not kept, or kept edits not removed.
  let removing = false;
  const run = inKeptTurn(tableId, async (map) => {
    const began = performance.now();
    removing = !holds(tableId, half);
    if (half === "server") await worldApi.unsavedKeepServer(map);
    else {
      const d = draftNow(tableId), count = editsOf(d);
      // What Redo could make again is not an edit of the file, nor are the saves Undo could step back over (the
      // studio holds those for this session only): neither is kept.
      if (d && count) await worldApi.unsavedKeepClient(map, d.base ?? "", count, { ...d, undone: undefined, past: undefined });
      else await worldApi.unsavedDrop(map, "client");
    }
    s.took = performance.now() - began;
  });
  run?.then(
    () => {
      delete s.said[`${half}:keep`];
      delete s.said[`${half}:remove`];
    },
    (e: unknown) => {
      // Its tab closed while the write waited: the close says what could not be removed.
      if (!liveMap(tableId)) return;
      const why = errorMessage(e), of = `${half}:${removing ? "remove" : "keep"}`;
      if (s.said[of] === why) return;
      s.said[of] = why;
      useApp.getState().toast(
        "warn",
        removing
          ? `The edits this map kept on the disk, which are saved or taken back now, could not be removed from it: ${why} If the studio stops before they are, the map offers them as not saved when it opens: drop them there.`
          : `This map's unsaved edits could not be kept on the disk: ${why} They are in the tab only until they are saved.`,
        true,
      );
    },
  );
}

/** A change of `half` was seen. With nothing left to keep (a Save, every edit taken back) what was kept goes at once:
 *  a studio that stops in the next moment must not offer saved edits as unsaved. Else the write waits a moment, and a
 *  wait that runs already is left to run: edits that never pause are still kept, a wait apart. */
function changed(tableId: number, half: Half, s: Seen): void {
  if (!holds(tableId, half)) return write(tableId, half);
  s.timers[half] ??= window.setTimeout(() => write(tableId, half), waitFor(s.took));
}

function look(): void {
  const { tables, drafts } = useApp.getState();
  // A table that keeps nothing any more (its tab closed, stores/app.ts closeTab): its waits end with it.
  for (const [tableId, s] of seen) {
    if (liveMap(tableId)) continue;
    for (const t of Object.values(s.timers)) window.clearTimeout(t);
    seen.delete(tableId);
  }
  for (const tableId of liveTables()) {
    const table = tables[tableId];
    const s = seenOf(tableId);
    if (!table) continue;
    const draft = drafts[clientKey(tableId)] as MapDraft | undefined;
    if (isLive(tableId, "client") && draft !== s.draft) {
      s.draft = draft;
      changed(tableId, "client", s);
    }
    const { revision, dirty } = table.state;
    if (isLive(tableId, "server") && (revision !== s.revision || dirty !== s.dirty)) {
      s.revision = revision;
      s.dirty = dirty;
      changed(tableId, "server", s);
    }
  }
}

/** From now on the tab of `map` keeps its edits of `half` on the disk: what it holds now is written at once (after a
 *  bring-back the same edits again, after a drop nothing), every change after it a moment later. */
export function keepLive(map: MapRef, half: Half): void {
  // An answer that arrives after the tab closed: there is nothing to keep, and no table to find its folder by.
  if (!useApp.getState().tables[map.tableId]) return;
  setLive(map, half);
  const s = seenOf(map.tableId);
  if (half === "client") s.draft = draftNow(map.tableId);
  else {
    const state = useApp.getState().tables[map.tableId]?.state;
    s.revision = state?.revision;
    s.dirty = state?.dirty;
  }
  write(map.tableId, half);
  if (!watching) {
    watching = true;
    useApp.subscribe(look);
  }
}
