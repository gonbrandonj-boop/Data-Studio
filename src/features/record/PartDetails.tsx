// "Part details": while the stage names a model's parts (StageParts.tsx), this stands over the row's Properties
// with one part at a time: its file, its triangles, a close-up of the place its label points at, and what can be
// started there (Direction D v31, `studio19.jsx:14-49`). The row's form keeps its state under it. Nothing here reads
// or writes a file.

import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ChevronLeft, ChevronRight, Focus, Pipette, Ruler as RulerIcon, ScanEye, ScanSearch, X } from "lucide-react";
import { cx } from "../../components/ui/primitives";
import { CLOSE_UP_FIRST, CLOSE_UPS, partShown, partStep, useParts, type CloseUp, type PartAction, type PartsShown } from "./partStore.ts";
import { labelName } from "./partLabelRules.ts";

const ACTIONS: { id: PartAction; name: string; says: string; icon: typeof Focus }[] = [
  { id: "isolate", name: "Isolate", says: "This part alone is shown", icon: Focus },
  { id: "probe", name: "Sample", says: "The surface probe reads the place the label points at", icon: Pipette },
  { id: "ruler", name: "Ruler", says: "The ruler measures from the place the label points at", icon: RulerIcon },
  { id: "lens", name: "Magnify", says: "The detail lens opens on the place the label points at", icon: ScanSearch },
];
const SMALL = "grid size-7 shrink-0 place-items-center rounded-sm text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0";

