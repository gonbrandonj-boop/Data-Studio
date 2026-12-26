// The brush's settings and the picture document's own buttons, shown in the editing view's tools while painting.

import { Button, cx } from "../../../components/ui/primitives";
import { BOX } from "./EditorAside";
import { MOST_BRUSH, hexOf, rgbOf, type Brush } from "./paint";
import { KeptOffer } from "../KeptOffer";
import type { Painting } from "./usePaint";
import { ListUnchecked } from "../ListUnchecked";

const HEAD = "mb-1.5 text-xs font-semibold text-text-0";
const LABEL = "grid grid-cols-[4.5rem_minmax(0,1fr)_3.25rem] items-center gap-1.5";

/** A whole number typed into a box, kept between `low` and `high`; what was there for text that is none. */
const whole = (text: string, low: number, high: number, was: number) => {
  const n = Number(text);
  return text.trim() !== "" && Number.isFinite(n) ? Math.min(high, Math.max(low, Math.round(n))) : was;
};

export function PaintAside({ paint, brush, setBrush }: { paint: Painting; brush: Brush; setBrush: (next: Brush) => void }) {
  const { doc } = paint;
  const percent = (v: number) => Math.round(v * 100);
  const slider = (label: string, value: number, low: number, high: number, set: (v: number) => void, unit: string) => (
    <label className={LABEL}>
      <span>{label}</span>
      <input type="range" aria-label={label} className="w-full min-w-0" min={low} max={high} value={value} onChange={(e) => set(Number(e.target.value))} />
      <input aria-label={`${label}, typed`} inputMode="numeric" className={BOX} value={value} onChange={(e) => set(whole(e.target.value, low, high, value))} title={unit} />
    </label>
  );
  return (
    <section aria-label="Paint on the picture" data-paint-doc={doc?.docId} className="border-b border-line px-3 py-2.5">
      <h3 className={HEAD}>Paint on the picture</h3>
      {doc ? (
        <>
          <p className="mb-2 break-all text-2xs text-text-2" title={doc.title}>{doc.title.split(/[\\/]/).pop()}, {doc.width} by {doc.height} pixels</p>
          <div className="flex flex-col gap-1.5">
            <label className={LABEL}>
              <span>Colour</span>
              <input type="color" aria-label="Brush colour" className="h-7 w-full cursor-pointer rounded-sm border border-line-strong bg-bg-2" value={hexOf(brush.colour)} onChange={(e) => {
                const rgb = rgbOf(e.target.value);
                if (rgb) setBrush({ ...brush, colour: [...rgb, brush.colour[3]] });
              }} />
              <span className="text-right font-mono text-2xs text-text-2">{hexOf(brush.colour)}</span>
            </label>
            {slider("Alpha", brush.colour[3], 0, 255, (a) => setBrush({ ...brush, colour: [brush.colour[0], brush.colour[1], brush.colour[2], a] }), "0 to 255: what the brush paints into the picture's alpha")}
            {slider("Size", Math.round(brush.size), 1, MOST_BRUSH, (size) => setBrush({ ...brush, size }), "Across, in pixels of the picture")}
            {slider("Hardness", percent(brush.hardness), 0, 100, (v) => setBrush({ ...brush, hardness: v / 100 }), "100: the whole brush paints fully; less: it fades outwards")}
            {slider("Strength", percent(brush.strength), 1, 100, (v) => setBrush({ ...brush, strength: v / 100 }), "How much of the colour one stroke lays down, in percent")}
          </div>
          <p className="mt-2 text-2xs text-text-3">Drag on the model or on the picture beside it. Alt+click takes the colour under the pointer. The brush's size is in pixels of the picture; one drag is one step.</p>
          <div className="mt-2">
            <KeptOffer kept={doc.kept} unkept={doc.unkept} own={doc.steps > 0} busy={paint.busy} steps="strokes" bringBack={paint.bringBack} discard={paint.discardKept} />
          </div>
          <p role="status" className="mt-2 text-text-1 tabular">
            {doc.steps === 0 ? "No stroke yet." : `${doc.done} of ${doc.steps} ${doc.steps === 1 ? "stroke" : "strokes"} in effect.`} {doc.changed ? "Not in the change list." : doc.done > 0 ? "In the change list." : ""}
          </p>
          <div className="mt-2 flex flex-wrap gap-1.5">
            <Button type="button" disabled={paint.busy || !doc.changed || doc.stale || !!doc.unchecked} onClick={paint.stage} title={doc.unchecked ? "The change list was not read: Look again first" : doc.stale ? "The change list has another file here than the one these strokes were made on" : "One replacement of the picture in the client's change list: only the painted parts of the file are written over"}>Add the picture to the change list</Button>
            <Button type="button" tone="ghost" disabled={paint.busy} onClick={paint.saveAs} title="A new file in the picture's own form; the client's file stays as it is">Save the picture as…</Button>
            <Button type="button" tone="ghost" disabled={paint.busy || doc.steps === 0} onClick={paint.startOver} title="Reads the picture as the change list has it now: its strokes go">Start the picture over</Button>
          </div>
          <ListUnchecked why={doc.unchecked} archiveId={doc.archiveId} busy={paint.busy} />
          {doc.stale && <p role="alert" className="mt-2 text-warn">The change list has another file here than the one these strokes were made on: they cannot go into it. Save the picture as a new file, or start it over.</p>}
          {doc.notes.map((note) => (
            <p key={note} className="mt-1.5 text-2xs text-text-2">{note}</p>
          ))}
        </>
      ) : (
        !paint.said && <p role="status" className="text-text-2">Reading the picture…</p>
      )}
      {paint.said && <p role="alert" className={cx("text-warn", doc && "mt-2")}>{paint.said}</p>}
    </section>
  );
}
