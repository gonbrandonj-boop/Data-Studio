// What an earlier run of the studio kept of this map's unsaved edits (world_unsaved.rs), asked once the map opens:
// each half is brought back or dropped by the user, and only then is the tab's own keeping of that half begun
// (keeping.ts), so nothing kept is written over before it was answered.

import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../../../lib/api";
import { clientKey } from "../../../lib/drafts";
import { markOf, type MapDraft } from "../../../lib/legacy/mapEditApi";
import { forgetKept, isLive, liveMap, NOT_FORGOTTEN } from "../../../lib/legacy/unsavedKept";
import { worldApi, type Half, type MapRef, type Unsaved } from "../../../lib/legacy/worldApi";
import { useApp } from "../../../stores/app";
import { keepLive } from "./keeping";
import { draftOf, dropQuestion, whyNotBack } from "./unsaved";

const NONE: Unsaved = { client: null, clientProblem: null, server: null, serverProblem: null };

export interface UnsavedOfferState {
  /** What is still to be answered; null when nothing is. */
  left: Unsaved | null;
  busy: boolean;
  back: (half: Half) => void;
  drop: (half: Half) => void;
}

export function useUnsaved(map: MapRef | null): UnsavedOfferState {
  const [left, setLeft] = useState<Unsaved>(NONE);
  const [busy, setBusy] = useState(false);
  const tableId = map?.tableId ?? null, archiveId = map?.archiveId ?? null;

  useEffect(() => {
    setLeft(NONE);
    if (tableId === null) return;
    const now: MapRef = { tableId, archiveId, entry: null };
    let alive = true;
    void (async () => {
      // The tab's client changed: what it kept is in the folder of the map as the other client's.
      const was = liveMap(tableId);
      if (was && was.archiveId !== archiveId) {
        const why = await forgetKept([tableId]);
        if (why) useApp.getState().toast("warn", NOT_FORGOTTEN(why), true);
      }
      const u = await worldApi.unsaved(now);
      if (!alive) return;
      // A half the tab keeps already is its own edits, not an offer.
      const client = isLive(tableId, "client"), server = isLive(tableId, "server");
      const shown: Unsaved = {
        client: client ? null : u.client,
        clientProblem: client ? null : u.clientProblem,
        server: server ? null : u.server,
        serverProblem: server ? null : u.serverProblem,
      };
      if (!client && !shown.client && !shown.clientProblem) keepLive(now, "client");
      if (!server && !shown.server && !shown.serverProblem) keepLive(now, "server");
      setLeft(shown);
    })().catch((e: unknown) => {
      if (alive) useApp.getState().toast("warn", `Whether this map has edits kept from an earlier run could not be read, so its edits are not kept on the disk as they are made: ${errorMessage(e)}`, true);
    });
    return () => void (alive = false);
  }, [tableId, archiveId]);

  // The client the tab has now: an answer that arrives after it changed is of the other client's folder.
  const clientNow = useRef(archiveId);
  clientNow.current = archiveId;
  const answered = useCallback(
    (half: Half) => {
      if (tableId === null || clientNow.current !== archiveId) return;
      keepLive({ tableId, archiveId, entry: null }, half);
      setLeft((l) => (half === "client" ? { ...l, client: null, clientProblem: null } : { ...l, server: null, serverProblem: null }));
    },
    [tableId, archiveId],
  );

  const back = useCallback(
    (half: Half) => {
      if (tableId === null || busy) return;
      const { toast, setDraft, setTableState, drafts } = useApp.getState();
      const now: MapRef = { tableId, archiveId, entry: null };
      if (half === "client") {
        const key = clientKey(tableId);
        const refused = whyNotBack(drafts[key] as MapDraft | undefined);
        if (refused) return void toast("warn", refused);
        const draft = draftOf(left.client?.draft);
        if (!draft) return void toast("error", "What was kept of the client's map's edits is not a record of edits: nothing was brought back. It stays on the disk until it is dropped.", true);
        setDraft(key, draft, markOf(draft));
        if ((useApp.getState().drafts[key] as MapDraft | undefined) !== draft) return void toast("error", "The edits were not brought back: this tab is not open any more.", true);
        answered("client");
        return void toast("ok", `${draft.ops.length + (draft.refused?.length ?? 0)} edits of the client's map are back in this tab, not saved: Save writes them, Undo takes them back.`);
      }
      setBusy(true);
      worldApi
        .unsavedBackServer(now)
        .then(
          (r) => {
            if (r.table) setTableState(tableId, r.table);
            answered("server");
            toast("ok", r.message);
          },
          (e: unknown) => toast("error", `The server map's edits were not brought back: ${errorMessage(e)}`, true),
        )
        .finally(() => setBusy(false));
    },
    [tableId, archiveId, busy, left.client, answered],
  );

  const drop = useCallback(
    (half: Half) => {
      if (tableId === null || busy) return;
      const { toast, askConfirm } = useApp.getState();
      const now: MapRef = { tableId, archiveId, entry: null };
      askConfirm({
        ...dropQuestion(half),
        onYes: () => {
          setBusy(true);
          worldApi
            .unsavedDrop(now, half)
            .then(
              () => (answered(half), void toast("ok", half === "client" ? "The client's map edits that were not saved are dropped." : "The server map's edits that were not saved are dropped.")),
              (e: unknown) => void toast("error", `Nothing was dropped: ${errorMessage(e)}`, true),
            )
            .finally(() => setBusy(false));
        },
      });
    },
    [tableId, archiveId, busy, answered],
  );

  const any = left.client || left.clientProblem || left.server || left.serverProblem;
  return { left: any ? left : null, busy, back, drop };
}
