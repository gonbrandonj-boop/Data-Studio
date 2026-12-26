// The title line's own small menus (Direction D v31): the client in front and the others to switch to, the ways to
// open something, the list of open documents, and Workspace. Each is a button with a list under it; their commands are
// the studio's own (features/commandRules.ts), drawn by the menus' list (MenuBar.tsx), so a name, its keys and the
// reason it is off are the same here as there. Keys: Down opens, Up and Down, Home and End move, Enter runs, Escape
// closes and puts the keyboard back on the button.
import { ChevronDown, FolderOpen, PanelsTopLeft, Plus, type LucideIcon } from "lucide-react";
import { Suspense, lazy, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import type { CommandFound } from "../../features/commands";
import { useApp } from "../../stores/app";
import { identityOf, shownName } from "../clientsRules";
import { MenuList } from "../MenuBar";
import { cx } from "../ui/primitives";
import { useActiveClient } from "./railGo";
import { useShellAsked } from "../shellAsk";

const LayoutsDialog = lazy(() => import("../LayoutsDialog"));
const OpenDocuments = lazy(() => import("../OpenDocuments"));

interface MenuProps {
  /** Read out, and shown under the pointer. */
  label: string;
  icon?: LucideIcon;
  /** Words beside the icon; they give way in a narrow window (studio.css), the label stays for a screen reader. */
  text?: ReactNode;
  chevron?: boolean;
  /** The list hangs from the button's left edge, or from its right one near the window's right side. */
  align?: "left" | "right";
  className?: string;
  /** The button's own look, where it stands outside the title line (Home's "Open local"). */
  look?: string;
  children: (close: () => void) => ReactNode;
}

export function TitleMenu({ label, icon: Icon, text, chevron, align = "left", className, look = "title-button", children }: MenuProps) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const close = (back: boolean) => {
    flushSync(() => setOpen(false));
    if (back) button.current?.focus({ preventScroll: true });
  };
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => !box.current?.contains(e.target as Node) && close(false);
    const blur = () => close(false);
    window.addEventListener("mousedown", away, true);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("mousedown", away, true);
      window.removeEventListener("blur", blur);
    };
  }, [open]);
  const onKeyDown = (e: KeyboardEvent) => {
    if (!open) {
      if (e.key === "ArrowDown" && e.target === button.current) (e.preventDefault(), setOpen(true));
      return;
    }
    if (e.key === "Escape") return void (e.preventDefault(), e.stopPropagation(), close(true));
    if (e.key === "Tab") return close(false);
    const items = [...(box.current?.querySelectorAll<HTMLElement>("[role=menu] [role^=menuitem]") ?? [])];
    const cur = items.indexOf(document.activeElement as HTMLElement);
    const go = (i: number) => (e.preventDefault(), items[(i + items.length) % items.length]?.focus());
    if (e.key === "ArrowDown") go(cur + 1);
    else if (e.key === "ArrowUp") go(cur < 0 ? -1 : cur - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(-1);
  };
  return (
    <div ref={box} className="relative flex h-full shrink-0 items-center" onKeyDown={onKeyDown}>
      <button ref={button} type="button" aria-label={label} title={label} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)} className={cx(look, className)}>
        {Icon && <Icon size={16} strokeWidth={1.7} />}
        {text}
        {chevron && <ChevronDown size={13} strokeWidth={1.7} className="title-chevron" />}
      </button>
      {open && <div className={cx("title-menu studio-pop", align === "right" ? "right-0" : "left-0")}>{children(() => close(false))}</div>}
    </div>
  );
}

/** The ways to open something, as File lists them. */
const OPEN = ["open.client", "open.folder", "open.table", "open.picture", "scene.new", "scene.open"] as const;

/** A menu of the studio's commands: the menu is off the page before one runs, as the main menus do. */
const commands = (menu: "File" | "View", close: () => void, only?: readonly string[]) => <MenuList menu={menu} only={only} onRun={(c: CommandFound) => (close(), void c.run())} />;

export function OpenMenu() {
  return (
    <TitleMenu label="Open a client, a folder, a table, a picture or a 3D scene" icon={Plus} className="w-[30px] justify-center">
      {(close) => commands("File", close, OPEN)}
    </TitleMenu>
  );
}

