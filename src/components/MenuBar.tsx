// The studio's menus, behind the Menu button of the title line as Direction D v31 has them: File, Edit, View, Go,
// Tools, Window, Help in a column, the chosen one's commands beside it, and Find under both. Its items are the
// studio's commands (features/commandRules.ts), so a command has one name, one set of keys and one reason when it is
// off, here and in Find. Keys: Up and Down go between the menus and inside one, Right or Enter goes into a menu, Left
// goes back to the column, Home and End move in a menu, Enter runs, Escape closes and puts the keyboard back where it
// was. From anywhere, F10 or Alt by itself opens them (menuKey.ts).
import { AppWindow, Check, CircleHelp, Compass, Files, Menu, PanelsTopLeft, Pencil, Search, Wrench, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { flushSync } from "react-dom";
import type { CommandFound } from "../features/commands";
import { MENUS, menuOf, type MenuName } from "../features/commandRules";
import { valueBeingEdited } from "../features/table/autoSave";
import { isMapTab, useApp } from "../stores/app";
import { menuKey } from "./menuKey";
import { askShell } from "./shellAsk";
import { cx } from "./ui/primitives";

const MENU_ICON: Record<MenuName, LucideIcon> = { File: Files, Edit: Pencil, View: PanelsTopLeft, Go: Compass, Tools: Wrench, Window: AppWindow, Help: CircleHelp };

/** One menu's commands. Also the list behind the title line's own small menus (frame/TitleMenu.tsx), which pass the
 *  commands they hold in `only`. */
export function MenuList({ menu, onRun, only, className }: { menu: MenuName; onRun: (c: CommandFound) => void; only?: readonly string[]; className?: string }) {
  // Asked as the menu opens: what can run depends on what is in front now. The commands' own code is Find's chunk,
  // loaded on first use and not at the studio's start.
  const [items, setItems] = useState<ReturnType<typeof menuOf<CommandFound>> | null>(null);
  const [failed, setFailed] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let live = true;
    setItems(null);
    import("../features/commands").then(
      ({ commandsFound }) => live && setItems(menuOf(menu, commandsFound(""))),
      () => live && setFailed(true),
    );
    return () => void (live = false);
  }, [menu]);
  // The keyboard goes to the first item once the items are there, unless it is in the column of menus.
  useEffect(() => {
    if (items && !document.activeElement?.closest("[role=menubar]")) list.current?.querySelector<HTMLElement>("[role^=menuitem]")?.focus();
  }, [items]);
  if (!items)
    return (
      <div role="menu" aria-label={menu} aria-busy={!failed} className={cx("menu-list px-3 py-2 text-xs text-text-2", className)}>
        {failed ? "The commands could not be loaded. Close the menu and open it again." : "Loading…"}
      </div>
    );
  const shown = only ? items.filter(({ command: c }) => only.includes(c.id)) : items;
  return (
    <div ref={list} role="menu" aria-label={menu} className={cx("menu-list", className)}>
      {shown.map(({ command: c, line }, i) => (
        <div key={c.id} role="none" className={cx(line && i > 0 && "menu-line")}>
          <button
            type="button"
            role={c.on === null ? "menuitem" : "menuitemcheckbox"}
            aria-checked={c.on ?? undefined}
            tabIndex={-1}
            aria-disabled={c.off ? true : undefined}
            title={c.off ?? undefined}
            onClick={() => onRun(c)}
            className="menu-item"
          >
            {/* A mark's room on every line, so the names stand in one column. */}
            <span className="flex w-4 shrink-0 justify-center text-gold">{c.on && <Check size={13} aria-hidden />}</span>
            <span className="min-w-0 flex-1 truncate">{c.label}</span>
            {c.keys && <kbd>{c.keys}</kbd>}
          </button>
        </div>
      ))}
    </div>
  );
}

