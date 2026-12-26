// A document whose last look at its client's change list failed (list_look.rs): it says why, and offers to look
// again. Nothing here changes the document: the look only reads the list, for every document of the client.

import { useState } from "react";
import { errorMessage } from "../../lib/api";
import { meshDocApi } from "../../lib/legacy/meshDocApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";

/** `why`: the document's own words for the failed look, or null when it looked. */
export function ListUnchecked({ why, archiveId, busy }: { why: string | null; archiveId: number; busy: boolean }) {
  const [looking, setLooking] = useState(false);
  if (!why) return null;
  const again = async () => {
    setLooking(true);
    try {
      // The client's models, clips and pictures all look; each tells its views what it says now.
      await meshDocApi.look(archiveId);
    } catch (e) {
      useApp.getState().toast("error", errorMessage(e), "message");
    } finally {
      setLooking(false);
    }
  };
  return (
    <div role="alert" className="mt-2 flex flex-col gap-1 rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5">
      <span className="text-warn">{why}</span>
      <div className="flex justify-end">
        <Button type="button" disabled={busy || looking} onClick={() => void again()}>Look again</Button>
      </div>
    </div>
  );
}
