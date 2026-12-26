// The stage's three inspection tools (Direction D v31): the ruler between two points of the model, the surface probe
// that says what one triangle is, and the detail lens that shows the picture larger round a point. Each takes the
// stage's presses while it waits for a point, keeps its points as places of the model's surface (a part, a triangle
// and where in it: they stay on the surface while the camera goes round it and while a motion moves it), and follows
// both by drawing again with every picture of the stage. Nothing here reads or writes a file. Their rules are
// probeRules.ts.

import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { Focus, Pipette, RotateCcw, Ruler as RulerIcon, ScanSearch, X } from "lucide-react";
import type { PressAt, Spot, StagePick } from "../../components/stagePick.ts";
import { cx } from "../../components/ui/primitives";
import type { StageLook } from "./StageNav";
import { aimMoved, arrowStep, dockOf, labelAt, leaderOf, LENS_FACTORS, LENS_FIRST, lensFlips, measured, opticHigh, pinAt, probeSays, probeWaits, READOUT, rulerSays, type LensFactor } from "./probeRules.ts";

type V3 = [number, number, number];

/** What every one of the three is given: the stage's viewport, the place a press on the stage's picture is sent
 *  to (the tool takes it while it waits for a point and gives it back), and the way to be closed, which also gives
 *  the keyboard back to the stage. */
interface ToolProps { look: StageLook; press: RefObject<((at: PressAt) => void) | null>; close: () => void; /** The place of the model the tool starts from (the surface menu's): its first point is taken already. */ from?: StagePick | null }

const SMALL = "grid size-6 shrink-0 place-items-center rounded-sm text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0";
const BAR = "studio-hud absolute top-[52px] left-1/2 z-[2] flex max-w-[calc(100%-24px)] -translate-x-1/2 items-center gap-1.5 rounded-sm py-px pr-[3px] pl-2 text-xs text-text-0";
const partName = (parts: string[], i: number) => parts[i] ?? `Part ${i + 1}`;
/** A part's file without its folders: the folders fill a narrow panel and say the least (the hint has all of it). */
const leaf = (name: string) => name.split(/[\\/]/).pop() || name;
const stageOf = (from: Element | null) => from?.closest<HTMLElement>("[data-stage-keys]") ?? null;
const middleOf = (el: Element) => { const box = el.getBoundingClientRect(); return { x: box.left + box.width / 2, y: box.top + box.height / 2 }; };

/** The stage shows a crosshair while a tool waits for a point. */
function useCrosshair(on: boolean, from: RefObject<Element | null>) {
  useEffect(() => {
    const stage = stageOf(from.current);
    if (!stage || !on) return;
    stage.style.cursor = "crosshair";
    return () => void (stage.style.cursor = "");
  }, [on, from]);
}

/** While `take` is given, a press on the stage's picture is this tool's. */
function usePress(press: ToolProps["press"], take: ((at: PressAt) => void) | null) {
  const taken = useRef(take);
  taken.current = take;
  const on = take !== null;
  useEffect(() => {
    if (!on) return;
    const mine = (at: PressAt) => taken.current?.(at);
    press.current = mine;
    return () => void (press.current === mine && (press.current = null));
  }, [press, on]);
}

/** A button of a tool that goes away with what it did (Pick, Measure again, the keyboard's aim) would take the
 *  keyboard with it, and the stage's keys would be dead: the stage has it then. `step` changes with each such
 *  change of the tool. */
function useKeysKept(from: RefObject<Element | null>, step: unknown) {
  useEffect(() => {
    if (!document.activeElement || document.activeElement === document.body) stageOf(from.current)?.focus({ preventScroll: true });
  }, [from, step]);
}

/** Escape on one of a tool's own buttons closes the tool. */
const escapes = (close: () => void) => (e: KeyboardEvent) => {
  if (e.key !== "Escape" || e.ctrlKey || e.metaKey || e.altKey) return;
  e.preventDefault();
  e.stopPropagation();
  close();
};

/** For the keyboard, while a tool waits for a point: a mark the arrows move over the stage (ten pixels with Shift);
 *  Enter or Space presses the stage under it. It is reached by Tab and seen only while it has the keyboard, and the
 *  pointer goes through it to the model. */
