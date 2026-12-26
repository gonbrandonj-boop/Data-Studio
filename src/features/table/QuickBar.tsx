// The quick filters in the toolbar: tabs for the kind, which scroll sideways, and menus for the rest (quick.ts).

import { useEffect, useRef, useState, type CSSProperties } from "react";
import { ChevronLeft, ChevronRight, X } from "lucide-react";
import { cx } from "../../components/ui/primitives";
import { chipLabel, type Chip } from "./filters";
import { IconSprite } from "./IconSprite";
import { useGradesAsk } from "./gradesAsk";
import { useOwnNames } from "./ownTypes";
import { choose, chosen, dragScroll, heldKinds, leastWidth, quickFilters, refreshed, strays, type Choice, type Quick } from "./quick";

/** The part of the strip one press of an arrow moves it by. */
const STEP = 0.7;
const SELECT = "h-7 min-w-[88px] rounded-sm border bg-bg-2 px-1 text-xs focus:border-gold/70 focus:outline-none";
// A filter's own drop-down: 112 where there is room, and counted at its least (88) where the row is laid in lines.
const MENU = "max-w-28 flex-[1_1_88px]";
// Below this width of the table's pane the strip of kinds is one drop-down: nothing is half shown or printed over.
const WIDE = "@max-[859px]:hidden";
const NARROW = "@min-[860px]:hidden";

/** `archiveId`: whose own categories are kinds of its items. `onGrades` opens the drop
 *  grades of an item table that can be edited. `itemTypes`: the item types the table holds. */
