// Notes: short notes pinned to places on the map, drawn there as pins. A new one is pinned where the selected row or
// place is, or where x and z are typed. Show looks at a note's place; Done and Take out change it at once.

import { useState } from "react";
import { Check, Eye, Plus, Trash2 } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { worldApi, type MapRef, type Note } from "../../lib/legacy/worldApi";
import { Button, TextInput, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { whenText } from "./worldWords";

const LONGEST = 500;
const placeText = (n: number) => String(Math.round(n * 10) / 10);

export default function NotesDialog({ map, notes, onNotes, here, onLook, onClose }: { map: MapRef; notes: Note[]; onNotes: (n: Note[]) => void; here: () => { x: number; z: number } | null; onLook: (n: Note) => void; onClose: () => void }) {
  const [first] = useState(here);
  const [x, setX] = useState(first ? placeText(first.x) : "");
  const [z, setZ] = useState(first ? placeText(first.z) : "");
  const [text, setText] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async (work: () => Promise<Note[]>, after?: () => void) => {
    setBusy(true);
    setProblem(null);
    try {
      onNotes(await work());
      after?.();
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const px = Number(x), pz = Number(z);
  const why = !text.trim() ? "Type the note first" : x.trim() === "" || z.trim() === "" || !Number.isFinite(px) || !Number.isFinite(pz) ? "Type where it goes: x and z" : null;
  return (
    <Modal title="Notes" width={720} onClose={onClose} footer={<Button tone="ghost" onClick={onClose}>Close</Button>}>
      <div className="flex flex-col gap-3">
        <p className="text-sm text-text-1">
          Notes are kept in the studio's own folder, never in the map's files. {first ? "A new one goes where the selected row or place is." : "Select a row or place on the map first, or type where a new one goes."}
        </p>
        <div className="flex items-end gap-2">
          <label className="flex w-20 flex-col gap-1 text-2xs text-text-2">x<TextInput value={x} onChange={(e) => setX(e.target.value)} aria-label="x of the new note" /></label>
          <label className="flex w-20 flex-col gap-1 text-2xs text-text-2">z<TextInput value={z} onChange={(e) => setZ(e.target.value)} aria-label="z of the new note" /></label>
          <label className="flex min-w-0 flex-1 flex-col gap-1 text-2xs text-text-2">
            Note
            <TextInput value={text} maxLength={LONGEST} placeholder="What is to be done here" onChange={(e) => setText(e.target.value)} aria-label="The new note" />
          </label>
          <WithReason reason={why}>
            <Button icon={Plus} disabled={busy || why !== null} onClick={() => void run(() => worldApi.noteAdd(map, px, pz, text), () => setText(""))}>Pin it</Button>
          </WithReason>
        </div>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!notes.length && <p className="text-sm text-text-1">This map has no notes.</p>}
        {notes.length > 0 && (
          <ul className="divide-y divide-line rounded-sm border border-line">
            {notes.map((n) => (
              <li key={n.id} className="flex items-center gap-2 px-3 py-1.5 text-sm">
                <div className="flex min-w-0 flex-1 flex-col">
                  <span className={n.done ? "text-text-2 line-through" : "text-text-0"} data-selectable>{n.text}</span>
                  <span className="text-2xs text-text-2">At {placeText(n.x)}, {placeText(n.z)} · {whenText(n.at)}</span>
                </div>
                <Button icon={Eye} onClick={() => onLook(n)} title="Look at this note's place">Show</Button>
                <Button icon={Check} disabled={busy} onClick={() => void run(() => worldApi.noteSet(map, n.id, !n.done, false))}>{n.done ? "Open again" : "Done"}</Button>
                <Button icon={Trash2} tone="ghost" disabled={busy} onClick={() => void run(() => worldApi.noteSet(map, n.id, null, true))} title="Take this note out">Take out</Button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}