export function PartDetails({ shown }: { shown: PartsShown }) {
  const marked = useParts((s) => s.marked), folded = useParts((s) => s.folded);
  const at = partShown(shown.seen, marked);
  const part = at >= 0 ? shown.seen[at]! : null;
  const [factor, setFactor] = useState<CloseUp>(CLOSE_UP_FIRST);
  const optic = useRef<HTMLCanvasElement>(null);
  // The details put aside, or taken out again, by a button here: that button is gone, and the keyboard goes to the
  // one that undoes it. Labels turned on at the stage leave the keyboard where it is.
  const byHand = useRef(false);
  const fold = (to: boolean) => ((byHand.current = true), useParts.setState({ folded: to }));
  const land = (el: HTMLButtonElement | null) => void (el && byHand.current && ((byHand.current = false), el.focus({ preventScroll: true })));
  // The part shown is the one whose label is marked on the stage.
  const now = part?.pick.part ?? null;
  useEffect(() => void (now !== useParts.getState().marked && useParts.setState({ marked: now })), [now]);
  // The close-up is the stage's own picture round the place, drawn by the stage with every picture of its own. It
  // is asked for again only when the place or the factor changes: asking makes the stage draw, and a picture of the
  // stage lays the labels again.
  const place = part ? `${part.pick.part}:${part.pick.triangle}:${factor}` : null;
  const drawn = useRef(part);
  drawn.current = part;
  useEffect(() => {
    const el = optic.current, view = shown.look.view.current;
    if (!el || !view || folded || place === null) return;
    const ask = () => {
      const scale = Math.min(window.devicePixelRatio || 1, 2);
      const wide = Math.max(1, Math.round(el.clientWidth * scale)), tall = Math.max(1, Math.round(el.clientHeight * scale));
      if (el.width !== wide || el.height !== tall) ((el.width = wide), (el.height = tall)); // a size set empties it
      const pick = drawn.current?.pick;
      if (pick) view.setLens({ to: el, at: pick.at, spot: pick, factor });
    };
    ask();
    const sized = new ResizeObserver(ask);
    sized.observe(el);
    return () => (sized.disconnect(), view.setLens(null, el)); // its own only: "Magnify" has given the lens to the stage's by now
  }, [shown.look, place, factor, folded]);

  if (folded)
    return (
      <button ref={land} type="button" data-part-details="folded" title="Part details: the parts the stage names, one at a time" onClick={() => fold(false)}
        className="studio-hud absolute top-[57px] left-3 z-[3] inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-xs font-medium text-text-0 hover:border-gold">
        <ScanEye size={14} strokeWidth={1.75} aria-hidden />Part details
      </button>
    );
  const go = (by: 1 | -1) => void (shown.seen.length > 1 && useParts.setState({ marked: shown.seen[partStep(at, shown.seen.length, by)]!.pick.part }));
  const onKey = (e: KeyboardEvent<HTMLElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const took = () => (e.preventDefault(), e.stopPropagation());
    if (e.key === "Escape") return void (took(), shown.close());
    if (e.key === "ArrowLeft") return void (took(), go(-1));
    if (e.key === "ArrowRight") (took(), go(1));
  };
  const file = part ? (shown.names[part.pick.part] ?? "") : "";
  const row = (name: string, value: string) => (
    <div className="flex items-baseline justify-between gap-3 border-b border-line py-1.5 last:border-b-0">
      <dt className="shrink-0 text-text-2">{name}</dt>
      <dd className="min-w-0 truncate text-right font-mono text-text-0" title={value}>{value}</dd>
    </div>
  );
  return (
    <section data-part-details="open" aria-label="Part details" onKeyDown={onKey} className="absolute inset-0 z-[3] flex flex-col bg-bg-0 text-xs text-text-0">
      <div className="flex min-h-[46px] shrink-0 items-center gap-1 border-b border-line bg-[var(--chrome-low)] py-1.5 pr-2 pl-3">
        <button ref={land} type="button" title="Back to the row's Properties: the labels stay on the stage" onClick={() => fold(true)} className="h-7 rounded-sm px-1.5 text-sm text-text-1 hover:bg-bg-3 hover:text-text-0">Properties</button>
        <ChevronRight size={13} strokeWidth={1.75} aria-hidden className="shrink-0 text-text-3" />
        <h2 className="min-w-0 flex-1 truncate px-1 text-sm font-semibold">Parts</h2>
        <button type="button" title="Close the part details and take the labels off the stage (Escape)" aria-label="Close part details" onClick={shown.close} className={SMALL}>
          <X size={15} strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      {!part && <p role="status" className="p-4 text-text-1">No part of the model is in the picture now. Turn the model, or frame it (F on the stage).</p>}
      {part && (
        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4">
          <div className="flex items-center gap-2">
            <i aria-hidden className="size-[27px] shrink-0 rounded-sm border border-line-strong" style={{ background: part.pick.colour ?? "transparent" }} />
            <div className="min-w-0 flex-1 leading-tight">
              <strong className="block truncate text-base font-semibold" title={file}>{labelName(file, part.pick.part)}</strong>
              <span className="block truncate text-text-2" title={file}>{file.split(/[\\/]/).pop()}</span>
            </div>
            <button type="button" title="The part before (Left)" aria-label="Previous part" aria-disabled={shown.seen.length < 2 || undefined} onClick={() => go(-1)} className={cx(SMALL, "aria-disabled:opacity-45")}>
              <ChevronLeft size={15} strokeWidth={1.75} aria-hidden />
            </button>
            {/* Said when it changes: which of the parts named on the stage this is. */}
            <span role="status" data-part-count className="shrink-0 font-mono tabular text-text-1" aria-label={`Part ${at + 1} of ${shown.seen.length}: ${labelName(file, part.pick.part)}`}>{at + 1} / {shown.seen.length}</span>
            <button type="button" title="The part after (Right)" aria-label="Next part" aria-disabled={shown.seen.length < 2 || undefined} onClick={() => go(1)} className={cx(SMALL, "aria-disabled:opacity-45")}>
              <ChevronRight size={15} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="relative overflow-hidden rounded-md border border-line bg-bg-1">
            <canvas ref={optic} data-part-closeup role="img" aria-label={`Close-up of ${labelName(file, part.pick.part)}, ${factor} times as large as the stage shows it`} className="block aspect-[4/3] w-full" />
            <div role="group" aria-label="Close-up size" className="studio-hud absolute right-2 bottom-2 flex gap-0.5 rounded-sm p-0.5">
              {CLOSE_UPS.map((f) => (
                <button key={f} type="button" aria-pressed={factor === f} onClick={() => setFactor(f)} className={cx("h-6 min-w-8 rounded-xs px-1 font-mono text-2xs", factor === f ? "bg-bg-4 text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}>{f}×</button>
              ))}
            </div>
          </div>
          {shown.seen.length > 1 && (
            <div role="group" aria-label="Parts named on the stage" className="flex flex-wrap gap-1">
              {shown.seen.map((s) => (
                <button key={s.pick.part} type="button" aria-pressed={s.pick.part === part.pick.part} title={shown.names[s.pick.part]} onClick={() => useParts.setState({ marked: s.pick.part })}
                  className={cx("inline-flex h-6 max-w-full items-center gap-1.5 rounded-sm border px-1.5", s.pick.part === part.pick.part ? "border-gold/70 bg-gold/15 text-text-0" : "border-line bg-bg-2 text-text-1 hover:text-text-0")}>
                  <i aria-hidden className="size-2.5 shrink-0 rounded-full border border-line-strong" style={{ background: s.pick.colour ?? "transparent" }} />
                  <span className="truncate">{labelName(shown.names[s.pick.part] ?? "", s.pick.part)}</span>
                </button>
              ))}
            </div>
          )}
          <dl>
            {row("Colour at the place", part.pick.colour ?? "No texture there")}
            {row("Triangles", part.triangles.toLocaleString("en-US"))}
            {row("Texture", part.pick.texture ? `${part.pick.texture[0]} × ${part.pick.texture[1]}` : "None")}
            {row("Parts of the model", `${shown.seen.length} named of ${shown.names.length}`)}
          </dl>
          <div className="grid grid-cols-2 gap-1.5">
            {ACTIONS.map((a) => {
              // A model of one part has nothing to leave out.
              const off = a.id === "isolate" && shown.names.length < 2 ? "The model is one part" : null;
              return (
                <button key={a.id} type="button" data-part-action={a.id} title={off ?? a.says} aria-disabled={off ? true : undefined} onClick={() => !off && shown.run(a.id, part.pick)}
                  className="inline-flex h-8 items-center justify-center gap-1.5 rounded-sm bg-bg-3 text-text-0 hover:bg-bg-4 aria-disabled:cursor-not-allowed aria-disabled:opacity-45 aria-disabled:hover:bg-bg-3">
                  <a.icon size={14} strokeWidth={1.75} aria-hidden />{a.name}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </section>
  );
}