function Aim({ says, take, close }: { says: string; take: (at: PressAt) => void; close: () => void }) {
  const [by, setBy] = useState<[number, number]>([0, 0]);
  return (
    <button type="button" data-stage-aim aria-label={`${says}. The arrows move this mark over the model, 10 with Shift; Enter takes the place under it`}
      style={{ left: `clamp(8px, calc(50% + ${by[0]}px), calc(100% - 8px))`, top: `clamp(8px, calc(50% + ${by[1]}px), calc(100% - 8px))` }} // on the stage, whatever size it is given later
      className="pointer-events-none absolute z-[3] grid size-[23px] -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full border-[1.5px] border-gold bg-gold/10 opacity-0 focus-visible:opacity-100"
      onKeyDown={(e) => {
        const step = e.ctrlKey || e.metaKey || e.altKey ? null : arrowStep(e.key, e.shiftKey);
        if (!step) return escapes(close)(e);
        e.preventDefault();
        e.stopPropagation();
        const room = stageOf(e.currentTarget)?.getBoundingClientRect();
        setBy((from) => aimMoved(from, step, room?.width ?? 0, room?.height ?? 0));
      }}
      onClick={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        take({ x: box.left + box.width / 2, y: box.top + box.height / 2, shift: false, alt: false });
      }}>
      <i aria-hidden className="size-1 rounded-full bg-text-0" />
    </button>
  );
}

/** The ruler: two points pressed on the model, the line between them and how far they are apart in the model's own
 *  units. The points stay on the model while the camera goes round it, and on its surface while a motion moves it:
 *  the number is the distance as the model stands now. */
export function Ruler({ look, press, close, from }: ToolProps) {
  const [points, setPoints] = useState<StagePick[]>(() => (from ? [from] : []));
  const [missed, setMissed] = useState(false);
  /** The distance as the model stood when the second point was taken: said once. */
  const [said, setSaid] = useState("");
  const over = useRef<SVGSVGElement>(null);
  const label = useRef<HTMLOutputElement>(null);
  const take = (at: PressAt) => {
    if (at.shift || at.alt) return;
    const view = look.view.current;
    const hit = view?.pick(at.x, at.y);
    setMissed(!hit);
    if (!hit) return;
    const first = points[0];
    if (first) setSaid(measured(view?.spot(first)?.at ?? first.at, hit.at)); // the first where a motion has it now
    setPoints([...points, hit]);
  };
  usePress(press, points.length >= 2 ? null : take);
  useCrosshair(points.length < 2, over);
  useKeysKept(over, points.length);
  useEffect(() => {
    const draw = () => {
      const el = over.current, view = look.view.current;
      if (!el || !view) return;
      const box = el.getBoundingClientRect();
      const now = points.map((p) => view.spot(p)?.at ?? p.at);
      const at = now.map((p) => view.place(p)).map((p) => (p?.front ? { x: p.x - box.left, y: p.y - box.top } : null));
      el.querySelectorAll<SVGCircleElement>("circle").forEach((dot, i) => {
        const p = at[i];
        dot.style.display = p ? "" : "none";
        if (p) (dot.setAttribute("cx", p.x.toFixed(1)), dot.setAttribute("cy", p.y.toFixed(1)));
      });
      const [a, b] = at;
      const both = !!a && !!b;
      el.querySelectorAll<SVGLineElement>("line").forEach((line) => {
        line.style.display = both ? "" : "none";
        if (both) (line.setAttribute("x1", a.x.toFixed(1)), line.setAttribute("y1", a.y.toFixed(1)), line.setAttribute("x2", b.x.toFixed(1)), line.setAttribute("y2", b.y.toFixed(1)));
      });
      const says = label.current;
      if (!says) return;
      says.style.display = both ? "" : "none"; // a point behind the eye has no place in the picture
      if (!both) return;
      const to = labelAt(a, b, box.width, box.height);
      says.style.left = `${to.x}px`;
      says.style.top = `${to.y}px`;
      const far = measured(now[0]!, now[1]!);
      if (says.textContent !== far) says.textContent = far;
    };
    draw();
    return look.drawn(draw);
  }, [look, points]);
  const says = rulerSays(points.length, missed);
  return (
    <>
      <svg ref={over} aria-hidden className="pointer-events-none absolute inset-0 z-[1] size-full overflow-hidden">
        <line className="stroke-bg-0/80" strokeWidth="3.3" strokeLinecap="round" />
        <line className="stroke-text-0" strokeWidth="1.3" strokeDasharray="4 2" />
        <circle r="4" className="fill-gold stroke-bg-0" strokeWidth="1" />
        <circle r="4" className="fill-gold stroke-bg-0" strokeWidth="1" />
      </svg>
      {/* Its number is written with every picture of the stage: see `draw`. */}
      {points.length === 2 && <output ref={label} aria-hidden data-stage-measure className="studio-hud pointer-events-none absolute z-[1] -translate-x-1/2 -translate-y-1/2 rounded-sm border-gold/70 px-1.5 py-px font-mono text-xs whitespace-nowrap text-text-0" />}
      {points.length < 2 && <Aim says={says} take={take} close={close} />}
      <div role="group" aria-label="Ruler" data-stage-ruler onKeyDown={escapes(close)} className={BAR}>
        <RulerIcon size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-gold" />
        {/* Said once when it is measured, as the model stood then; the number over the line follows the model. */}
        <span role="status" className="truncate">{says}{points.length === 2 && <span className="sr-only">: {said}</span>}</span>
        {points.length === 2 && (
          <button type="button" title="Measure again" aria-label="Measure again" onClick={() => (setPoints([]), setMissed(false))} className={SMALL}>
            <RotateCcw size={13} strokeWidth={1.75} aria-hidden />
          </button>
        )}
        <button type="button" title="Close the ruler (M or Escape on the stage)" aria-label="Close ruler" onClick={close} className={SMALL}>
          <X size={13} strokeWidth={1.75} aria-hidden />
        </button>
      </div>
    </>
  );
}

