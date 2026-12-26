// Details: Properties, References, Changes and Problems of the tab in front (rules.ts has them). It stands where
// the file inspector stood, at the right, until it is given another place: the left, under the areas, or floating
// over them; and it folds to a strip of its tabs' names (place.ts). A client's file details are its Properties.
import { GripHorizontal, PanelRight, X } from "lucide-react";
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { TitleMenu } from "../../components/frame/TitleMenu";
import { MenuList } from "../../components/MenuBar";
import { cx, IconButton } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { Inspector } from "../Inspector";
import { unsavedTabs } from "../saveAll/documents";
import { ChangesPanel } from "./ChangesPanel";
import { boxByKey, boxIn, HEAD, movedBox, sizedBox, type Box } from "./place";
import { DRAWER_LABEL, DRAWER_TABS, tabByKey, type DrawerTab, type Subject } from "./rules";
import { ProblemsPanel } from "./ProblemsPanel";
import { PropertiesPanel } from "./PropertiesPanel";
import { ReferencesPanel } from "./ReferencesPanel";

/** What a client's page says where a table would list a row's references. */
function OfATable({ what }: { what: string }) {
  return <p className="p-4 text-xs text-text-2">{what} Open a table of this client and select a row.</p>;
}

/** The commands of the panel's own menu, as the View menu lists them (commandRules.ts). */
const PLACE_COMMANDS = ["view.details", "details.right", "details.left", "details.below", "details.float", "details.fold"] as const;
const SMALL = "inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 transition-colors hover:bg-bg-3 hover:text-text-0 aria-expanded:bg-bg-3 aria-expanded:text-text-0";
const SIDE = "flex h-full w-[clamp(340px,24vw,370px)] shrink-0 flex-col bg-bg-1";
const DOCKED = {
  right: `${SIDE} border-l border-line`,
  left: `${SIDE} border-r border-line`,
  below: "flex h-[clamp(200px,34vh,340px)] w-full shrink-0 flex-col border-t border-line bg-bg-1",
} as const;
const STRIP = {
  right: "flex h-full w-8 shrink-0 flex-col items-center gap-1 border-l border-line bg-bg-1 py-2",
  left: "flex h-full w-8 shrink-0 flex-col items-center gap-1 border-r border-line bg-bg-1 py-2",
  below: "flex h-8 w-full shrink-0 items-center gap-1 border-t border-line bg-bg-1 px-2",
} as const;

