// The steps an earlier studio left of a clip or a picture (step_keep.rs), offered in its document's panel:
// brought back or discarded when asked, never by themselves. Nothing here touches the client or its change list.

import type { KeptSteps } from "../../lib/legacy/meshDocApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { discardWords, keptLine } from "../../lib/legacy/keptWords";

/** `own`: the document has steps of its own, so none are brought back; `steps`: what its steps are called. */
export function KeptOffer({ kept, unkept, own, busy, steps, bringBack, discard }: { kept: KeptSteps[]; unkept: string | null; own: boolean; busy: boolean; steps: "steps" | "strokes"; bringBack: (file: string) => void; discard: (file: string) => void }) {
  if (!kept.length && !unkept) return null;
  const ask = (k: KeptSteps) =>
    useApp.getState().askConfirm({
      title: `Discard the kept ${steps}?`,
      text: discardWords(k),
      yes: "Discard",
      onYes: () => discard(k.file),
    });
  return (
    <div role="group" aria-label={`Kept ${steps}`} className="mb-2 flex flex-col gap-1.5">
      {kept.map((k) => (
        <div key={k.file} className="flex flex-col gap-1 rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5">
          <span role="status" className="text-text-1">{keptLine(k)}</span>
          <div className="flex items-center justify-end gap-2">
            <Button type="button" tone="ghost" disabled={busy} onClick={() => ask(k)}>Discard</Button>
            <Button type="button" disabled={busy || !k.fits || own} onClick={() => bringBack(k.file)} title={!k.fits ? (k.why ?? `These ${steps} began on another file`) : own ? `This document has ${steps} of its own: add them to the change list or start over first` : `Makes these ${steps} the document's again, each made anew on the file they began on`}>
              Bring back
            </Button>
          </div>
        </div>
      ))}
      {unkept && <span role="status" className="text-warn">{unkept}</span>}
    </div>
  );
}