export function MenuBar() {
  const [open, setOpen] = useState<MenuName | null>(null);
  const bar = useRef<HTMLDivElement>(null);
  /** Where the keyboard was when the menus opened. */
  const from = useRef<HTMLElement | null>(null);

  const show = (menu: MenuName | null) => {
    if (menu && !open) from.current = document.activeElement as HTMLElement | null;
    setOpen(menu);
  };
  const close = (back: boolean) => {
    flushSync(() => setOpen(null));
    if (back) from.current?.focus({ preventScroll: true });
  };
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => !bar.current?.contains(e.target as Node) && close(false);
    const blur = () => close(false);
    window.addEventListener("mousedown", away, true);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("mousedown", away, true);
      window.removeEventListener("blur", blur);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- while one is open
  }, [open]);
  const names = () => [...(bar.current?.querySelectorAll<HTMLElement>("[role=menubar] > [role=menuitem]") ?? [])];
  // F10, or Alt pressed and let go by itself, opens the menus with the keyboard on the first one, and closes them
  // again (menuKey.ts). A window that is open, a value being typed in a table and the 3D map keep those keys: the
  // map has Alt for its own pointer work.
  const isOpen = useRef(false);
  isOpen.current = open !== null;
  useEffect(() => {
    let alone = false;
    const drop = () => (alone = false);
    const onKey = (e: globalThis.KeyboardEvent) => {
      const got = menuKey(alone, e);
      alone = got.alone;
      if (!got.open || e.defaultPrevented) return;
      const s = useApp.getState();
      const front = s.tabs.find((t) => t.key === s.activeTab);
      if (document.querySelector('[role="dialog"], [aria-modal]') || valueBeingEdited(s.pending) || (front && isMapTab(front, s.tables))) return;
      e.preventDefault();
      if (isOpen.current) return close(true);
      from.current = document.activeElement as HTMLElement | null;
      flushSync(() => setOpen(MENUS[0]));
      names()[0]?.focus();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKey);
    window.addEventListener("pointerdown", drop, true);
    window.addEventListener("wheel", drop, { capture: true, passive: true });
    window.addEventListener("blur", drop);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKey);
      window.removeEventListener("pointerdown", drop, true);
      window.removeEventListener("wheel", drop, { capture: true });
      window.removeEventListener("blur", drop);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- listens once; what is open is read through `isOpen`
  }, []);
  const onKeyDown = (e: KeyboardEvent) => {
    if (!open) return;
    if (e.key === "Escape") return void (e.preventDefault(), e.stopPropagation(), close(true));
    if (e.key === "Tab") return close(false);
    const at = MENUS.indexOf(open);
    const items = [...(bar.current?.querySelectorAll<HTMLElement>("[role=menu] [role^=menuitem]") ?? [])];
    const cur = items.indexOf(document.activeElement as HTMLElement);
    const go = (i: number) => (e.preventDefault(), items[(i + items.length) % items.length]?.focus());
    // In the column of menus: Up and Down choose one, Right or Enter goes into it.
    if (cur < 0) {
      const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
      if (step) {
        e.preventDefault();
        const to = (at + step + MENUS.length) % MENUS.length;
        names()[to]?.focus();
        show(MENUS[to]!);
      } else if (e.key === "ArrowRight" || e.key === "Enter" || e.key === " ") go(0);
      return;
    }
    if (e.key === "ArrowDown") go(cur + 1);
    else if (e.key === "ArrowUp") go(cur - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(-1);
    else if (e.key === "ArrowLeft") (e.preventDefault(), names()[at]?.focus());
  };
  const run = (c: CommandFound) => {
    // The menu is off the page before the command runs: Find and the forms ask that no menu is open.
    close(false);
    void c.run();
  };

  return (
    <div ref={bar} className="relative flex h-full shrink-0 items-center" onKeyDown={onKeyDown}>
      <button type="button" aria-label="Menu" title="Menu: File, Edit, View, Go, Tools, Window, Help" aria-haspopup="menu" aria-expanded={open !== null} onClick={() => show(open ? null : MENUS[0])} className="title-button w-[30px] justify-center">
        <Menu size={16} strokeWidth={1.7} />
      </button>
      {open && (
        <div className="app-menu studio-pop">
          <div role="menubar" aria-label="Menus" aria-orientation="vertical" className="app-menu-rail">
            {MENUS.map((menu) => {
              const Icon = MENU_ICON[menu];
              return (
                <button key={menu} type="button" role="menuitem" data-menu={menu} aria-haspopup="menu" aria-expanded={open === menu} tabIndex={open === menu ? 0 : -1} onClick={() => show(menu)} onMouseEnter={() => open !== menu && show(menu)}>
                  <Icon size={16} strokeWidth={1.7} />
                  {menu}
                </button>
              );
            })}
          </div>
          <MenuList menu={open} onRun={run} className="app-menu-list" />
          <button type="button" className="app-menu-find" onClick={() => (close(false), askShell("find"))}>
            <Search size={16} strokeWidth={1.7} />
            <span className="flex-1 text-left">Find a command, a file or a record</span>
            <kbd>Ctrl K</kbd>
          </button>
        </div>
      )}
    </div>
  );
}
