// The world editor's workspace: a menu bar, a toolbar, the viewport in the middle with a dock on its left, its right and
// below it, and a status bar. Each panel sits in a dock, floats over the viewport or is closed; the docks are resized by
// their edges; a panel's tab is dragged to another dock or over the viewport, or sent there by its menu; the layout is
// kept, saved by name and reset (layout.ts). The viewport never leaves its place in the tree,
// so its picture is not made again when the layout changes.

import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { Minimize2, MoreHorizontal } from "lucide-react";
import { Button, IconButton, TextInput, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { ContextMenu } from "./ContextMenu";
import { Floating } from "./Floating";
import { modalOpen } from "./commands";
import { MenuBar, type Command, type Menu } from "./MenuBar";
import { MOST_NAME, MOST_SAVED, SIZES, cleanName, clamped, firstLayout, forgotten, moved, panelsAt, placeOf, readKept, resized, savedAs, shownAt, tabShown, writeKept, type Kept, type Layout, type PanelDef, type Place, type Side } from "./layout";

export interface PanelView extends PanelDef { body: ReactNode }
/** One cell of the status bar. */
export function StatusCell({ name, title, children }: { name: string; title?: string; children: ReactNode }) {
  return (
    <span title={title} className="flex h-full items-center gap-1.5 border-r border-line px-2.5 whitespace-nowrap">
      <span className="text-text-3">{name}</span>
      <span className="text-text-1 tabular">{children}</span>
    </span>
  );
}

/**
 * The workspace's layout, kept under `key`, with the Window menu's commands for `panels`. `settle`: saves what is typed
 * in the panels and not written yet, false when a text cannot be saved; a change that takes a panel off the page (a
 * move, a close, another layout) waits for it and is not made when it fails, so nothing typed is lost.
 */
export function useWorkspace(key: string, panels: readonly PanelDef[], settle?: () => Promise<boolean>) {
  const [kept, setKept] = useState<Kept>(() => readKept(key));
  const [full, setFull] = useState(false), [naming, setNaming] = useState(false);
  // The layout as it is now, for a change made after a wait: not the one of the render that asked for it.
  const held = useRef(kept);
  held.current = kept;
  const keep = (next: Kept) => (held.current = next, setKept(next), writeKept(key, next));
  /** The named layouts as the store has them: another map's tab may have saved or forgotten one since. */
  const fresh = (): Kept => ({ now: held.current.now, saved: readKept(key).saved });
  /** `to`: a layout, or the change to the layout as it is now (a change asked for by an older render starts from there). */
  const lay = (to: Layout | ((now: Layout) => Layout)) => keep({ ...fresh(), now: typeof to === "function" ? to(held.current.now) : to });
  const l = kept.now, names = Object.keys(kept.saved);
  const calm = (run: () => void) => () => void (settle ? settle().then((ok) => ok && run()).catch((e: unknown) => console.error("The layout was not changed: what is typed could not be saved.", e)) : run());
  const move = (id: string, to: Place) => calm(() => lay((now) => moved(now, id, to)))();
  const windowItems: (Command | null)[] = [
    ...panels.map((p): Command => ({ id: `panel:${p.id}`, name: p.name, on: placeOf(l, p) !== "closed", run: () => move(p.id, placeOf(l, p) === "closed" ? (p.home === "closed" ? "float" : p.home) : "closed") })),
    null,
    { id: "viewport:full", name: "Fullscreen viewport", keys: "F11", on: full, run: () => setFull(!full) },
    null,
    { id: "layout:save", name: "Save this layout as…", run: () => setNaming(true) },
    ...names.map((name): Command => ({ id: `layout:use:${name}`, name: `Use layout: ${name}`, run: calm(() => { const saved = fresh().saved[name]; if (saved) lay(saved); }) })),
    ...names.map((name): Command => ({ id: `layout:forget:${name}`, name: `Forget layout: ${name}`, run: () => keep(forgotten(fresh(), name)) })),
    { id: "layout:reset", name: "Reset layout", run: calm(() => lay(firstLayout())) },
  ];
  /** false: the name is empty, or no more layouts are kept. */
  const saveAs = (name: string) => {
    const next = savedAs(fresh(), name);
    if (next) keep(next);
    return !!next;
  };
  return { layout: l, lay, move, full, setFull, naming, setNaming, saveAs, saved: names, windowItems };
}
export type WorkspaceState = ReturnType<typeof useWorkspace>;

/** Where a dragged tab can be let go over the viewport, and the part of it each takes. */
const DROPS: [Place, string, string][] = [
  ["left", "Dock on the left", "inset-y-0 left-0 w-1/5"],
  ["right", "Dock on the right", "inset-y-0 right-0 w-1/5"],
  ["bottom", "Dock below", "inset-x-[20%] bottom-0 h-1/4"],
  ["float", "Float over the viewport", "inset-x-[20%] top-0 bottom-1/4"],
];
const PLACE_WORDS: [Place, string][] = [["left", "Dock on the left"], ["right", "Dock on the right"], ["bottom", "Dock below"], ["float", "Float over the viewport"], ["closed", "Close"]];
/** A step of the arrow keys on a dock's edge. */
const EDGE_STEP = 16;
/** How far a tab is pulled, in pixels, before it is being dragged and not clicked. */
const DRAG_FROM = 6;
/** The place under the pointer that takes a dragged tab (`data-drop`): a part of the viewport, or a dock's tabs. */
const dropUnder = (x: { clientX: number; clientY: number }) => (document.elementFromPoint(x.clientX, x.clientY)?.closest<HTMLElement>("[data-drop]")?.dataset.drop as Place | undefined) ?? null;

function Dock({ side, size, panels, shown, hidden, dragged, onTab, onSize, onPlace, onGrab }: {
  side: Side; size: number; panels: readonly PanelView[]; shown: PanelView;
  /** Kept on the page and not drawn (the fullscreen viewport): what is typed in it stays. */
  hidden: boolean;
  /** A tab is being dragged, from any dock. */
  dragged: boolean;
  onTab: (id: string) => void; onSize: (size: number) => void; onPlace: (id: string, to: Place) => void; onGrab: (id: string, x: PointerEvent) => void;
}) {
  const from = useRef<{ at: number; size: number } | null>(null), [menu, setMenu] = useState<{ x: number; y: number } | null>(null), more = useRef<HTMLDivElement>(null);
  // The size while its edge is dragged: the page learns it when the edge is let go, not at every move.
  const [live, setLive] = useState<number | null>(null), wide = live ?? size;
  // A panel shown once stays on the page behind the others of its dock: its search, its place and what is typed in it.
  const seen = useRef(new Set<string>());
  seen.current.add(shown.id);
  const across = side === "bottom";
  // A dock grows away from its own edge: the left one to the right, the right one and the bottom one the other way.
  const grown = (x: { clientX: number; clientY: number }, f: { at: number; size: number }) => f.size + (side === "left" ? x.clientX - f.at : across ? f.at - x.clientY : f.at - x.clientX);
  const onDown = (x: PointerEvent<HTMLDivElement>) => {
    if (x.button !== 0) return;
    x.currentTarget.setPointerCapture(x.pointerId);
    from.current = { at: across ? x.clientY : x.clientX, size };
  };
  const onUp = () => {
    if (from.current && live !== null) onSize(live);
    from.current = null;
    setLive(null);
  };
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    const more = across ? "ArrowUp" : side === "left" ? "ArrowRight" : "ArrowLeft", less = across ? "ArrowDown" : side === "left" ? "ArrowLeft" : "ArrowRight";
    if (x.key !== more && x.key !== less) return;
    x.preventDefault();
    onSize(size + (x.key === more ? EDGE_STEP : -EDGE_STEP));
  };
  const edge = (
    <div
      role="separator" tabIndex={0} aria-orientation={across ? "horizontal" : "vertical"} aria-label={`Resize the ${side} dock`} aria-valuenow={wide} aria-valuemin={SIZES[side][0]} aria-valuemax={SIZES[side][2]}
      title="Drag to resize; the arrow keys resize it too" onPointerDown={onDown} onPointerMove={(x) => from.current && setLive(clamped(side, grown(x, from.current)))}
      onPointerUp={onUp} onLostPointerCapture={onUp} onKeyDown={onKey}
      className={cx("shrink-0 bg-line hover:bg-gold/60 focus-visible:bg-gold", across ? "h-1 cursor-row-resize" : "w-1 cursor-col-resize")}
    />
  );
  const tabs = panels.map((p) => p.id);
  const onTabKey = (x: KeyboardEvent<HTMLButtonElement>, id: string) => {
    const by = x.key === "ArrowRight" ? 1 : x.key === "ArrowLeft" ? -1 : 0, to = tabs[(tabs.indexOf(id) + by + tabs.length) % tabs.length];
    if (!by || !to) return;
    x.preventDefault();
    onTab(to);
    x.currentTarget.parentElement?.querySelector<HTMLElement>(`[data-tab="${to}"]`)?.focus();
  };
  return (
    <div className={cx("shrink-0", hidden ? "hidden" : "flex", across ? "flex-col" : side === "left" ? "flex-row-reverse" : "flex-row")} style={across ? { height: wide } : { width: wide }}>
      {edge}
      <section aria-label={shown.name} className="flex min-h-0 min-w-0 flex-1 flex-col bg-bg-0">
        <header className="relative flex h-7 shrink-0 items-center border-b border-line bg-bg-1 pr-0.5">
          {/* A tab let go on another dock's tabs joins that dock. */}
          <div role="tablist" aria-label={`Panels of the ${side} dock`} data-drop={side} className={cx("flex min-w-0 flex-1 items-stretch overflow-x-auto", dragged && "bg-gold/10")}>
            {panels.map((p) => (
              <button
                key={p.id} type="button" role="tab" data-tab={p.id} aria-selected={p.id === shown.id} tabIndex={p.id === shown.id ? 0 : -1} onClick={() => onTab(p.id)}
                title="Drag it to another dock or over the viewport" onPointerDown={(x) => onGrab(p.id, x)} onKeyDown={(x) => onTabKey(x, p.id)}
                className={cx("h-7 shrink-0 touch-none border-r border-line px-2.5 text-xs select-none", p.id === shown.id ? "bg-bg-0 text-text-0 shadow-[inset_0_2px_var(--color-gold)]" : "text-text-2 hover:text-text-0")}
              >
                {p.name}
              </button>
            ))}
          </div>
          <div ref={more}>
            <IconButton
              icon={MoreHorizontal} label={`Where ${shown.name} is`} aria-haspopup="menu" aria-expanded={!!menu} className="h-6! w-6!"
              onClick={(x) => setMenu(menu ? null : { x: x.currentTarget.getBoundingClientRect().right, y: x.currentTarget.getBoundingClientRect().bottom })}
            />
          </div>
          {menu && (
            <ContextMenu
              at={menu} label={`Where ${shown.name} is`} onClose={() => (setMenu(null), more.current?.querySelector("button")?.focus())}
              items={PLACE_WORDS.filter(([to]) => to !== side).map(([to, words]): Command => ({ id: to, name: words, run: () => onPlace(shown.id, to) }))}
            />
          )}
        </header>
        {panels.filter((p) => seen.current.has(p.id)).map((p) => (
          <div key={p.id} role="tabpanel" aria-label={p.name} hidden={p.id !== shown.id} className={cx("min-h-0 flex-1 flex-col overflow-auto", p.id === shown.id && "flex")}>{p.body}</div>
        ))}
      </section>
    </div>
  );
}

