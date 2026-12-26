// What Direction D v31 puts at the stage's lower left and right edge: the model's axes as the camera sees them (a
// press goes from the front to three quarters and back), the turntable that turns the model by degrees, and the
// column of inspection tools at the right. Each reads and moves the viewport through its handle; nothing here reads
// or writes a file. Their rules are navRules.ts.

import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type RefObject } from "react";
import { Magnet, RotateCcw, X, type LucideIcon } from "lucide-react";
import type { ViewportHandle } from "../../components/ModelViewport";
import { cx } from "../../components/ui/primitives";
import { AXIS_MARKS, axisAt, backToFront, degreesOf, radiansOf, TURN, TURN_MARKS, turnAt, turnKey } from "./navRules.ts";

/** The stage's viewport and the way to be told of every picture it draws (the answer ends the telling). */
export interface StageLook { view: RefObject<ViewportHandle | null>; drawn: (told: () => void) => () => void }

/** The model's X, Y and Z as the camera sees them, drawn again with every picture of the stage. */
export function AxisCube({ look, onClick, title, room }: { look: StageLook; onClick: () => void; title: string; /** Where it is drawn smaller and where not at all, by the stage's width. */ room: string }) {
  const picture = useRef<SVGSVGElement>(null);
  useEffect(() => {
    // The three as first drawn, X then Y then Z: their order in the picture changes, which is which does not.
    const marks = [...(picture.current?.children ?? [])];
    let order = "";
    const draw = () => {
      const axes = look.view.current?.axes();
      const el = picture.current;
      if (!axes || !el) return;
      axes.forEach((axis, i) => {
        const { x, y, away } = axisAt(axis);
        const [line, mark] = [...(marks[i]?.children ?? [])];
        line?.setAttribute("x2", x.toFixed(2));
        line?.setAttribute("y2", y.toFixed(2));
        mark?.setAttribute("transform", `translate(${x.toFixed(2)} ${y.toFixed(2)})`);
        mark?.setAttribute("opacity", away ? "0.65" : "1");
      });
      // The nearest is drawn last, over the others.
      const back = backToFront(axes);
      if (back.join() === order) return;
      order = back.join();
      for (const i of back) if (marks[i]) el.appendChild(marks[i]);
    };
    draw();
    return look.drawn(draw);
  }, [look]);
  return (
    <button type="button" data-stage-cube title={title} aria-label={title} onClick={onClick} className={cx("grid size-[54px] shrink-0 place-items-center rounded-md transition-colors hover:bg-bg-3/50", room)}>
      <svg ref={picture} viewBox="0 0 64 64" aria-hidden className="size-full">
        {AXIS_MARKS.map(([letter, colour]) => (
          <g key={letter}>
            <line x1="32" y1="32" x2="32" y2="32" stroke={colour} strokeWidth="1.7" />
            <g transform="translate(32 32)">
              <circle r="8" fill={colour} stroke="#0004" strokeWidth="1" />
              <text y="3.5" textAnchor="middle" fontSize="10" fontWeight="700" fill="#111d30">{letter}</text>
            </g>
          </g>
        ))}
      </svg>
    </button>
  );
}

const SMALL = "grid size-6 shrink-0 place-items-center rounded-sm text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0";

/** The model turned by degrees from where a fit puts it: a scale from -180 to 180 that a drag or the arrows move, in
 *  whole degrees or every 15th. It follows a turn made elsewhere (a drag on the stage, the model turning by itself).
 *  `close`: asked to go (its X, Escape, R); the caller gives the keyboard back to the stage. */