/** The surface probe: one press on the model says which part is there, which of its triangles, where on its
 *  texture, and what colour the texture holds there (as the file has it: no light on it). `isolate`: that part
 *  alone is shown, and the probe ends. */
export function Probe({ look, press, close, parts, isolate, from }: ToolProps & { parts: string[]; isolate: (part: number) => void }) {
  const [hit, setHit] = useState<StagePick | null>(from ?? null);
  const [dock, setDock] = useState<"left" | "right">("right");
  const [missed, setMissed] = useState(false);
  const over = useRef<SVGSVGElement>(null);
  const take = (at: PressAt) => {
    if (at.shift || at.alt) return;
    const found = look.view.current?.pick(at.x, at.y);
    setMissed(!found); // a press beside the model reads nothing, and says so
    if (found) setHit(found);
  };
  usePress(press, hit ? null : take);
  useCrosshair(!hit, over);
  useKeysKept(over, hit);
  useEffect(() => {
    let side: "left" | "right" | undefined; // of this reading: chosen with its first picture, then kept unless the point goes well across
    const draw = () => {
      const el = over.current, view = look.view.current;
      if (!el || !view || !hit) return;
      const box = el.getBoundingClientRect();
      const at = (p: V3) => { const to = view.place(p); return to?.front ? { x: to.x - box.left, y: to.y - box.top } : null; };
      const now = view.spot(hit) ?? hit; // where a motion has the triangle now
      const point = at(now.at);
      const corners = now.corners.map(at);
      el.style.display = point ? "" : "none";
      if (!point) return;
      side = dockOf(point.x, box.width, side);
      setDock(side);
      el.querySelector("polygon")?.setAttribute("points", corners.every(Boolean) ? corners.map((c) => `${c!.x.toFixed(1)},${c!.y.toFixed(1)}`).join(" ") : "");
      el.querySelectorAll("circle").forEach((ring) => (ring.setAttribute("cx", point.x.toFixed(1)), ring.setAttribute("cy", point.y.toFixed(1))));
      const leader = leaderOf(point, box.width, box.height, side);
      el.querySelector("polyline")?.setAttribute("points", leader ? leader.map((c) => `${c.x.toFixed(1)},${c.y.toFixed(1)}`).join(" ") : "");
    };
    draw();
    return look.drawn(draw);
  }, [look, hit]);
  const row = (name: string, value: string) => (
    <div className="flex items-baseline justify-between gap-2">
      <dt className="text-text-2">{name}</dt>
      <dd className="truncate font-mono text-text-0">{value}</dd>
    </div>
  );
  return (
    <>
      {/* One place that says what the probe waits for and what it read: it is there before and after a reading. */}
      <span role="status" className="sr-only">{hit ? probeSays(partName(parts, hit.part), hit.colour, hit.triangle) : probeWaits(missed)}</span>
      <svg ref={over} aria-hidden className="pointer-events-none absolute inset-0 z-[1] size-full overflow-hidden">
        {hit && (
          <>
            <polygon className="fill-gold/20 stroke-gold" strokeWidth="1" strokeLinejoin="round" />
            <polyline fill="none" className="stroke-gold" strokeWidth="1" strokeDasharray="3 3" />
            <circle r="8" fill="none" className="stroke-bg-0/80" strokeWidth="3" />
            <circle r="8" fill="none" className="stroke-gold" strokeWidth="1.4" />
            <circle r="2.4" className="fill-gold" />
          </>
        )}
      </svg>
      {!hit && <Aim says={probeWaits(missed)} take={take} close={close} />}
      {!hit && (
        <div role="group" aria-label="Surface probe" data-stage-probe="waiting" onKeyDown={escapes(close)} className={BAR}>
          <Pipette size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-gold" />
          <span aria-hidden className="truncate">{probeWaits(missed)}</span>
          <button type="button" title="Close the surface probe (P or Escape on the stage)" aria-label="Close surface probe" onClick={close} className={SMALL}>
            <X size={13} strokeWidth={1.75} aria-hidden />
          </button>
        </div>
      )}
      {hit && (
        <div role="group" aria-label="Surface probe" data-stage-probe="read" data-dock={dock} onKeyDown={escapes(close)}
          style={{ width: `min(${READOUT.wide}px, calc(100% - 66px))`, top: READOUT.top, ...(dock === "left" ? { left: READOUT.left } : { right: READOUT.right }) }}
          className="studio-hud absolute z-[2] flex max-h-[calc(100%-60px)] flex-col gap-1.5 overflow-y-auto rounded-md px-[11px] pt-2 pb-2.5 text-xs @max-[450px]:max-w-[151px] @max-[450px]:p-1.5">
          <div className="flex items-center gap-1">
            <strong className="min-w-0 flex-1 truncate font-medium text-text-0" title={partName(parts, hit.part)}>{leaf(partName(parts, hit.part))}</strong>
            <button type="button" title="Close the surface probe (P or Escape on the stage)" aria-label="Close surface probe" onClick={close} className={SMALL}>
              <X size={13} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
          <div className="flex items-center gap-2">
            <span aria-hidden className="size-[30px] shrink-0 rounded-sm border border-line-strong" style={{ background: hit.colour ?? "transparent" }} />
            <div className="min-w-0">
              <div className="truncate text-text-1">{hit.colour ? "Its texture here" : hit.texture ? "No texture place here" : "No texture"}</div>
              {hit.colour && <code data-stage-colour className="font-mono text-text-0">{hit.colour}</code>}
            </div>
          </div>
          <dl className="flex flex-col gap-0.5">
            {row("Triangle", String(hit.triangle + 1))}
            {hit.uv && row("UV", `${hit.uv[0].toFixed(3)}, ${hit.uv[1].toFixed(3)}`)}
            {hit.texture && row("Texture", `${hit.texture[0]} × ${hit.texture[1]}`)}
          </dl>
          <div className="flex gap-1">
            <button type="button" title="Isolate sampled part: this part alone is shown" onClick={() => isolate(hit.part)} className="inline-flex h-6 flex-1 items-center justify-center gap-1 rounded-sm bg-bg-3 text-text-0 hover:bg-bg-4">
              <Focus size={12} strokeWidth={1.75} aria-hidden />Isolate
            </button>
            <button type="button" title="Sample again: press another place of the model" onClick={() => (setHit(null), setMissed(false))} className="inline-flex h-6 flex-1 items-center justify-center gap-1 rounded-sm bg-bg-3 text-text-0 hover:bg-bg-4">
              <Pipette size={12} strokeWidth={1.75} aria-hidden />Pick
            </button>
          </div>
        </div>
      )}
    </>
  );
}