function NameLayout({ ws }: { ws: WorkspaceState }) {
  const [name, setName] = useState(""), as = cleanName(name), again = ws.saved.includes(as), room = again || ws.saved.length < MOST_SAVED;
  const save = () => as && room && ws.saveAs(as) && ws.setNaming(false);
  return (
    <Modal title="Save this layout" onClose={() => ws.setNaming(false)} width={420} footer={<Button disabled={!as || !room} onClick={save}>{again ? "Save over it" : "Save"}</Button>}>
      <label className="flex flex-col gap-1 text-xs text-text-1">
        Its name
        <TextInput autoFocus maxLength={MOST_NAME} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && save()} />
      </label>
      <p role="status" className={cx("mt-2 text-2xs", room ? "text-text-2" : "text-warn")}>
        {again ? "A layout of this name is kept: saving replaces it."
          : room ? "Where each panel is and how big the docks are, to use again from the Window menu."
          : `${MOST_SAVED} layouts are kept and no more: use one of their names to save over it, or forget one from the Window menu.`}
      </p>
    </Modal>
  );
}

export function Workspace({ ws, menus, toolbar, panels, status, children, focusBack }: {
  ws: WorkspaceState;
  menus: readonly Menu[];
  toolbar: ReactNode;
  panels: readonly PanelView[];
  /** The status bar's cells (`StatusCell`). */
  status: ReactNode;
  /** The viewport. */
  children: ReactNode;
  focusBack: () => void;
}) {
  const l = ws.layout, { full, setFull } = ws;
  const [dragged, setDragged] = useState<string | null>(null), [over, setOver] = useState<Place | null>(null);
  // F11 is the viewport's fullscreen, not the window's.
  const fullNow = useRef(full), back = useRef(focusBack);
  fullNow.current = full;
  back.current = focusBack;
  /** The drag of a tab that is under way: ended before another starts, and when the workspace leaves the page. */
  const dragEnd = useRef<(() => void) | null>(null);
  useEffect(() => {
    // The dock that had the keys is not drawn in fullscreen: the map takes them.
    const keys = (x: globalThis.KeyboardEvent) => x.key === "F11" && (x.preventDefault(), x.repeat || modalOpen() || (setFull(!fullNow.current), back.current()));
    window.addEventListener("keydown", keys);
    return () => (window.removeEventListener("keydown", keys), dragEnd.current?.());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // A tab pulled away from where it was pressed is dragged: the parts of the viewport and the docks' tabs take it, Escape
  // lets it go where it was. By the pointer and not the browser's drag, which the window keeps for files dropped on it.
  const grab = (id: string, down: PointerEvent) => {
    if (down.button !== 0) return;
    dragEnd.current?.();
    const from = { x: down.clientX, y: down.clientY };
    let pulled = false;
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", stop);
      window.removeEventListener("blur", stop);
      window.removeEventListener("keydown", keys, true);
      dragEnd.current = null;
      setDragged(null);
      setOver(null);
    };
    const move = (x: globalThis.PointerEvent) => {
      if (!pulled && Math.hypot(x.clientX - from.x, x.clientY - from.y) < DRAG_FROM) return;
      pulled = true;
      setDragged(id);
      setOver(dropUnder(x));
    };
    const up = (x: globalThis.PointerEvent) => {
      const to = pulled ? dropUnder(x) : null;
      stop();
      if (to) ws.move(id, to);
    };
    const keys = (x: globalThis.KeyboardEvent) => x.key === "Escape" && (x.stopPropagation(), stop());
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    // A drag the system takes away, or one let go outside the window, is let go where it was.
    window.addEventListener("pointercancel", stop);
    window.addEventListener("blur", stop);
    window.addEventListener("keydown", keys, true);
    dragEnd.current = stop;
  };
  const dock = (side: Side) => {
    const shown = shownAt(l, panels, side);
    if (!shown) return null;
    return <Dock side={side} size={l.size[side]} panels={panelsAt(l, panels, side)} shown={shown} hidden={full} onTab={(id) => ws.lay((now) => tabShown(now, side, id))} onSize={(size) => ws.lay((now) => resized(now, side, size))} onPlace={(id, to) => (ws.move(id, to), focusBack())} dragged={!!dragged} onGrab={grab} />;
  };
  return (
    <div className="workspace flex min-h-0 min-w-0 flex-1 flex-col bg-bg-1">
      {!full && <MenuBar menus={menus} focusBack={focusBack} />}
      {!full && toolbar}
      <div className="flex min-h-0 flex-1">
        {dock("left")}
        <div className="relative flex min-h-0 min-w-0 flex-1">
          {children}
          <div className="pointer-events-none absolute inset-0 z-20">
            {panelsAt(l, panels, "float").map((p) => (
              <Floating key={p.id} id={`panel:${p.id}`} title={p.name} wide onClose={() => (ws.move(p.id, "closed"), focusBack())}>
                {p.body}
              </Floating>
            ))}
          </div>
          {dragged && (
            <div role="group" aria-label="Where to put the panel" className="absolute inset-0 z-30">
              {DROPS.map(([to, words, part]) => (
                <div key={to} data-drop={to} className={cx("absolute flex items-center justify-center border border-dashed border-gold/70 text-xs text-text-0", part, over === to ? "bg-gold/30" : "bg-bg-0/60")}>
                  {words}
                </div>
              ))}
            </div>
          )}
          {full && (
            <div className="absolute top-2 right-2 z-30">
              <Button icon={Minimize2} onClick={() => (setFull(false), focusBack())} title="Shows the menus, the toolbar and the panels again (F11)">Leave fullscreen</Button>
            </div>
          )}
        </div>
        {dock("right")}
      </div>
      {dock("bottom")}
      {!full && (
        <div role="group" aria-label="Status" className="flex h-6 shrink-0 items-center border-t border-line bg-bg-1 font-mono text-2xs text-text-2">
          {status}
        </div>
      )}
      {ws.naming && <NameLayout ws={ws} />}
    </div>
  );
}
