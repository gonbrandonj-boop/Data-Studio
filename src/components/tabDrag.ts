// Dragging a tab with the pointer (Direction D v31, C4; DESK-006): along the row to another place in it, or onto an
// area of the window to show it there. By pointer events, because the window's own file drop takes the browser's
// drag and drop. A press that does not travel is the click it always was.
import { useRef, useState, type PointerEvent } from "react";
import { useApp } from "../stores/app";
import type { Area } from "./panes";

/** The pointer travels this far before a press is a drag. */
const START = 6;
/** With one area on screen, this much of its right side stands for the second one. */
const NEW_AREA = 0.34;

type Target = { tab: HTMLElement; after: boolean } | { area: HTMLElement; to: Area } | null;

function targetAt(x: number, y: number, key: string): Target {
  const el = document.elementFromPoint(x, y);
  const tab = el?.closest<HTMLElement>("[role=tab][data-key]");
  if (tab) {
    if (tab.dataset.key === key) return null;
    const box = tab.getBoundingClientRect();
    return { tab, after: x > box.left + box.width / 2 };
  }
  const area = el?.closest<HTMLElement>("section[data-area]");
  if (!area) return null;
  const own = Number(area.dataset.area) as Area;
  const alone = document.querySelectorAll("section[data-area]").length === 1;
  const box = area.getBoundingClientRect();
  return { area, to: alone && x > box.right - box.width * NEW_AREA ? 1 : own };
}

export function useTabDrag() {
  const drag = useRef<{ key: string; x: number; y: number; on: boolean } | null>(null);
  const marked = useRef<HTMLElement | null>(null);
  const [dragged, setDragged] = useState<string | null>(null);
  const mark = (t: Target) => {
    const el = t ? ("tab" in t ? t.tab : t.area) : null;
    if (marked.current && marked.current !== el) delete marked.current.dataset.drop;
    marked.current = el;
    if (el && t) el.dataset.drop = "tab" in t ? (t.after ? "after" : "before") : "area";
  };
  const end = () => {
    mark(null);
    drag.current = null;
    setDragged(null);
  };
  return {
    dragged,
    onPointerDown: (key: string, e: PointerEvent<HTMLElement>) => {
      // Home stays first; a press on the tab's own button is that button's.
      if (e.button !== 0 || key === "dashboard" || (e.target as HTMLElement).closest("button")) return;
      drag.current = { key, x: e.clientX, y: e.clientY, on: false };
      // The tab keeps the pointer from the press on: a quick pull off the row is still this tab's drag.
      e.currentTarget.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: PointerEvent<HTMLElement>) => {
      const d = drag.current;
      if (!d) return;
      if (!d.on) {
        if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < START) return;
        d.on = true;
        setDragged(d.key);
      }
      mark(targetAt(e.clientX, e.clientY, d.key));
    },
    onPointerUp: (e: PointerEvent<HTMLElement>) => {
      const d = drag.current;
      if (!d?.on) return void end();
      const t = targetAt(e.clientX, e.clientY, d.key);
      end();
      if (!t) return;
      const s = useApp.getState();
      if ("tab" in t) {
        // Before the tab under the pointer, or before the one after it; after the last tab is the row's end.
        const before = t.after ? ((t.tab.nextElementSibling as HTMLElement | null)?.dataset.key ?? null) : (t.tab.dataset.key ?? null);
        if (before !== d.key) s.placeTab(d.key, before);
        return;
      }
      const why = s.moveTab(d.key, t.to);
      if (why) s.toast("warn", why);
    },
    onPointerCancel: end,
  };
}
