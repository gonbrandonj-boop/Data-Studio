// The clip tab's own tools (clip_doc.rs): a part of the clip kept, another length, a part of it made longer or
// shorter (ClipSpan.tsx), one bone's key at one frame,
// each a step that is undone and made again, and the clip into the client's change list or a new file.

import { useRef, useState } from "react";
import { Redo2, Undo2 } from "lucide-react";
import { Button, IconButton, cx } from "../../components/ui/primitives";
import { keyOf, retimeOf, secondsOf, trimOf, wholeOf, type ClipOp } from "../../lib/legacy/clipSteps.ts";
import { BOX } from "./edit3d/EditorAside";
import { ClipSpan } from "./ClipSpan";
import { KeptOffer } from "./KeptOffer";
import type { ClipEditing } from "./useClipDoc";
import { ListUnchecked } from "./ListUnchecked";

const HEAD = "mb-1.5 text-xs font-semibold text-text-0";
const ROW = "grid grid-cols-[4.5rem_minmax(0,1fr)_auto] items-center gap-1.5";
const THREE = "grid grid-cols-[4.5rem_repeat(3,minmax(0,1fr))] items-center gap-1.5";
const AXES = ["X", "Y", "Z"] as const;
type Typed3 = [string, string, string];
const NONE: Typed3 = ["", "", ""];