/** The detail lens: the stage's picture round a point, two, four or eight times as large as the stage shows it now.
 *  It opens on what is at the middle of the stage; a press on the stage, a drag of its pin or the arrows on the pin
 *  aim it elsewhere. On the model it holds that place of the surface, wherever a motion has it. `frame`: the camera
 *  is brought that near to the point, and the lens closes. */
export function Lens({ look, press, close, parts, frame, from }: ToolProps & { parts: string[]; frame: (at: V3, factor: LensFactor) => void }) {
  const [aim, setAim] = useState<{ at: V3; part: number | null; spot: Spot | null } | null>(() => (from ? { at: from.at, part: from.part, spot: from } : null));
  // "Magnify here" starts at the least factor, as the reference's does (view.jsx:86): the place is known already.
  const [factor, setFactor] = useState<LensFactor>(from ? LENS_FACTORS[0] : LENS_FIRST);
  const [seen, setSeen] = useState(true);
  const [flip, setFlip] = useState(false);
  const [high, setHigh] = useState(100);
  const over = useRef<SVGSVGElement>(null);
  const optic = useRef<HTMLCanvasElement>(null);
  const pin = useRef<HTMLButtonElement>(null);
  /** While the pin is dragged: how far from its middle it was taken hold of. */
  const drag = useRef<{ x: number; y: number } | null>(null);
  const aimAt = (x: number, y: number) => {
    const view = look.view.current;
    // Never off the stage: a point there could not be seen, and the arrows could not bring it back.
    const box = over.current?.getBoundingClientRect();
    if (box) (x = Math.min(box.right - 8, Math.max(box.left + 8, x))), (y = Math.min(box.bottom - 8, Math.max(box.top + 8, y)));
    const hit = view?.pick(x, y);
    if (hit) return setAim({ at: hit.at, part: hit.part, spot: hit });
    const free = view?.free(x, y);
    if (free) setAim({ at: free, part: null, spot: null });
  };
  /** Where the point aimed at is now. */
  const aimed = () => (aim ? (aim.spot && look.view.current?.spot(aim.spot)?.at) || aim.at : null);
  // It opens on what is at the middle of the stage, and is as high as the stage has room for.
  useLayoutEffect(() => {
    const el = over.current;
    if (!el) return;
    const fits = () => {
      const box = el.getBoundingClientRect();
      setHigh(opticHigh(box.width, box.height));
      return box;
    };
    const box = fits();
    if (!from) aimAt(box.left + box.width / 2, box.top + box.height / 2);
    const sized = new ResizeObserver(fits);
    sized.observe(el);
    return () => sized.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  usePress(press, (at) => !at.shift && !at.alt && aimAt(at.x, at.y));
  useCrosshair(true, over);
  // The lens's own picture, drawn by the viewport with every picture of the stage. Its canvas is given a size only
  // when the size changed (a size set empties a canvas: set with every aim, a dragged pin would show nothing), and
  // the view is told what to draw apart from that.
  const shown = useRef<{ at: V3; spot: Spot | null; factor: number } | null>(null);
  useEffect(() => {
    const el = optic.current;
    if (!el) return;
    const size = () => {
      const scale = Math.min(window.devicePixelRatio || 1, 2); // the stage's own
      const wide = Math.max(1, Math.round(el.clientWidth * scale)), tall = Math.max(1, Math.round(el.clientHeight * scale));
      if (el.width === wide && el.height === tall) return;
      el.width = wide;
      el.height = tall;
      if (shown.current) look.view.current?.setLens({ to: el, ...shown.current }); // emptied: drawn again
    };
    size();
    const sized = new ResizeObserver(size);
    sized.observe(el);
    return () => (sized.disconnect(), look.view.current?.setLens(null));
  }, [look]);
  useEffect(() => {
    const el = optic.current;
    shown.current = aim ? { at: aim.at, spot: aim.spot, factor } : null;
    if (el) look.view.current?.setLens(shown.current ? { to: el, ...shown.current } : null);
  }, [look, aim, factor]);
  useEffect(() => {
    const draw = () => {
      const el = over.current, view = look.view.current;
      if (!el || !view || !aim) return;
      const box = el.getBoundingClientRect();
      const to = view.place((aim.spot && view.spot(aim.spot)?.at) || aim.at);
      if (!to) return;
      const point = { x: to.x - box.left, y: to.y - box.top };
      setSeen(to.seen);
      const glass = optic.current;
      const flips = lensFlips(point, glass?.clientWidth ?? 0, glass?.clientHeight ?? 0);
      setFlip(flips);
      const at = pinAt(point, box.width, box.height);
      if (pin.current) (pin.current.style.left = `${at.x}px`, pin.current.style.top = `${at.y}px`);
      // A line from the lens's edge to the point it shows.
      const panel = glass?.closest<HTMLElement>("[data-stage-lens]")?.getBoundingClientRect();
      const line = el.querySelector("line");
      if (line && panel) {
        line.setAttribute("x1", ((flips ? panel.left : panel.right) - box.left).toFixed(1));
        line.setAttribute("y1", (panel.top + panel.height / 2 - box.top).toFixed(1));
        line.setAttribute("x2", at.x.toFixed(1));
        line.setAttribute("y2", at.y.toFixed(1));
      }
    };
    draw();
    return look.drawn(draw);
  }, [look, aim, flip, high]);
  const onPin = (e: KeyboardEvent) => {
    const move = e.ctrlKey || e.metaKey || e.altKey ? null : arrowStep(e.key, e.shiftKey);
    if (!move) return escapes(close)(e);
    e.preventDefault();
    e.stopPropagation();
    // From where the pin is drawn: a point the camera left behind comes back from the stage's edge.
    const now = middleOf(e.currentTarget);
    aimAt(now.x + move[0], now.y + move[1]);
  };
  return (
    <>
      <svg ref={over} aria-hidden className="pointer-events-none absolute inset-0 z-[1] size-full overflow-hidden">
        <line className="stroke-gold/70" strokeWidth="1" />
      </svg>
      <button ref={pin} type="button" data-stage-pin aria-label="Drag focus point" title="Drag focus point: the lens shows what is under it. The arrows move it a pixel, 10 with Shift"
        className="absolute z-[3] grid size-[31px] -translate-x-1/2 -translate-y-1/2 cursor-move touch-none place-items-center rounded-full border-[1.5px] border-gold bg-gold/10"
        onKeyDown={onPin}
        onPointerDown={(e) => { if (e.button !== 0) return; e.currentTarget.setPointerCapture(e.pointerId); const from = middleOf(e.currentTarget); drag.current = { x: e.clientX - from.x, y: e.clientY - from.y }; }}
        onPointerMove={(e) => drag.current && aimAt(e.clientX - drag.current.x, e.clientY - drag.current.y)}
        onPointerUp={(e) => e.currentTarget.releasePointerCapture(e.pointerId)}
        onLostPointerCapture={() => (drag.current = null)}>
        <i aria-hidden className="size-1 rounded-full bg-text-0" />
      </button>
      <div role="group" aria-label="Detail lens" data-stage-lens onKeyDown={escapes(close)} className={cx("studio-hud absolute top-[54px] z-[3] flex w-[clamp(170px,34cqw,306px)] flex-col overflow-hidden rounded-md text-xs @max-[530px]:top-[49px] @max-[530px]:w-[clamp(131px,33cqw,179px)]", flip ? "right-[59px]" : "left-[13px] @max-[530px]:left-2")}>
        <div className="flex items-center gap-1.5 py-0.5 pr-0.5 pl-2">
          <ScanSearch size={14} strokeWidth={1.75} aria-hidden className="shrink-0 text-gold" />
          <span role="status" title={aim?.part != null ? partName(parts, aim.part) : undefined} className="min-w-0 flex-1 truncate font-medium text-text-0">{aim?.part != null ? leaf(partName(parts, aim.part)) : "Free point"}</span>
          <button type="button" title="Close the detail lens (Z or Escape on the stage)" aria-label="Close detail lens" onClick={close} className={SMALL}>
            <X size={13} strokeWidth={1.75} aria-hidden />
          </button>
        </div>
        <div className="relative bg-bg-0" style={{ height: high }}>
          <canvas ref={optic} role="img" aria-label={`The model round the focus point, ${factor} times as large`} className="block size-full" />
          {!seen && <span className="absolute inset-0 grid place-items-center bg-bg-0 text-text-2">Off screen</span>}
        </div>
        <div className="flex items-center gap-0.5 p-0.5">
          {LENS_FACTORS.map((f) => (
            <button key={f} type="button" aria-pressed={factor === f} title={`Inspect at ${f}×`} onClick={() => setFactor(f)} className={cx("h-6 min-w-7 rounded-sm px-1 font-mono transition-colors hover:bg-bg-3", factor === f ? "bg-bg-4 text-gold" : "text-text-1")}>
              {f}×
            </button>
          ))}
          <span className="flex-1" />
          <button type="button" title="Frame inspected detail: the camera goes this near to the point, and the lens closes" aria-label="Frame inspected detail" aria-disabled={aim ? undefined : true} onClick={() => { const at = aimed(); if (at) frame(at, factor); }} className={cx(SMALL, "aria-disabled:opacity-45")}>
            <Focus size={13} strokeWidth={1.75} aria-hidden />
          </button>
        </div>
      </div>
    </>
  );
}
