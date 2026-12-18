// Versions: the saved copies of the map, newest first. One chosen is compared with the map now, half by half, and the
// halves ticked are brought back: the server map as an edit to save, the client's map in the change list.

import { useEffect, useState } from "react";
import { RotateCcw } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { worldApi, type BroughtBack, type Compared, type Entry, type Half, type MapRef } from "../../lib/legacy/worldApi";
import { Button, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { changeLines, HALF_NAMES, halvesOf, whenText } from "./worldWords";

export default function VersionsDialog({ map, clientHeld, onBack, onClose }: { map: MapRef; clientHeld: boolean; onBack: (r: BroughtBack) => void; onClose: () => void }) {
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [chosen, setChosen] = useState<number | null>(null);
  const [compared, setCompared] = useState<Compared[] | null>(null);
  const [halves, setHalves] = useState<Half[]>(["server", "client"]);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { tableId, archiveId, entry } = map;
  useEffect(() => {
    let live = true;
    worldApi.history({ tableId, archiveId, entry }).then((e) => live && setEntries(e), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, archiveId, entry]);
  useEffect(() => {
    let live = true;
    setCompared(null);
    if (chosen !== null)
      worldApi.compare({ tableId, archiveId, entry }, chosen).then((c) => live && setCompared(c), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, archiveId, entry, chosen]);

  const shown = compared?.filter((c) => halves.includes(c.half)) ?? [];
  const why =
    chosen === null ? "Choose a version first"
    : !shown.length ? "Tick a half this version has"
    : clientHeld && shown.some((c) => c.half === "client") ? "The client's map has edits that are not saved here: save or undo them first"
    : null;
  const bringBack = async () => {
    if (chosen === null) return;
    setBusy(true);
    setProblem(null);
    try {
      onBack(await worldApi.bringBack(map, chosen, shown.map((c) => c.half), clientHeld));
      onClose();
    } catch (x) {
      setProblem(errorMessage(x));
    } finally {
      setBusy(false);
    }
  };
  const footer = (
    <>
      <Button tone="ghost" onClick={onClose}>Close</Button>
      <WithReason reason={why}>
        <Button icon={RotateCcw} disabled={busy || why !== null} onClick={() => void bringBack()}>Bring back</Button>
      </WithReason>
    </>
  );
  return (
    <Modal title="Versions" width={820} onClose={onClose} footer={footer}>
      <div className="flex min-h-0 gap-3">
        <div className="flex w-64 shrink-0 flex-col gap-2">
          <p className="text-sm text-text-1">Each copy the map's saves kept, newest first.</p>
          {!entries && !problem && <p role="status" className="text-sm text-text-1">Reading…</p>}
          {entries?.length === 0 && <p className="text-sm text-text-1">No copy is kept yet.</p>}
          <ul role="listbox" aria-label="Versions" className="divide-y divide-line overflow-y-auto rounded-sm border border-line">
            {entries?.map((e) => (
              <li key={e.id} role="option" aria-selected={chosen === e.id}>
                <button type="button" onClick={() => setChosen(e.id)} className={`flex w-full flex-col items-start px-3 py-1.5 text-left text-sm ${chosen === e.id ? "bg-bg-3 text-text-0" : "text-text-1 hover:bg-bg-2"}`}>
                  <span>{whenText(e.at)}</span>
                  <span className="text-2xs text-text-2">{halvesOf(e).map((h) => HALF_NAMES[h]).join(" and ")} saved</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
          {chosen === null && <p className="text-sm text-text-1">Choose a version to compare it with the map now.</p>}
          {chosen !== null && !compared && !problem && <p role="status" className="text-sm text-text-1">Comparing…</p>}
          {compared?.length === 0 && <p className="text-sm text-text-1">Neither half of the map can be compared now.</p>}
          {compared?.map((c) => (
            <section key={c.half} className="flex flex-col gap-1">
              <label className="flex items-center gap-2 text-sm font-medium text-text-0">
                <input type="checkbox" checked={halves.includes(c.half)} onChange={() => setHalves((h) => (h.includes(c.half) ? h.filter((x) => x !== c.half) : [...h, c.half]))} />
                {HALF_NAMES[c.half]}: from this version to now
              </label>
              <ul className="ml-2 list-disc pl-4 text-xs text-text-1" data-selectable>
                {changeLines(c.changes, c.more).map((line, i) => <li key={i}>{line}</li>)}
              </ul>
            </section>
          ))}
        </div>
      </div>
    </Modal>
  );
}