/** `frame`: the frame the player shows. `bone`, `setBone`: the bone the key is for, marked in the player. */
export function ClipEdit({ edit, frame, bone, setBone }: { edit: ClipEditing; frame: number; bone: string; setBone: (bone: string) => void }) {
  const { doc } = edit;
  const [first, setFirst] = useState("");
  const [last, setLast] = useState("");
  const [length, setLength] = useState("");
  const [at, setAt] = useState("");
  const [turned, setTurned] = useState<Typed3>(NONE);
  const [moved, setMoved] = useState<Typed3>(NONE);
  const [refused, setRefused] = useState<string | null>(null);
  // Before the early return below: a hook is called on every render.
  /** What is typed in every box, as one text: a step's boxes are emptied only when nothing was typed since it was sent. */
  const typed = useRef("");
  typed.current = [first, last, length, at, ...turned, ...moved].join("|");

  if (!doc)
    return (
      <section aria-label="Change this clip" className="border-b border-line px-4 py-3 text-xs">
        <h3 className={HEAD}>Change this clip</h3>
        <p className="mb-2 text-text-2">Keep a part of it, make it longer or shorter, or turn and move one bone at one frame. The client's file stays as it is until you save the change list.</p>
        <Button type="button" disabled={edit.wanted} onClick={edit.begin}>{edit.wanted ? "Reading the clip…" : "Change this clip"}</Button>
        {edit.said && <p role="alert" className="mt-2 text-warn">{edit.said}</p>}
      </section>
    );

  /** Sends what was typed as a step, or says why it is none. What was typed stays until the step is made. */
  const make = (step: ClipOp | string, made: () => void) => {
    if (typeof step === "string") return setRefused(step);
    setRefused(null);
    const sent = typed.current;
    void edit.step(step).then((ok) => ok && sent === typed.current && made());
  };
  /** Another thing asked of the document: what it says of it is not hidden behind an older word about a step. */
  const then = (what: () => void) => () => (setRefused(null), what());
  const box = (label: string, value: string, set: (v: string) => void, hint: string) => (
    <input aria-label={label} inputMode="decimal" className={BOX} value={value} placeholder={hint} onChange={(e) => set(e.target.value)} />
  );
  const shown = (label: string, set: (v: string) => void) => (
    <Button type="button" tone="ghost" aria-label={`${label}: take the frame shown`} title={`Frame ${frame}, the one the player shows`} onClick={() => set(String(frame))}>Shown</Button>
  );
  const three = (label: string, values: Typed3, set: (v: Typed3) => void, unit: string) => (
    <div className={THREE}>
      <span>{label}</span>
      {AXES.map((axis, i) => (
        <input key={axis} aria-label={`${label} ${axis}, ${unit}`} inputMode="decimal" className={BOX} value={values[i]} placeholder={axis} onChange={(e) => set(values.map((v, k) => (k === i ? e.target.value : v)) as Typed3)} />
      ))}
    </div>
  );
  const newLast = wholeOf(length);
  const frames = doc.lastFrame + 1;

  return (
    <section aria-label="Change this clip" data-clip-doc={doc.docId} className="border-b border-line px-4 py-3 text-xs">
      <div className="mb-1.5 flex items-center gap-1">
        <h3 className="flex-1 text-xs font-semibold text-text-0">Change this clip</h3>
        <IconButton icon={Undo2} label="Undo the last step" disabled={edit.busy || doc.done === 0} onClick={then(edit.undo)} />
        <IconButton icon={Redo2} label="Make the undone step again" disabled={edit.busy || doc.done === doc.steps.length} onClick={then(edit.redo)} />
      </div>
      <p className="mb-2 text-text-2 tabular">
        {frames} frames (0 to {doc.lastFrame}), {secondsOf(doc.lastFrame)} s, {doc.bones} bones. {doc.signed ? "An ANI_V2 clip." : "A clip without a signature."}
      </p>

      <KeptOffer kept={doc.kept} unkept={doc.unkept} own={doc.steps.length > 0} busy={edit.busy} steps="steps" bringBack={(file) => (setRefused(null), edit.bringBack(file))} discard={(file) => (setRefused(null), edit.discardKept(file))} />
      {!doc.signed && <p className="mb-2 text-2xs text-text-3">A clip without a signature holds a bone's keys two frames apart or more; the game's own have them on every second frame. A part that begins and ends on even frames keeps every key, and a key is set on a frame that has one or is not right beside one.</p>}
      <h4 className={HEAD}>Keep a part</h4>
      <div className="flex flex-col gap-1.5">
        <div className={ROW}><span>First frame</span>{box("First frame to keep", first, setFirst, "0")}{shown("First frame to keep", setFirst)}</div>
        <div className={ROW}><span>Last frame</span>{box("Last frame to keep", last, setLast, String(doc.lastFrame))}{shown("Last frame to keep", setLast)}</div>
        <Button type="button" disabled={edit.busy} onClick={() => make(trimOf(first === "" ? "0" : first, last === "" ? String(doc.lastFrame) : last, doc.lastFrame), () => (setFirst(""), setLast("")))} title="The frames outside go; the first kept becomes frame 0">Trim to these frames</Button>
      </div>

      <h4 className={cx(HEAD, "mt-3")}>Change the length</h4>
      <div className="flex flex-col gap-1.5">
        <div className={ROW}><span>Last frame</span>{box("New last frame", length, setLength, String(doc.lastFrame))}<span className="w-12 text-right font-mono text-2xs text-text-2">{newLast === null ? "" : `${secondsOf(newLast)} s`}</span></div>
        <Button type="button" disabled={edit.busy} onClick={() => make(retimeOf(length, doc.lastFrame), () => setLength(""))} title="The same motion over more or fewer frames; the game plays 30 frames a second">Retime the clip</Button>
      </div>

      <h4 className={cx(HEAD, "mt-3")}>Retime a part</h4>
      <ClipSpan doc={doc} frame={frame} busy={edit.busy} step={(op) => (setRefused(null), edit.step(op))} />

      <h4 className={cx(HEAD, "mt-3")}>One bone at one frame</h4>
      <div className="flex flex-col gap-1.5">
        <div className={ROW}><span>Bone</span>{box("Bone", bone, setBone, `0 to ${Math.max(doc.bones - 1, 0)}`)}<span className="w-12" /></div>
        <div className={ROW}><span>Frame</span>{box("Frame of the key", at, setAt, String(frame))}{shown("Frame of the key", setAt)}</div>
        {three("Turn", turned, setTurned, "degrees")}
        {three("Move", moved, setMoved, "model units")}
        <Button type="button" disabled={edit.busy} onClick={() => make(keyOf(bone, at === "" ? String(frame) : at, turned, moved, doc.lastFrame, doc.bones), () => (setTurned(NONE), setMoved(NONE)))} title="The bone has a key at that frame afterwards, turned and moved from the pose it had there">Set the key</Button>
        <p className="text-2xs text-text-3">A clip file numbers its bones and holds no names for them: the bone typed here is drawn with a larger mark. A turn is in degrees about X, then Y, then Z of the bone it hangs on.</p>
      </div>

      {(refused ?? edit.said) && <p role="alert" className="mt-2 text-warn">{refused ?? edit.said}</p>}
      {doc.steps.length > 0 && (
        <ol aria-label="Steps" className="mt-3 list-decimal space-y-0.5 pl-5 text-text-1">
          {doc.steps.map((words, i) => (
            <li key={`${i}:${words}`} className={cx(i >= doc.done && "text-text-3 line-through")}>{words}</li>
          ))}
        </ol>
      )}
      <p role="status" className="mt-2 text-text-1 tabular">
        {doc.steps.length === 0 ? "No step yet." : `${doc.done} of ${doc.steps.length} ${doc.steps.length === 1 ? "step" : "steps"} in effect.`} {doc.changed ? "Not in the change list." : doc.done > 0 ? "In the change list." : ""}
      </p>
      <div className="mt-2 flex flex-wrap gap-1.5">
        <Button type="button" disabled={edit.busy || !doc.changed || doc.stale || !!doc.unchecked} onClick={then(edit.stage)} title={doc.unchecked ? "The change list was not read: Look again first" : doc.stale ? "The change list has another file here than the one these steps were made on" : "One replacement of the clip in the client's change list; data.sah and data.saf get it when you save the list"}>Add the clip to the change list</Button>
        <Button type="button" tone="ghost" disabled={edit.busy} onClick={then(edit.saveAs)} title="A new clip file; the client's file stays as it is">Save the clip as…</Button>
        <Button type="button" tone="ghost" disabled={edit.busy || doc.steps.length === 0} onClick={then(edit.startOver)} title="Reads the clip as the change list has it now: its steps go">Start the clip over</Button>
      </div>
      <ListUnchecked why={doc.unchecked} archiveId={doc.archiveId} busy={edit.busy} />
      {doc.stale && <p role="alert" className="mt-2 text-warn">The change list has another file here than the one these steps were made on: they cannot go into it. Save the clip as a new file, or start it over.</p>}
      {doc.notes.map((note) => (
        <p key={note} className="mt-1.5 text-2xs text-text-2">{note}</p>
      ))}
    </section>
  );
}
