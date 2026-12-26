// The labels of a model's parts on the stage (Direction D v31's "Label model parts", I): each part the picture
// shows is named at the stage's edge, with a line to a place of it. A label opens the surface menu for that place
// (StageSurface.tsx). The labels are laid again when the picture has rested, and their lines stay on their places
// meanwhile. Their rules are partLabelRules.ts.

import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ChevronRight, Scan } from "lucide-react";
import type { SeenPart, StagePick } from "../../components/stagePick.ts";
import type { StageLook } from "./StageNav";
import { labelLine, labelMeasures, labelName, labelStep, labelsSay, layLabels, RELAY, type PartLabel } from "./partLabelRules.ts";
import { partsGone, useParts, type PartAction } from "./partStore.ts";

const points = (line: [number, number][]) => line.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");

/** `parts`: the model's parts by name. `choose`: a label was pressed, with the place its line points at. `close`:
 *  the labels are taken away (Escape on a label). `frame`: the camera back where it shows the whole model (offered
 *  when no part is in the picture). `point` tells which part the pointer or the keyboard is on (null: none).
 *  `details`: the stage draws a table's row, whose Properties show the labelled parts' details meanwhile
 *  (partStore.ts): the table, and what the details may start at a part's place. `picked`: a label chooses its part
 *  and opens nothing (the exploded view): the part chosen now, or null. */