export function Turntable({ look, close }: { look: StageLook; close: () => void }) {
  const [degrees, setDegrees] = useState(() => degreesOf(look.view.current?.turn() ?? 0));
  const [snap, setSnap] = useState(false);
  /** Where the camera stood and how the model was turned when this opened. */
  const [opened] = useState(() => look.view.current?.camera() ?? null);
  const scale = useRef<HTMLDivElement>(null);
  /** The marks themselves: the scale has room at its ends for the numbers under the first and the last. */
  const marks = useRef<HTMLDivElement>(null);
  /** The angle a drag began at, while one goes on: Escape puts it back. */
  const drag = useRef<number | null>(null);
  useEffect(() => look.drawn(() => {
    const now = look.view.current?.turn();
    if (now != null) setDegrees(degreesOf(now));
  }), [look]);
  useLayoutEffect(() => scale.current?.focus({ preventScroll: true }), []);
  const to = (next: number) => (look.view.current?.setTurn(radiansOf(next)), setDegrees(next));
  const under = (e: PointerEvent<HTMLDivElement>) => {
    const box = marks.current?.getBoundingClientRect();
    if (box) to(turnAt(e.clientX, box.left, box.width, snap || e.shiftKey));
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "Escape" || e.key.toLowerCase() === "r") {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape" && drag.current !== null) return void (to(drag.current), (drag.current = null));
      return close();
    }
    const next = turnKey(e.key, snap || e.shiftKey, degrees);
    if (next === null) return;
    e.preventDefault();
    e.stopPropagation();
    to(next);
  };
  return (
    <div role="group" aria-label="Turntable" data-stage-turntable onKeyDown={onKey} className="studio-hud absolute bottom-3 left-1/2 z-[3] w-[min(482px,calc(100%-28px))] -translate-x-1/2 rounded-md pt-1.5 pr-2 pb-2 pl-3.5">
      <div className="flex items-center gap-2 text-xs">
        <span className="font-medium text-text-0">Turntable</span>
        <output data-stage-turn className="font-mono text-2xs text-gold" aria-hidden>{degrees}°</output>
        <span className="flex-1" />
        <button type="button" aria-pressed={snap} title="Snap the turn to every 15 degrees (or hold Shift)" onClick={() => setSnap(!snap)} className={cx("inline-flex h-6 shrink-0 items-center gap-1 rounded-sm px-1.5 font-mono text-2xs transition-colors hover:bg-bg-3", snap ? "bg-bg-4 text-gold" : "text-text-1")}>
          <Magnet size={12} strokeWidth={1.75} aria-hidden />{TURN.snap}°
        </button>
        <button type="button" title="Back to where the camera stood and how the model was turned when the turntable opened" aria-label="Back to where the turntable opened" aria-disabled={opened ? undefined : true} onClick={() => opened && look.view.current?.setCamera(opened)} className={cx(SMALL, "aria-disabled:opacity-45")}>
          <RotateCcw size={13} strokeWidth={1.75} aria-hidden />
        </button>
        <button type="button" title="Close the turntable (Escape or R)" aria-label="Close the turntable" onClick={close} className={SMALL}>
          <X size={13} strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      <div ref={scale} role="slider" tabIndex={0} aria-label="Turntable angle" aria-valuemin={TURN.least} aria-valuemax={TURN.most} aria-valuenow={degrees} aria-valuetext={`${degrees} degrees`}
        title="Drag, or the arrows: a degree at a time, 15 with Shift. Home is the front; Page Up and Page Down a quarter turn"
        className="mt-1 h-[34px] cursor-ew-resize touch-none rounded-sm px-3.5 pt-1 outline-none focus-visible:ring-1 focus-visible:ring-gold/60"
        onPointerDown={(e) => { if (e.button !== 0) return; e.currentTarget.setPointerCapture(e.pointerId); drag.current = degrees; under(e); }}
        onPointerMove={(e) => drag.current !== null && under(e)}
        onLostPointerCapture={() => (drag.current = null)}
        onPointerUp={(e) => e.currentTarget.releasePointerCapture(e.pointerId)}>
        <div ref={marks} className="relative h-full">
          {TURN_MARKS.map((m, i) => (
            <span key={i} aria-hidden className="absolute top-0 flex -translate-x-1/2 flex-col items-center" style={{ left: `${m.at * 100}%` }}>
              <i className={cx("block w-px bg-text-3", m.long ? "h-2.5" : "h-1.5 opacity-60")} />
              {m.says && <small className="mt-1.5 font-mono text-2xs leading-none text-text-2">{m.says}</small>}
            </span>
          ))}
          <i aria-hidden className="absolute top-0 h-[18px] w-0.5 -translate-x-1/2 rounded-full bg-gold" style={{ left: `${((degrees - TURN.least) / (TURN.most - TURN.least)) * 100}%` }} />
        </div>
      </div>
    </div>
  );
}

