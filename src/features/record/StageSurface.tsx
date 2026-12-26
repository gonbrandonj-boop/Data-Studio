// The stage's surface menu (Direction D v31's "Spot17"): Shift with a right press on the model, or Shift+F10 or the
// menu key while the stage has the keyboard, offers what can be done with that place of the model: the lens, the
// probe and the ruler started there, its part left alone; beside the model, the view's own lists. Its rules are
// surfaceRules.ts; what each line does is the stage tools' (StageTools.tsx).

import { Fragment, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { Bookmark, Box, Focus, Layers, Layers3, Pipette, Ruler as RulerIcon, Scan, ScanSearch, Sun, type LucideIcon } from "lucide-react";
import type { StagePick } from "../../components/stagePick.ts";
import type { StageLook } from "./StageNav";
import { entryOf, entryStep, menuAt, menuSays, menuWide, STILL, type SurfaceEntry, type SurfaceId } from "./surfaceRules.ts";

/** Where the menu was asked for: a place of the stage (pixels from its left and top), and what of the model is
 *  there (null: the place is beside the model). */
export interface SurfaceAt { x: number; y: number; hit: StagePick | null }

const ICONS: Record<SurfaceId, LucideIcon> = { lens: ScanSearch, probe: Pipette, ruler: RulerIcon, isolate: Focus, sides: Box, light: Sun, tools: Layers3, all: Layers, frame: Scan, views: Bookmark };
const leaf = (name: string) => name.split(/[\\/]/).pop() || name;
const stageOf = (from: Element | null) => from?.closest<HTMLElement>("[data-stage-keys]") ?? null;

/** Tells `ask` when the menu is asked for on the stage: with a place of the window when Shift was held and the
 *  right button pressed and let go in one place; with null when the keyboard asked (the menu key, Shift+F10) while
 *  the stage itself had it. A right press that slid the picture asks for nothing, and one without Shift is left to
 *  whoever else wants it (the row's quick tools). `from`: an element inside the stage. */
export function useSurfaceAsk(from: RefObject<Element | null>, ask: (at: { x: number; y: number } | null) => void) {
  const asked = useRef(ask);
  asked.current = ask;
  useEffect(() => {
    const stage = stageOf(from.current);
    if (!stage) return;
    let pressed: { x: number; y: number; shift: boolean } | null = null;
    const down = (e: PointerEvent) => void (pressed = e.button === 2 ? { x: e.clientX, y: e.clientY, shift: e.shiftKey } : null);
    const menu = (e: MouseEvent) => {
      const began = pressed;
      pressed = null;
      if (began ? !began.shift : document.activeElement !== stage || e.target !== stage) return;
      e.preventDefault(); // never the window's own menu here
      e.stopPropagation(); // nor the quick tools' as well
      if (!began) asked.current(null);
      else if (Math.hypot(e.clientX - began.x, e.clientY - began.y) <= STILL) asked.current({ x: e.clientX, y: e.clientY });
    };
    stage.addEventListener("pointerdown", down, true);
    stage.addEventListener("contextmenu", menu);
    return () => (stage.removeEventListener("pointerdown", down, true), stage.removeEventListener("contextmenu", menu));
  }, [from]);
}

/** `parts`: the model's parts by name. `lines`: what it offers. `run`: a line was chosen (the caller closes the menu
 *  and gives the keyboard back to the stage first). `close`: closed with nothing chosen; `back` says the keyboard
 *  goes to the stage (Escape, another size of the window), not left where a press or Tab took it. */
export function SurfaceMenu({ at, parts, lines, look, run, close }: { at: SurfaceAt; parts: string[]; lines: SurfaceEntry[]; look: StageLook; run: (id: SurfaceId) => void; close: (back: boolean) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const pin = useRef<HTMLElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number; wide: number } | null>(null);
  const closed = useRef(close);
  closed.current = close;
  // It stands by the place asked for, inside the stage whatever room that has.
  useLayoutEffect(() => {
    const el = box.current, stage = stageOf(el);
    if (!el || !stage) return;
    const wide = menuWide(stage.clientWidth);
    el.style.width = `${wide}px`;
    setPos({ ...menuAt(at.x, at.y, stage.clientWidth, stage.clientHeight, wide, el.offsetHeight), wide });
  }, [at]);
  // Its first line has the keyboard, once it is in its place and seen (what is not seen takes no keyboard).
  const placed = pos !== null;
  useLayoutEffect(() => void (placed && box.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus({ preventScroll: true })), [placed]);
  // A press, the wheel or the keyboard gone elsewhere closes it and leaves the keyboard where it went; another size
  // of the window closes it with the keyboard back on the stage.
  useEffect(() => {
    // The column's own button is not "elsewhere": its press closes the menu itself (StageTools.tsx), where a close
    // here would be followed by the same press opening it again.
    const away = (e: Event) => void (box.current?.contains(e.target as Node) || (e.target as Element | null)?.closest?.('[data-stage-tool="surface"]') || closed.current(false));
    const sized = () => closed.current(true);
    document.addEventListener("pointerdown", away, true);
    document.addEventListener("wheel", away, true);
    document.addEventListener("focusin", away);
    window.addEventListener("resize", sized);
    return () => {
      document.removeEventListener("pointerdown", away, true);
      document.removeEventListener("wheel", away, true);
      document.removeEventListener("focusin", away);
      window.removeEventListener("resize", sized);
    };
  }, []);
  // The mark on the place stays on it while a motion moves the model.
  const hit = at.hit;
  useEffect(() => {
    if (!hit) return;
    const draw = () => {
      const el = pin.current, view = look.view.current, stage = stageOf(el);
      if (!el || !view || !stage) return;
      const to = view.place(view.spot(hit)?.at ?? hit.at), from = stage.getBoundingClientRect();
      el.style.display = to?.front ? "" : "none";
      if (to?.front) ((el.style.left = `${to.x - from.left}px`), (el.style.top = `${to.y - from.top}px`));
    };
    draw();
    return look.drawn(draw);
  }, [look, hit]);

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const took = () => (e.preventDefault(), e.stopPropagation());
    if (e.key === "Escape") return void (took(), close(true));
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[role=menuitem]")];
    const to = entryStep(all.indexOf(document.activeElement as HTMLElement), all.length, e.key, e.shiftKey);
    if (to !== null) return void (took(), all[to]?.focus({ preventScroll: true }));
    const line = e.shiftKey || e.repeat ? null : entryOf(lines, e.key);
    if (line) (took(), run(line.id));
  };
  const name = hit ? leaf(parts[hit.part] ?? `Part ${hit.part + 1}`) : null;
  return (
    <>
      {hit && <i ref={pin} aria-hidden data-stage-surface-pin className="pointer-events-none absolute z-[4] size-[15px] -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white bg-gold shadow-[0_0_0_4px_color-mix(in_srgb,var(--background-color-gold)_30%,transparent)]" style={{ left: at.x, top: at.y }} />}
      <div ref={box} role="menu" aria-label={menuSays(name)} data-stage-surface={hit ? "part" : "view"} onKeyDown={onKey}
        style={pos ? { left: pos.left, top: pos.top, width: pos.wide } : { left: 0, top: 0, visibility: "hidden" }}
        className="studio-pop surface-in absolute z-[5] flex max-h-[calc(100%-16px)] flex-col overflow-y-auto p-[5px] text-sm">
        <div className="flex shrink-0 items-center gap-2 px-1.5 pt-1 pb-1.5">
          {hit ? <span aria-hidden className="size-[27px] shrink-0 rounded-sm border border-line-strong" style={{ background: hit.colour ?? "transparent" }} />
            : <span aria-hidden className="grid size-[27px] shrink-0 place-items-center rounded-sm bg-bg-3 text-text-1"><Box size={15} strokeWidth={1.75} /></span>}
          <span className="flex min-w-0 flex-col leading-tight">
            <strong className="truncate font-medium text-text-0" title={hit ? parts[hit.part] : undefined}>{name ?? "3D view"}</strong>
            <span className="truncate text-xs text-text-2">{hit ? (hit.colour ? <>Its texture here <code className="font-mono text-text-1">{hit.colour}</code></> : "No texture here") : "Camera and display"}</span>
          </span>
        </div>
        {lines.map((l) => {
          const Icon = ICONS[l.id];
          return (
            <Fragment key={l.id}>
              {l.rule && <hr aria-hidden className="mx-1 my-1 shrink-0 border-line" />}
              <button type="button" role="menuitem" tabIndex={-1} data-surface-entry={l.id} aria-keyshortcuts={l.key} onClick={() => run(l.id)}
                className="flex h-[31px] shrink-0 items-center gap-2 rounded-sm px-1.5 text-left text-text-0 hover:bg-bg-3 focus:bg-bg-3">
                <Icon size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-gold" />
                <span className="min-w-0 flex-1 truncate">{l.name}</span>
                {l.key && <kbd aria-hidden className="grid size-[18px] shrink-0 place-items-center rounded-xs bg-bg-3 font-mono text-2xs text-text-2">{l.key}</kbd>}
              </button>
            </Fragment>
          );
        })}
      </div>
    </>
  );
}
