// The picture an NPC's windows show for the Portrait model in the record editor's form, as it is typed (portrait.ts).
// `note`: what the Portrait model also is. `onPick`: a face chosen from every face there is
// (FacePicker.tsx) goes into the Portrait model; `locked`: why it cannot. `client`: the old client the table is of, whose
// own faces are shown; without one there is nothing to show.

import { useEffect, useState } from "react";
import { ChevronDown } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { Button, WithReason } from "../../components/ui/primitives";
import FacePicker from "./FacePicker";
import { facePicture } from "./faces.ts";
import { portraitOf, portraitView, type Got } from "./portrait.ts";

/** Numbers gone past while typing ask for nothing. */
const REST = 80;

export function NpcPortrait({ client, text, note, onPick, locked }: { client: number | null; text: string | undefined; note: string; onPick?: (face: number) => void; locked?: string | null }) {
  const want = portraitOf(text);
  const model = "model" in want ? want.model : null;
  const [got, setGot] = useState<Got | null>(null);
  const [choosing, setChoosing] = useState(false);
  useEffect(() => {
    if (model === null || client === null) return;
    let live = true;
    const timer = setTimeout(() => facePicture(client, model).then(
      (png) => live && setGot({ model, url: URL.createObjectURL(new Blob([png], { type: "image/png" })) }),
      (e: unknown) => live && setGot({ model, why: errorMessage(e) }),
    ), REST);
    return () => void (live = false, clearTimeout(timer));
  }, [model, client]);
  // A picture lives as long as it is the one kept: typed back to its number, it shows again at once.
  useEffect(() => () => void (got && "url" in got && URL.revokeObjectURL(got.url)), [got]);
  if (client === null) return null;
  const view = portraitView(want, got);
  const can = onPick && !locked;
  // Stretched to a square, as the game draws it.
  const picture = "url" in view && <img src={view.url} alt={`Portrait ${model}`} className="h-full w-full object-fill" />;
  const box = "relative flex h-24 w-24 shrink-0 items-center justify-center rounded-sm border border-line-strong bg-bg-1";
  return (
    <section aria-label="Portrait" className="flex shrink-0 items-center gap-3 border-t border-line px-4 py-3">
      {can ? (
        <button type="button" title="Choose a face" aria-label={`Portrait ${model ?? ""}: choose a face`} onClick={() => setChoosing(true)} className={`${box} hover:border-gold`}>
          {picture}
          <ChevronDown size={16} aria-hidden className="absolute right-0.5 bottom-0.5 rounded-sm bg-bg-0/80 text-text-0" />
        </button>
      ) : (
        <div className={box}>{picture}</div>
      )}
      <div className="flex min-w-0 flex-col items-start gap-1 text-xs">
        <p className="font-semibold text-text-0">Portrait{model !== null && ` ${model}`}, in the NPC's windows</p>
        <p className="text-text-2">{note}</p>
        {"text" in view && <p role={view.status && "status"} className="break-words text-text-1">{view.text}</p>}
        {onPick && (
          <WithReason reason={locked ?? null}>
            <Button className="h-7 text-xs" disabled={!can} onClick={() => setChoosing(true)}>Choose a face…</Button>
          </WithReason>
        )}
      </div>
      {choosing && onPick && <FacePicker client={client} current={text} onPick={onPick} onClose={() => setChoosing(false)} />}
    </section>
  );
}