export function PartLabels({ look, parts, choose, close, frame, point, details, picked }: { look: StageLook; parts: string[]; choose: (pick: StagePick) => void; close: () => void; frame: () => void; point?: (part: number | null) => void; details?: { tableId: number; run: (what: PartAction, pick: StagePick) => void }; picked?: number | null }) {
  const over = useRef<HTMLDivElement>(null);
  const [laid, setLaid] = useState<{ labels: PartLabel[]; seen: Map<number, SeenPart>; w: number; h: number } | null>(null);
  const now = useRef(laid);
  now.current = laid;
  // The details beside the stage show what is labelled here, and are gone with the labels.
  const told = useRef({ parts, close, details, picked });
  told.current = { parts, close, details, picked };
  const marked = useParts((s) => (s.shown?.look === look ? s.marked : null));
  const chosen = picked === undefined ? marked : picked;
  // Gone with the labels: the details, and the part a label pointed at (a button taken away is never left, so the
  // part would stay lit, and a picture made of the view then would hold that light).
  const pointed = useRef(point);
  pointed.current = point;
  useEffect(() => () => (partsGone(look), void pointed.current?.(null)), [look]);
  const pointAt = (part: number | null) => (point?.(part), part !== null && details && useParts.setState({ marked: part }));
  useEffect(() => {
    const el = over.current;
    if (!el) return;
    let timer = 0, last = 0;
    const lay = () => {
      timer = 0;
      last = performance.now();
      const view = look.view.current, box = el.getBoundingClientRect();
      if (!view || !(box.width > 0)) return;
      const seen = view.seen();
      const anchors = seen.flatMap((s) => {
        const to = view.place(s.pick.at);
        return to?.front ? [{ part: s.pick.part, x: to.x - box.left, y: to.y - box.top }] : [];
      });
      // A part chosen in the exploded view has its label before any other (a view that draws the chosen part anew
      // draws a picture, and the labels are laid after it).
      const labels = layLabels(anchors, box.width, box.height, told.current.picked ?? null), by = new Map(seen.map((s) => [s.pick.part, s]));
      setLaid({ labels, seen: by, w: box.width, h: box.height });
      const say = told.current;
      if (say.details) useParts.setState({ shown: { tableId: say.details.tableId, look, names: say.parts, seen: labels.map((l) => by.get(l.part)!), run: (what, pick) => told.current.details?.run(what, pick), close: () => told.current.close() } });
    };
    // With every picture: each line's end stays on its place of the model (a motion moves it), and the labels are
    // laid again once the picture rests, or after a while when it does not.
    const drawn = () => {
      const view = look.view.current, at = now.current, box = el.getBoundingClientRect();
      if (view && at) {
        const m = labelMeasures(at.w, at.h);
        for (const l of at.labels) {
          const pick = at.seen.get(l.part)?.pick, line = el.querySelector<SVGGElement>(`[data-part-line="${l.part}"]`);
          const to = pick ? view.place(view.spot(pick)?.at ?? pick.at) : null;
          if (!line || !to?.front) continue;
          const x = to.x - box.left, y = to.y - box.top;
          line.querySelector("polyline")?.setAttribute("points", points(labelLine({ ...l, x, y }, m.wide, m.high)));
          line.querySelectorAll("circle").forEach((c) => (c.setAttribute("cx", x.toFixed(1)), c.setAttribute("cy", y.toFixed(1))));
        }
      }
      window.clearTimeout(timer);
      timer = window.setTimeout(lay, Math.max(0, Math.min(RELAY.rest, RELAY.most - (performance.now() - last))));
    };
    lay();
    const off = look.drawn(drawn);
    const sized = new ResizeObserver(drawn);
    sized.observe(el);
    return () => (off(), sized.disconnect(), window.clearTimeout(timer));
  }, [look]);

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const took = () => (e.preventDefault(), e.stopPropagation());
    if (e.key === "Escape") return void (took(), close());
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-part-label]")];
    const to = e.shiftKey ? null : labelStep(all.indexOf(document.activeElement as HTMLElement), all.length, e.key);
    if (to !== null) (took(), all[to]?.focus({ preventScroll: true }));
  };
  const m = laid ? labelMeasures(laid.w, laid.h) : null;
  return (
    <div ref={over} role="group" aria-label="Visible model parts" data-stage-parts onKeyDown={onKey} className="pointer-events-none absolute inset-0 z-[2] overflow-hidden">
      <span role="status" className="sr-only">{laid ? labelsSay(laid.labels.length, parts.length) : ""}</span>
      <svg aria-hidden className="absolute inset-0 size-full">
        {laid && m && laid.labels.map((l) => (
          <g key={l.part} data-part-line={l.part} className={l.part === chosen ? "opacity-100" : "opacity-75"}>
            <polyline fill="none" className="stroke-gold" strokeWidth={l.part === chosen ? 1.8 : 1.15} strokeLinejoin="round" points={points(labelLine(l, m.wide, m.high))} />
            <circle r="6" cx={l.x} cy={l.y} className="stroke-white" strokeWidth="1.2" fill={laid.seen.get(l.part)?.pick.colour ?? "var(--background-color-gold)"} fillOpacity="0.55" />
            <circle r="2.5" cx={l.x} cy={l.y} className="fill-white" />
          </g>
        ))}
      </svg>
      {laid && m && laid.labels.map((l) => {
        const seen = laid.seen.get(l.part)!, name = labelName(parts[l.part] ?? "", l.part);
        return (
          <button key={l.part} type="button" data-part-label={l.part} aria-haspopup={picked === undefined ? "menu" : undefined} aria-pressed={picked === undefined ? undefined : l.part === chosen} aria-current={l.part === chosen ? "true" : undefined}
            title={`${picked === undefined ? "Inspect" : l.part === chosen ? "Let go of" : "Select"} ${parts[l.part] ?? name}: ${seen.triangles.toLocaleString("en-US")} triangles`}
            style={{ left: l.left, top: l.top, width: m.wide, height: m.high }} onClick={() => choose(seen.pick)} onPointerEnter={() => pointAt(l.part)} onPointerLeave={() => pointAt(null)} onFocus={() => pointAt(l.part)} onBlur={() => pointAt(null)}
            className="studio-hud pointer-events-auto absolute flex items-center gap-1.5 rounded-md px-1.5 text-left text-text-0 hover:outline-2 hover:outline-gold aria-[current=true]:outline-2 aria-[current=true]:outline-gold">
            <i aria-hidden className="size-3 shrink-0 rounded-xs border border-line-strong" style={{ background: seen.pick.colour ?? "transparent" }} />
            <span className="flex min-w-0 flex-1 flex-col leading-tight">
              <strong className="truncate text-sm font-semibold">{name}</strong>
              {!m.small && <span className="truncate text-2xs text-text-2">{seen.triangles.toLocaleString("en-US")} triangles</span>}
            </span>
            {!m.small && <ChevronRight size={13} strokeWidth={1.75} aria-hidden className="shrink-0 text-text-2" />}
          </button>
        );
      })}
      {laid && laid.labels.length === 0 && (
        <button type="button" data-part-frame onClick={frame} className="studio-hud pointer-events-auto absolute top-1/2 left-1/2 inline-flex h-8 -translate-x-1/2 -translate-y-1/2 items-center gap-2 rounded-md px-3 text-xs font-medium text-text-0 hover:border-gold">
          <Scan size={14} strokeWidth={1.75} aria-hidden />Frame the model
        </button>
      )}
    </div>
  );
}
