// The menus of the legacy main view's three roots: Client, Server and Databases, each opened by a
// right-click on its root, the Menu key or its "…" button, and the same items as buttons on the root's page. What cannot
// run yet shows dimmed, with why in its tooltip.
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  Archive, Download, FileArchive, FilePlus, Files, FolderInput, FolderOpen, GitCompare,
  Hammer, Link2, ListChecks, Map as MapIcon, PackageOpen, PackagePlus, Plug, Plus, Save, ShieldCheck, Sparkles, Table2, Unlink, Unplug,
  type LucideIcon,
} from "lucide-react";
import { Button, cx, WithReason } from "../../components/ui/primitives";
import type { RootAction, RootItem } from "./setup";

type Props = { items: RootItem[]; onRun: (action: RootAction) => void };

const ICONS: Record<RootAction, LucideIcon> = {
  open: Archive, extract: Download, rebuild: Hammer, build: PackageOpen, new: PackagePlus,
  patch: FileArchive, openPatch: FolderOpen, applyPatches: ListChecks,
  choose: FolderOpen, unlink: Unlink, add: Plus, connect: Plug, disconnect: Unplug,
  importFiles: FilePlus, importFolder: FolderInput, save: Save, tables: Table2, maps: MapIcon, effects: Sparkles,
  check: ShieldCheck, links: Link2, files: Files, rules: ListChecks, compare: GitCompare,
};
const SEPARATE = new Set<RootAction>(["patch", "importFiles", "tables"]);

/** A root's menu at a point, kept inside the window: arrows, Home and End move, Enter runs, Escape and Tab close. Focus
 *  goes back to its `opener` (the root or its "…") on Escape, Tab or a choice. */
export function RootMenu({ x, y, label, items, opener, onRun, onClose }: Props & { x: number; y: number; label: string; opener: HTMLElement; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ x, y });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    setAt({ x: Math.max(4, Math.min(x, window.innerWidth - width - 4)), y: Math.max(4, Math.min(y, window.innerHeight - height - 4)) });
    el.querySelector<HTMLElement>("[role=menuitem]")?.focus();
  }, [x, y]);
  useEffect(() => {
    // A press on the "…" that opened it is left to the "…": it closes the menu.
    const own = (t: Node) => ref.current?.contains(t) || (opener.matches("button") && opener.contains(t));
    const away = (e: Event) => !own(e.target as Node) && onClose();
    window.addEventListener("mousedown", away, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("mousedown", away, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  }, [onClose, opener]);
  const back = () => (opener.matches("button") ? opener : opener.querySelector<HTMLElement>("button"))?.focus();
  const onKeyDown = (e: KeyboardEvent) => {
    const els = [...(ref.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
    const cur = els.indexOf(document.activeElement as HTMLElement);
    const go = (i: number) => (e.preventDefault(), els[(i + els.length) % els.length]?.focus());
    if (e.key === "ArrowDown") go(cur + 1);
    else if (e.key === "ArrowUp") go(cur - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(-1);
    else if (e.key === "Escape" || e.key === "Tab") (e.preventDefault(), onClose(), back());
  };
  return (
    <div
      ref={ref}
      role="menu"
      aria-label={label}
      onKeyDown={onKeyDown}
      onContextMenu={(e) => e.preventDefault()}
      className="fixed z-50 max-h-[calc(100vh-8px)] min-w-56 overflow-y-auto rounded-md border border-line-strong bg-bg-2 p-1.5 text-xs float-shadow"
      style={{ left: at.x, top: at.y }}
    >
      {items.map((i) => {
        const Icon = ICONS[i.action];
        return (
          <div key={i.action} role="none" className={cx(SEPARATE.has(i.action) && "mt-1 border-t border-line-strong/50 pt-1 first:mt-0 first:border-0 first:pt-0")}>
            <button
              type="button"
              role="menuitem"
              aria-disabled={i.why ? true : undefined}
              title={i.why ?? undefined}
              className={cx("group flex min-h-8 w-full items-center gap-3 rounded-xs px-2.5 text-left hover:bg-bg-3 focus:bg-bg-3 focus:outline-2 focus:outline-offset-[-2px] focus:outline-gold", i.why ? "cursor-not-allowed text-text-3" : "text-text-0")}
              onClick={() => {
                if (i.why) return;
                onClose();
                back();
                onRun(i.action);
              }}
            >
              <Icon size={15} strokeWidth={1.75} className={cx("text-text-2", !i.why && "group-hover:text-gold group-focus:text-gold")} aria-hidden />
              {i.label}
            </button>
          </div>
        );
      })}
    </div>
  );
}

/** A root's items as buttons, for the top of its page. */
/** A root's first action as the one main button of its empty page: where there is nothing yet, the page itself holds
 *  the step that fills it (docs/REDESIGN.md, the "empty" state). Off, it says why, as on the page's own row. */
export function RootMain({ items, action, onRun }: Props & { action: RootAction }) {
  const item = items.find((i) => i.action === action);
  if (!item) return null;
  return (
    <WithReason reason={item.why}>
      <Button tone="primary" icon={ICONS[item.action]} disabled={item.why !== null} onClick={() => onRun(item.action)}>
        {item.label}
      </Button>
    </WithReason>
  );
}

export function RootButtons({ items, onRun }: Props) {
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {items.map((i) => (
        <WithReason key={i.action} reason={i.why}>
          <Button icon={ICONS[i.action]} disabled={i.why !== null} onClick={() => onRun(i.action)}>
            {i.label}
          </Button>
        </WithReason>
      ))}
    </div>
  );
}
