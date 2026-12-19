// Problems: the checks of both halves of the map as the tab holds them now (its edits not saved too). A click on one goes
// to its row on the map. `docked`: the workspace's Validation panel, the same list without the dialog around it.

import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { errorMessage } from "../../lib/api";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import { worldApi, type MapRef, type Problem } from "../../lib/legacy/worldApi";
import { Badge, Button, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { HALF_NAMES, problemCount } from "./worldWords";

/** How long the docked list waits after an edit before it checks again, in milliseconds. */
const AFTER_EDITS = 500;

export default function ProblemsDialog({ map, draft, onGo, onClose, docked, stamp }: {
  map: MapRef; draft: MapDraft | null; onGo: (p: Problem) => void; onClose?: () => void; docked?: boolean;
  /** Changes with each step of the server map: the docked list is checked again. */
  stamp?: number;
}) {
  const [found, setFound] = useState<Problem[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [asked, setAsked] = useState(0), [checking, setChecking] = useState(true);
  const { tableId, archiveId, entry } = map;
  const base = draft?.base ?? null, ops = draft?.ops;
  useEffect(() => {
    let live = true;
    // Docked, the list of the last check stays until the next one answers, marked as being checked and not clickable:
    // its rows may be other rows by now.
    if (!docked) setFound(null);
    setChecking(true);
    setProblem(null);
    const check = () => worldApi.problems({ tableId, archiveId, entry }, base, ops ?? []).then((f) => live && (setChecking(false), setFound(f)), (e: unknown) => live && (setChecking(false), setFound(null), setProblem(errorMessage(e))));
    // Docked, it follows the edits: one check after they pause, not one for each.
    const wait = docked ? setTimeout(check, AFTER_EDITS) : (void check(), undefined);
    return () => (clearTimeout(wait), void (live = false));
  }, [tableId, archiveId, entry, base, ops, asked, stamp, docked]);

  const again = <Button icon={RefreshCw} onClick={() => setAsked((n) => n + 1)}>Check again</Button>;
  const list = (
      <div className={docked ? "flex flex-col gap-2 p-2" : "flex flex-col gap-3"}>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!found && !problem && <p role="status" className="text-sm text-text-1">Checking…</p>}
        {found && <p role="status" className="text-sm text-text-1">{checking ? "Checking again…" : problemCount(found)}</p>}
        {found && found.length > 0 && (
          <ul inert={checking} aria-busy={checking} className={cx("divide-y divide-line rounded-sm border border-line", checking && "opacity-60")}>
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
        {docked && <div>{again}</div>}
      </div>
  );
  if (docked) return list;
  return (
    <Modal title="Problems" width={760} onClose={onClose ?? (() => {})} footer={<>{again}<Button tone="ghost" onClick={onClose}>Close</Button></>}>
      {list}
    </Modal>
  );
}
