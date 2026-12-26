// A part of a clip made longer or shorter (clip_span.rs): its first and last frame and how many frames apart they
// are afterwards. What it does to the keys is counted by the document and shown before the step is made; a step
// that merges keys, or leaves a bone posed otherwise, is made only after its box is ticked.

import { useEffect, useRef, useState } from "react";
import { Button, cx } from "../../components/ui/primitives";
import { errorMessage } from "../../lib/api";
import { clipDocApi, type ClipDocView } from "../../lib/legacy/clipDocApi";
import { secondsOf, spanLines, spanTyped, type ClipOp, type SpanSeen } from "../../lib/legacy/clipSteps.ts";
import { BOX } from "./edit3d/EditorAside";

const ROW = "grid grid-cols-[4.5rem_minmax(0,1fr)_auto] items-center gap-1.5";
/** How long after the last key typed the part is counted. */
const COUNT_AFTER_MS = 250;

interface Props {
  doc: ClipDocView;
  /** The frame the player shows. */
  frame: number;
  busy: boolean;
  /** Makes the step; true once it is made. */
  step: (op: ClipOp) => Promise<boolean>;
}

type Counted = { key: string; seen: SpanSeen } | { key: string; why: string };

export function ClipSpan({ doc, frame, busy, step }: Props) {
  const [first, setFirst] = useState("");
  const [last, setLast] = useState("");
  const [frames, setFrames] = useState("");
  const [ahead, setAhead] = useState(false);
  const [counted, setCounted] = useState<Counted | null>(null);
  const typed = first === "" && last === "" && frames === "" ? null : spanTyped(first, last, frames, doc.lastFrame, doc.signed);
  const part = typed !== null && typeof typed !== "string" ? typed : null;
  // What was counted belongs to these numbers on this clip as it is now: anything else is not shown.
  const key = part ? `${doc.docId}:${doc.revision}:${part.first}:${part.last}:${part.frames}` : "";
  const asked = useRef("");

  useEffect(() => {
    asked.current = key;
    setAhead(false);
    if (!part) return;
    const { first, last, frames } = part;
    const timer = window.setTimeout(() => {
      clipDocApi.spanSeen(doc.docId, first, last, frames).then(
        (seen) => asked.current === key && setCounted({ key, seen }),
        (e) => asked.current === key && setCounted({ key, why: errorMessage(e) }),
      );
    }, COUNT_AFTER_MS);
    return () => window.clearTimeout(timer);
    // `part` is what `key` names.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, doc.docId]);

  const now = counted && counted.key === key ? counted : null;
  const seen = now && "seen" in now ? now.seen : null;
  const why = typeof typed === "string" ? typed : now && "why" in now ? now.why : null;
  const ready = !!part && !!seen && (!seen.lossy || ahead);
  /** What is in the boxes: they are emptied only when nothing was typed since the step was sent. */
  const texts = useRef("");
  texts.current = [first, last, frames].join("|");
  const make = () => {
    if (!part || !seen) return;
    const sent = texts.current;
    void step({ op: "span", ...part, lossy: !!seen.lossy && ahead }).then((ok) => ok && sent === texts.current && (setFirst(""), setLast(""), setFrames("")));
  };
  const box = (label: string, value: string, set: (v: string) => void, hint: string) => (
    <input aria-label={label} inputMode="numeric" className={BOX} value={value} placeholder={hint} onChange={(e) => set(e.target.value)} />
  );
  const shown = (label: string, set: (v: string) => void) => (
    <Button type="button" tone="ghost" aria-label={`${label}: take the frame shown`} title={`Frame ${frame}, the one the player shows`} onClick={() => set(String(frame))}>Shown</Button>
  );

  return (
    <div role="group" aria-label="Retime a part of the clip" className="flex flex-col gap-1.5">
      <div className={ROW}><span>From frame</span>{box("First frame of the part", first, setFirst, "0")}{shown("First frame of the part", setFirst)}</div>
      <div className={ROW}><span>To frame</span>{box("Last frame of the part", last, setLast, String(doc.lastFrame))}{shown("Last frame of the part", setLast)}</div>
      <div className={ROW}>
        <span>New length</span>
        {box("Frames from the part's first to its last afterwards", frames, setFrames, part ? String(part.last - part.first) : "frames")}
        <span className="w-12 text-right font-mono text-2xs text-text-2">{part ? `${secondsOf(part.frames)} s` : ""}</span>
      </div>
      {why && <p role="alert" className="text-warn">{why}</p>}
      {part && !why && (
        <div role="status" aria-label="What retiming this part does" className="rounded-sm border border-line bg-bg-2 px-2 py-1.5 text-2xs text-text-2">
          {!seen ? (
            <p>Counting the keys…</p>
          ) : (
            <ul className="list-disc space-y-0.5 pl-4">
              {spanLines(part.first, part.last, seen).map((line) => (
                <li key={line} className={cx(/would not pose/.test(line) && "text-warn")}>{line}</li>
              ))}
            </ul>
          )}
        </div>
      )}
      {seen?.lossy && (
        <label className="flex items-start gap-1.5 text-text-1">
          <input type="checkbox" className="mt-0.5" checked={ahead} onChange={(e) => setAhead(e.target.checked)} />
          <span>Go ahead although {seen.lossy}.</span>
        </label>
      )}
      <Button type="button" disabled={busy || !ready} onClick={make} title="The frames before the part stay as they are, the frames after it move along; the game plays 30 frames a second">Retime this part</Button>
      <p className="text-2xs text-text-3">Only the frames from the first to the last typed play slower or faster. Undo takes the step back whole.</p>
    </div>
  );
}
