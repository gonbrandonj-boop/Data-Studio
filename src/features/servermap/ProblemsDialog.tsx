// Problems: the checks of both halves of the map as the tab holds them now (its edits not saved too). A click on one goes
// to its row on the map.

import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { errorMessage } from "../../lib/api";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import { worldApi, type MapRef, type Problem } from "../../lib/legacy/worldApi";
import { Badge, Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { HALF_NAMES, problemCount } from "./worldWords";

export default function ProblemsDialog({ map, draft, onGo, onClose }: { map: MapRef; draft: MapDraft | null; onGo: (p: Problem) => void; onClose: () => void }) {
  const [found, setFound] = useState<Problem[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [asked, setAsked] = useState(0);
  const { tableId, archiveId, entry } = map;
  const base = draft?.base ?? null, ops = draft?.ops;
  useEffect(() => {
    let live = true;
    setFound(null);
    setProblem(null);
    worldApi.problems({ tableId, archiveId, entry }, base, ops ?? []).then((f) => live && setFound(f), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, archiveId, entry, base, ops, asked]);

  const footer = (
    <>
      <Button icon={RefreshCw} onClick={() => setAsked((n) => n + 1)}>Check again</Button>
      <Button tone="ghost" onClick={onClose}>Close</Button>
    </>
  );
  return (
    <Modal title="Problems" width={760} onClose={onClose} footer={footer}>
      <div className="flex flex-col gap-3">
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!found && !problem && <p role="status" className="text-sm text-text-1">Checking…</p>}
        {found && <p role="status" className="text-sm text-text-1">{problemCount(found)}</p>}
        {found && found.length > 0 && (
          <ul className="divide-y divide-line rounded-sm border border-line">
            {found.map((p, i) => (
              <li key={i}>
                <button type="button" disabled={!p.list} onClick={() => onGo(p)} title={p.list ? "Go to this row on the map" : undefined} className="flex w-full items-start gap-2 px-3 py-1.5 text-left text-sm text-text-1 enabled:hover:bg-bg-2">
                  <Badge tone={p.error ? "err" : "warn"}>{p.error ? "Error" : "Warning"}</Badge>
                  <span className="w-24 shrink-0 text-2xs text-text-2">{HALF_NAMES[p.half]}</span>
                  <span className="min-w-0 flex-1 break-words">{p.words}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}