/** One tool of the column. `keys`: the key that does the same while the stage has the keyboard. `off`: why it does
 *  nothing now (it keeps the keyboard and says so). `apart`: a line above it. */
export interface RailTool { id: string; icon: LucideIcon; name: string; says: string; keys?: string; /** A switch that is on. */ pressed?: boolean; /** It opens a list, which is open or not. */ open?: boolean; /** Drawn as on without being a switch (its list has something set). */ lit?: boolean; off?: string | null; apart?: boolean; run: () => void }

/** The inspection tools, a column at the stage's right edge under the camera tools. Icons alone until the pointer
 *  rests on the column or the keyboard is in it: then each says its name and its key. `quiet`: a list of the stage's
 *  tools is open, and the column keeps to its icons. Up and Down go from tool to tool. */
export function StageRail({ tools, quiet }: { tools: RailTool[]; quiet: boolean }) {
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("button")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? (at + 1) % all.length : e.key === "ArrowUp" ? (at + all.length - 1) % all.length : e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : -1;
    if (next < 0 || at < 0) return;
    e.preventDefault();
    e.stopPropagation();
    all[next]?.focus();
  };
  const wide = !quiet && "@min-[330px]:group-hover/rail:w-[186px] @min-[330px]:group-hover/rail:delay-[340ms] @min-[330px]:group-has-[:focus-visible]/rail:w-[186px]";
  return (
    <div role="group" aria-label="Inspection tools" data-stage-rail onKeyDown={onKey} className="group/rail studio-hud absolute top-[58px] right-3 z-[2] flex max-h-[calc(100%-110px)] flex-col items-end gap-0.5 overflow-y-auto rounded-md p-[3px]">
      {tools.map((t) => (
        <button key={t.id} type="button" data-stage-tool={t.id} title={t.off ?? (t.keys ? `${t.says} (${t.keys} on the stage)` : t.says)} aria-label={t.name} aria-keyshortcuts={t.keys} aria-pressed={t.pressed} aria-expanded={t.open} aria-haspopup={t.open === undefined ? undefined : "dialog"} aria-disabled={t.off ? true : undefined}
          onClick={() => !t.off && t.run()}
          className={cx("flex h-[30px] w-[30px] shrink-0 items-center justify-end overflow-hidden rounded-sm text-xs font-medium whitespace-nowrap transition-[width,background-color,color] duration-(--motion-fast) hover:bg-bg-3 hover:text-text-0 motion-reduce:transition-none aria-disabled:opacity-45 aria-disabled:hover:bg-transparent",
            wide, t.pressed || t.open || t.lit ? "bg-bg-4 text-gold" : "text-text-1", t.apart && "mt-0.5 border-t border-line pt-px")}>
          <span aria-hidden className="min-w-0 flex-1 truncate pl-2 text-left">{t.name}</span>
          {t.keys && <kbd aria-hidden className="mr-1 grid size-[18px] shrink-0 place-items-center rounded-xs bg-bg-3 font-mono text-2xs text-text-2">{t.keys}</kbd>}
          <span className="grid size-[30px] shrink-0 place-items-center"><t.icon size={16} strokeWidth={1.75} aria-hidden /></span>
        </button>
      ))}
    </div>
  );
}