export default function QuickBar({ tableId, list, chips, setChips, archiveId, onGrades, itemTypes }: { tableId: number; list: string; chips: Chip[]; setChips: (c: Chip[]) => void; archiveId: number; onGrades: (() => void) | null; itemTypes?: number[] }) {
  const own = useOwnNames(archiveId);
  useGradesAsk(tableId, list === "ITEM:items" ? onGrades : null);
  const set = (q: Quick, choice: string | null) => setChips(choose(list, chips, q, choice, own));
  const filters = heldKinds(quickFilters(list, chips, own), itemTypes);
  const now = refreshed(list, chips, own);
  useEffect(() => {
    if (now !== chips) setChips(now);
  });
  const tabs = filters.filter((q) => q.as === "tabs");
  const stray = strays(list, now, own);
  const strip = useRef<HTMLDivElement>(null);
  const on = tabs.map((q) => chosen(chips, q.id)).join();
  useEffect(() => {
    strip.current?.querySelector("[aria-pressed=true]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [on]);
  // A soft fade at each side that hides more tabs, and an arrow there that brings them in.
  const [more, setMore] = useState({ before: false, after: false });
  const fade = () => {
    const el = strip.current;
    if (!el) return;
    const before = el.scrollLeft > 1;
    const after = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
    el.style.setProperty("--before", before ? "24px" : "0px");
    el.style.setProperty("--after", after ? "24px" : "0px");
    setMore((m) => (m.before === before && m.after === after ? m : { before, after }));
  };
  /** Most of a strip's width at a step, so the tab cut at the edge is whole after it. */
  const step = (by: 1 | -1) => strip.current?.scrollBy({ left: by * Math.max(96, strip.current.clientWidth * STEP), behavior: "smooth" });
  const arrow = (by: 1 | -1) => (
    <button type="button" tabIndex={-1} aria-label={by < 0 ? "Earlier kinds" : "More kinds"} title={by < 0 ? "Earlier kinds" : "More kinds"} onClick={() => step(by)}
      className="flex h-6 w-5 shrink-0 items-center justify-center rounded-xs text-text-2 hover:bg-bg-3 hover:text-text-0">
      {by < 0 ? <ChevronLeft size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
    </button>
  );
  // A way across many tabs: hold the mouse on them and move it sideways. A drag never also chooses a tab.
  const drag = useRef<{ x: number; left: number; moved: boolean } | null>(null);
  const dragged = useRef(false);
  const press = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = e.currentTarget;
    const onBar = e.clientY - el.getBoundingClientRect().top >= el.clientTop + el.clientHeight; // the scrollbar's own drag
    if (e.button === 0 && e.pointerType === "mouse" && !onBar) drag.current = { x: e.clientX, left: el.scrollLeft, moved: false };
  };
  const move = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || (e.buttons & 1) === 0) return;
    const left = dragScroll(d.x, d.left, e.clientX);
    if (left === null) return;
    if (!d.moved) e.currentTarget.setPointerCapture(e.pointerId);
    d.moved = true;
    e.currentTarget.scrollLeft = left;
  };
  const release = () => {
    if (drag.current?.moved) {
      dragged.current = true;
      setTimeout(() => (dragged.current = false)); // after the click this release makes
    }
    drag.current = null;
  };
  useEffect(() => {
    const el = strip.current;
    if (!el) return;
    const sizes = new ResizeObserver(fade);
    for (const box of [el, ...el.children]) sizes.observe(box);
    return () => sizes.disconnect();
  }, [list]);
  return (
    // Never narrower than its parts at their smallest: the search box beside it gives way first, and then the row of
    // tools it is in goes to a second line (styles/studio.css, `[data-tight]:has(> .quick-bar)`). In an area narrower
    // than the filters themselves it is as wide as the area and its own parts go to a second line, so none is cut off.
    <div className="quick-bar flex min-w-[min(var(--least),100%)] flex-1 items-center gap-2 text-xs @max-[859px]:min-w-[min(var(--least-narrow),100%)]" style={{ "--least": `${leastWidth(tabs.length, filters.length - tabs.length, onGrades !== null, stray.length)}px`, "--least-narrow": `${leastWidth(tabs.length, filters.length - tabs.length, onGrades !== null, stray.length, true)}px` } as CSSProperties}>
      {stray.map((c, i) => (
        <span key={i} className="flex min-w-16 items-center gap-1 rounded-xs bg-gold/10 py-0.5 pr-1 pl-2 text-text-0 ring-1 ring-gold/35 ring-inset">
          <span className="max-w-32 min-w-0 truncate" title={chipLabel(c)}>
            {chipLabel(c)}
          </span>
          <button type="button" aria-label={`Remove filter ${chipLabel(c)}`} className="shrink-0 text-text-3 hover:text-text-0" onClick={() => setChips(chips.filter((x) => x !== c))}>
            <X size={11} />
          </button>
        </span>
      ))}
      {tabs.length > 0 && more.before && <span className={cx("flex", WIDE)}>{arrow(-1)}</span>}
      {tabs.length > 0 && (
        <div
          ref={strip}
          // The padding leaves room for a tab's focus ring; the scroll padding keeps that tab out of the fade. No scroll
          // bar of its own: the arrows at its ends, the wheel, a drag and the Tab key all move it.
          className="flex min-w-32 flex-1 scroll-px-6 overflow-x-auto overflow-y-hidden p-[3px] select-none @max-[859px]:hidden [scrollbar-width:none] [mask-image:linear-gradient(to_right,transparent,#000_var(--before,0px),#000_calc(100%-var(--after,0px)),transparent)]"
          onScroll={fade}
          onPointerDown={press}
          onPointerMove={move}
          onPointerUp={release}
          onPointerCancel={release}
          onClickCapture={(e) => {
            if (!dragged.current) return;
            e.stopPropagation();
            e.preventDefault();
          }}
          onWheel={(e) => {
            if (!e.shiftKey) e.currentTarget.scrollLeft += e.deltaY;
          }}
        >
          {tabs.map((q) => (
            <div key={q.id} role="group" aria-label={q.name} className="flex">
              {(q.all ? [...q.choices, { id: null, ...q.all }] : [{ id: null, name: "All", title: undefined }, ...q.choices]).map((c: Pick<Choice, "name" | "title" | "color" | "icon"> & { id: string | null }) => (
                <button
                  key={c.id ?? ""}
                  type="button"
                  aria-pressed={chosen(chips, q.id) === c.id}
                  title={c.title}
                  onClick={() => set(q, c.id)}
                  className={cx("flex h-6 items-center gap-1 rounded-xs px-2 font-medium whitespace-nowrap transition-colors", chosen(chips, q.id) === c.id ? "bg-gold/10 text-gold ring-1 ring-gold/35 ring-inset" : "text-text-2 hover:bg-bg-3 hover:text-text-0")}
                >
                  {c.icon && <IconSprite cell={c.icon} size={16} label="" />}
                  {c.color && <span aria-hidden="true" className="h-2 w-2 shrink-0 rounded-full border border-line" style={{ background: c.color }} />}
                  {c.name}
                </button>
              ))}
            </div>
          ))}
        </div>
      )}
      {tabs.length > 0 && more.after && <span className={cx("flex", WIDE)}>{arrow(1)}</span>}
      {tabs.map((q) => {
        const choice = chosen(chips, q.id);
        return (
          <select key={q.id} aria-label={q.name} title={q.name} value={choice ?? ""} onChange={(e) => set(q, e.target.value || null)} className={cx(SELECT, NARROW, "w-28 flex-1", choice === null ? "border-line-strong text-text-1" : "border-gold/60 text-text-0")}>
            <option value="">{q.all?.name ?? "All"}</option>
            {q.choices.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        );
      })}
      {onGrades && (
        <button type="button" aria-haspopup="dialog" onClick={onGrades} title="The items of each grade that monsters drop: put items in, take them out, start a new grade" className="h-7 shrink-0 rounded-sm border border-line-strong bg-bg-2 px-2 font-medium text-text-1 transition-colors hover:border-text-3 hover:bg-bg-3 hover:text-text-0">Grades…</button>
      )}
      {filters.map((q) => {
        const choice = chosen(chips, q.id);
        if (q.as === "tabs") return null;
        return (
          <select
            key={q.id}
            aria-label={q.name}
            title={`${q.name}: ${q.choices.find((c) => c.id === choice)?.name ?? "all"}`}
            value={choice ?? ""}
            onChange={(e) => set(q, e.target.value || null)}
            className={cx(SELECT, MENU, choice === null ? "border-line-strong text-text-2" : "border-gold/60 text-text-0")}
          >
            <option value="">{q.name}: all</option>
            {q.choices.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        );
      })}
    </div>
  );
}