/** Home's "Open local": the same six ways to open something from this PC, under one named button. */
export function OpenLocalMenu() {
  return (
    <TitleMenu label="Open a client, a folder, a table, a picture or a 3D scene from this PC" icon={FolderOpen} text="Open local" chevron align="right" look="home-button">
      {(close) => commands("File", close, OPEN)}
    </TitleMenu>
  );
}

/** Every open tab by name, for a row too full to show them all: the Open documents window (OpenDocuments.tsx), where
 *  a typed part of a name finds one. It opens from here, from the Window menu and from Find: one command (tab.list). */
export function DocumentsMenu() {
  const count = useApp((s) => s.tabs.length);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  useShellAsked("documents", () => setOpen(true));
  return (
    <div className="relative flex h-full shrink-0 items-center">
      <button ref={button} type="button" aria-label={`Open documents: ${count}`} title={`Open documents: ${count}`} aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(true)} className="title-button w-[26px] justify-center">
        <ChevronDown size={16} strokeWidth={1.7} />
      </button>
      {open && (
        <Suspense fallback={null}>
          <OpenDocuments
            onClose={() => {
              setOpen(false);
              // The keyboard goes back to where the window was opened from, unless something else has taken it.
              requestAnimationFrame(() => (document.activeElement === document.body || document.activeElement === null) && button.current?.focus({ preventScroll: true }));
            }}
          />
        </Suspense>
      )}
    </div>
  );
}

export function WorkspaceMenu() {
  // Workspace layouts opens from its own line here, from the menu bar and from Find: one command (view.layouts).
  const [layouts, setLayouts] = useState(false);
  useShellAsked("layouts", () => setLayouts(true));
  return (
    <>
      <TitleMenu label="Workspace: what the window shows" icon={PanelsTopLeft} text={<span className="title-word">Workspace</span>} chevron align="right" className="title-workspace">
        {(close) => commands("View", close)}
      </TitleMenu>
      {layouts && (
        <Suspense fallback={null}>
          <LayoutsDialog onClose={() => setLayouts(false)} />
        </Suspense>
      )}
    </>
  );
}

/** The client the frame speaks of (frame/rail.ts `activeClientOf`), by the name the Clients list shows; under it the
 *  other open clients, each brought to the front by a press, and the ways to open one. With none open it says so. */
export function ClientChip() {
  const id = useActiveClient();
  const archive = useApp((s) => (id === null ? undefined : s.archives[id]));
  const kept = useApp((s) => s.clients);
  const tabs = useApp((s) => s.tabs);
  const rows = tabs.filter((t) => t.kind === "archive" && t.archiveId !== undefined);
  const archives = useApp((s) => s.archives);
  const name = (archiveId: number, title: string) => {
    const a = archives[archiveId];
    return a ? shownName(kept, identityOf(a), title) : title;
  };
  const tab = rows.find((t) => t.archiveId === id);
  const facts = archive?.client;
  const badge = facts?.profile?.name ?? null;
  return (
    <div className="title-client">
      <TitleMenu
        label={tab && id !== null ? `The client in front: ${name(id, tab.title)}. Switch client` : "No client is open. Open one"}
        text={
          tab && id !== null ? (
            <>
              <b className="truncate">{name(id, tab.title)}</b>
              {/* Its format profile, where the line has the room; the bottom bar says it at every width. */}
              {badge && <small className="title-badge">{badge}</small>}
            </>
          ) : (
            <span className="text-text-3">No client</span>
          )
        }
        chevron
      >
        {(close) => (
          <>
            {rows.length > 0 && (
              <div role="menu" aria-label="Open clients" className="menu-list">
                {rows.map((t) => (
                  <button key={t.key} type="button" role="menuitemradio" aria-checked={t.archiveId === id} tabIndex={-1} title={archives[t.archiveId!]?.path} onClick={() => (close(), useApp.getState().activate(t.key))} className="menu-item">
                    <span className="min-w-0 flex-1 truncate">{name(t.archiveId!, t.title)}</span>
                    {archives[t.archiveId!]?.client?.profile?.name && <kbd>{archives[t.archiveId!]!.client!.profile!.name}</kbd>}
                  </button>
                ))}
              </div>
            )}
            <div className={cx(rows.length > 0 && "menu-line")}>{commands("File", close, ["open.client", "open.folder"])}</div>
          </>
        )}
      </TitleMenu>
    </div>
  );
}