export default function Drawer({ subject }: { subject: Subject }) {
  const tab = useApp((s) => s.drawer.tab);
  const setDrawer = useApp((s) => s.setDrawer);
  const placing = useApp((s) => s.placing);
  const setPlacing = useApp((s) => s.setPlacing);
  const tableId = useApp((s) => (subject === "table" ? (s.tabs.find((t) => t.key === s.activeTab)?.tableId ?? null) : null));
  const archiveId = useApp((s) => (subject === "client" ? (s.tabs.find((t) => t.key === s.activeTab)?.archiveId ?? null) : null));
  // A number, not the list: a list made anew at every look would draw the drawer without end.
  const unsaved = useApp((s) => unsavedTabs(s).length);
  const id = useId();
  const tabs = useRef<HTMLDivElement>(null);
  const host = useRef<HTMLElement>(null);
  const { place, folded } = placing;
  const floats = place === "float";
  // A floating panel is kept inside the workspace as it is now: a window made small, or a screen that is gone, never
  // leaves it out of reach (place.ts `boxIn`).
  const [room, setRoom] = useState<{ w: number; h: number } | null>(null);
  // While the pointer holds it, the panel follows here; its place is kept once, when it is let go.
  const [held, setHeld] = useState<Box | null>(null);
  const hold = useRef<{ x: number; y: number; from: Box; size: boolean } | null>(null);
  useLayoutEffect(() => {
    // A carry that was under way when the panel was given another place is over: nothing of it is left for the next one.
    hold.current = null;
    setHeld(null);
    const parent = floats ? host.current?.parentElement : null;
    if (!parent) return;
    const read = () => setRoom({ w: parent.clientWidth, h: parent.clientHeight });
    read();
    const seen = new ResizeObserver(read);
    seen.observe(parent);
    return () => seen.disconnect();
  }, [floats]);
  const box = floats && room ? boxIn(held ?? placing.box, room.w, room.h, folded) : null;
  // Folding and unfolding draw other controls in place of the one that was pressed. When that left the keyboard on
  // nothing, it goes to the name of the tab shown; a fold asked for from elsewhere (a menu, Find) leaves it there.
  const wasFolded = useRef(folded);
  useLayoutEffect(() => {
    if (wasFolded.current === folded) return;
    wasFolded.current = folded;
    const at = document.activeElement;
    if (at && at !== document.body) return;
    host.current?.querySelector<HTMLElement>(`[data-tab="${tab}"]`)?.focus({ preventScroll: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when it folds or unfolds
  }, [folded]);
  const pressed = (size: boolean) => (e: PointerEvent<HTMLElement>) => {
    if (e.button !== 0 || !box) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    hold.current = { x: e.clientX, y: e.clientY, from: box, size };
  };
  const dragged = (e: PointerEvent<HTMLElement>) => {
    const h = hold.current;
    if (!h || !room) return;
    // Let go where no release was heard: it is kept where it stands.
    if (!(e.buttons & 1)) return released();
    const [dx, dy] = [e.clientX - h.x, e.clientY - h.y];
    setHeld(h.size ? sizedBox(h.from, dx, dy, room.w, room.h) : movedBox(h.from, dx, dy, room.w, room.h, folded));
  };
  const released = () => {
    if (hold.current && held) setPlacing({ box: held });
    hold.current = null;
    setHeld(null);
  };
  const byKey = (e: KeyboardEvent) => {
    const next = box && room ? boxByKey(box, e.key, e.shiftKey, room.w, room.h, folded) : null;
    if (!next) return;
    e.preventDefault();
    e.stopPropagation();
    setPlacing({ box: next });
  };
  const choose = (to: DrawerTab, focus = false) => {
    setDrawer({ tab: to });
    if (focus) tabs.current?.querySelector<HTMLElement>(`[data-tab="${to}"]`)?.focus();
  };

  // Folded at a dock: a strip of the four names, each opening the panel on its tab.
  if (folded && !floats)
    return (
      <aside ref={host} aria-label="Details" data-place={place} data-folded="" className={STRIP[place]}>
        {DRAWER_TABS.map((t) => (
          <button
            key={t}
            type="button"
            data-tab={t}
            title={`${DRAWER_LABEL[t]}: open Details again`}
            onClick={() => (setDrawer({ tab: t }), setPlacing({ folded: false }))}
            className={cx("shrink-0 rounded-sm text-xs font-semibold text-text-2 hover:bg-bg-3 hover:text-text-0", place === "below" ? "h-6 px-2" : "px-1 py-2 [writing-mode:vertical-rl]", tab === t && "text-text-0")}
          >
            {DRAWER_LABEL[t]}
            {t === "changes" && unsaved > 0 && <span className="text-gold"> {unsaved}</span>}
          </button>
        ))}
      </aside>
    );

  return (
    <aside
      ref={host}
      aria-label="Details"
      data-place={place}
      data-folded={folded ? "" : undefined}
      className={floats ? "studio-pop absolute z-30 flex flex-col bg-bg-1" : DOCKED[place]}
      style={box ? { left: box.x, top: box.y, width: box.w, height: folded ? undefined : box.h } : floats ? { visibility: "hidden" } : undefined}
    >
      {floats && (
        // The handle a floating panel is moved by: the pointer drags it, the arrow keys move it, Shift and an arrow size it.
        <button
          type="button"
          aria-label="Move Details: drag, or use the arrow keys; Shift and an arrow key size it"
          title="Drag to move. Arrow keys move it, Shift and an arrow key size it"
          onPointerDown={pressed(false)}
          onPointerMove={dragged}
          onPointerUp={released}
          onPointerCancel={released}
          onLostPointerCapture={released}
          onKeyDown={byKey}
          className="flex h-4 w-full shrink-0 cursor-move touch-none items-center justify-center text-text-3 hover:text-text-1"
        >
          <GripHorizontal size={14} aria-hidden />
        </button>
      )}
      {/* The four tabs fill the row; beside them the panel's place and close (Ctrl+Alt+B closes it too). */}
      <header className={cx("flex shrink-0 items-end px-2", !folded && "border-b border-line")} style={{ height: HEAD }}>
        <div ref={tabs} role="tablist" aria-label="Details of what is in front" className="flex min-w-0 flex-1 items-end overflow-x-auto [scrollbar-width:none]">
          {DRAWER_TABS.map((t) => (
            <button
              key={t}
              type="button"
              role="tab"
              id={`${id}-${t}`}
              data-tab={t}
              aria-selected={tab === t}
              aria-controls={folded ? undefined : `${id}-panel`}
              tabIndex={tab === t ? 0 : -1}
              onClick={() => (choose(t), folded && setPlacing({ folded: false }))}
              onKeyDown={(e) => {
                const to = tabByKey(tab, e.key);
                if (to === null) return;
                e.preventDefault();
                e.stopPropagation();
                choose(to, true);
              }}
              className={cx("-mb-px flex h-8 shrink-0 items-center gap-1.5 border-b-2 px-1.5 text-xs font-semibold", tab === t ? "border-gold text-text-0" : "border-transparent text-text-2 hover:text-text-0")}
            >
              {DRAWER_LABEL[t]}
              {t === "changes" && unsaved > 0 && <span className="rounded-xs bg-gold/10 px-1 text-2xs font-medium text-gold" title={`${unsaved} open ${unsaved === 1 ? "document has" : "documents have"} unsaved work`}>{unsaved}</span>}
            </button>
          ))}
        </div>
        <div className="mb-1 flex shrink-0 items-center">
          <TitleMenu label="Details: hide it, or choose where it stands (a side, under the areas, floating, folded)" icon={PanelRight} align="right" look={SMALL}>
            {(close) => <MenuList menu="View" only={PLACE_COMMANDS} onRun={(c) => (close(), void c.run())} />}
          </TitleMenu>
          {/* Docked, hiding and folding are lines of the menu: more buttons here cut the fourth tab's name once Changes
              shows its count. A floating panel is wider than that, and has its own close. */}
          {floats && <IconButton icon={X} label="Close Details (Ctrl+Alt+B shows it again)" onClick={() => setDrawer({ open: false })} />}
        </div>
      </header>
      {!folded && (
        <div role="tabpanel" id={`${id}-panel`} aria-labelledby={`${id}-${tab}`} tabIndex={0} className="flex min-h-0 flex-1 flex-col">
          {tab === "properties" && (tableId !== null ? <PropertiesPanel tableId={tableId} /> : <Inspector embedded />)}
          {tab === "references" && (tableId !== null ? <ReferencesPanel tableId={tableId} /> : <OfATable what="References are of a table's row." />)}
          {tab === "changes" && <ChangesPanel tableId={tableId} />}
          {tab === "problems" && <ProblemsPanel tableId={tableId} archiveId={archiveId} />}
        </div>
      )}
      {floats && !folded && (
        // The corner a floating panel is sized by; the handle above does the same from the keyboard.
        <span aria-hidden onPointerDown={pressed(true)} onPointerMove={dragged} onPointerUp={released} onPointerCancel={released} onLostPointerCapture={released} className="absolute right-0 bottom-0 h-3.5 w-3.5 cursor-nwse-resize touch-none border-r-2 border-b-2 border-line-strong" />
      )}
    </aside>
  );
}
