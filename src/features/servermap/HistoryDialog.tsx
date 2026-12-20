// History: each Save of the map, newest first, with what it changed in the server map and in the client's map, and
// Take back, which puts the halves that save changed back as they were before it.

import { useEffect, useState } from "react";
import { Undo2 } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { worldApi, type BroughtBack, type Entry, type MapRef } from "../../lib/legacy/worldApi";
import { Badge, Button, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { HALF_NAMES, HALF_SAVED, halfLines, halvesOf, takeBackWhy, whenText } from "./worldWords";

/** `clientHeld`: the tab has edits of the client's map that are not saved, which a take back of that half would lose. */
export default function HistoryDialog({ map, clientHeld, onBack, onClose }: { map: MapRef; clientHeld: boolean; onBack: (r: BroughtBack) => void; onClose: () => void }) {
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { tableId, archiveId, entry } = map;
  useEffect(() => {
    let live = true;
    worldApi.history({ tableId, archiveId, entry }).then((e) => live && setEntries(e), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, archiveId, entry]);

  const takeBack = async (e: Entry) => {
    setBusy(true);
    setProblem(null);
    try {
      onBack(await worldApi.takeBack(map, e.id, clientHeld));
      onClose();
    } catch (x) {
      setProblem(errorMessage(x));
    } finally {
      setBusy(false);
    }
  };
  const why = (e: Entry) => takeBackWhy(e) ?? (clientHeld && e.client ? "The client's map has edits that are not saved here: save or undo them first" : null);
  return (
    <Modal title="History" width={760} onClose={onClose} footer={<Button tone="ghost" onClick={onClose}>Close</Button>}>
      <div className="flex flex-col gap-3">
        <p className="text-sm text-text-1">
          Each Save of this map, newest first. The client's map is kept when its Save puts it in the change list, not when
          the client's file is written. Take back puts the halves a save changed back as they were before it: the server
          map as an edit to save, the client's map in the change list.
        </p>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!entries && !problem && <p role="status" className="text-sm text-text-1">Reading…</p>}
        {entries?.length === 0 && <p className="text-sm text-text-1">Nothing is kept yet: the map is kept when it opens and each time it is saved.</p>}
        {entries && entries.length > 0 && (
          <ul className="divide-y divide-line rounded-sm border border-line">
            {entries.map((e) => (
              <li key={e.id} className="flex flex-col gap-1.5 px-3 py-2 text-sm">
                <div className="flex items-center gap-2">
                  <span className="font-medium text-text-0">{whenText(e.at)}</span>
                  {e.name ? <Badge tone="gold">Snapshot: {e.name}</Badge> : halvesOf(e).map((h) => (
                    <Badge key={h} tone="info">{HALF_SAVED[h]}</Badge>
                  ))}
                  <span className="flex-1" />
                  <WithReason reason={why(e)}>
                    <Button icon={Undo2} disabled={busy || why(e) !== null} onClick={() => void takeBack(e)}>
                      Take back
                    </Button>
                  </WithReason>
                </div>
                {!e.name && halvesOf(e).map((h) => (
                  <ul key={h} aria-label={HALF_NAMES[h]} className="ml-2 list-disc pl-4 text-xs text-text-1" data-selectable>
                    {halfLines(e[h]!).map((line, i) => (
                      <li key={i}>
                        <span className="text-text-2">{HALF_NAMES[h]}: </span>
                        {line}
                      </li>
                    ))}
                  </ul>
                ))}
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}
