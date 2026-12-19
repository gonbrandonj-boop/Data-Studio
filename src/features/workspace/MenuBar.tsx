// The workspace's menu bar: menus of commands, and a search over all of them (the command palette, Ctrl+Shift+P).
// A command is the page's own function: a menu holds nothing that does nothing.

import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Check, Search } from "lucide-react";
import { cx } from "../../components/ui/primitives";

import { commandsOf, found, modalOpen, type Command, type Menu } from "./commands";
export { commandsOf, found, type Command, type Menu };

const item = (active: boolean, off: boolean) => cx("flex h-7 w-full items-center gap-2 rounded-xs px-2 text-left text-xs", off ? "cursor-not-allowed text-text-3" : active ? "bg-gold/15 text-text-0" : "text-text-1");
/** The next command that can be run from `from` in direction `by`, around the ends; -1 with none. */
const step = (items: readonly (Command | null)[], from: number, by: 1 | -1) => {
  for (let i = 1; i <= items.length; i++) {
    const at = (((from + by * i) % items.length) + items.length) % items.length, c = items[at];
    if (c && !c.why) return at;
  }
  return -1;
};

export function MenuBar({ menus, focusBack }: { menus: readonly Menu[]; /** Where the keys go after a command (the viewport). */ focusBack: () => void }) {
  const [open, setOpen] = useState<number | null>(null), [at, setAt] = useState(-1);
  const [typed, setTyped] = useState(""), [searching, setSearching] = useState(false), [hit, setHit] = useState(0);
  const bar = useRef<HTMLDivElement>(null), field = useRef<HTMLInputElement>(null), id = useId();
  const all = useMemo(() => commandsOf(menus), [menus]), hits = useMemo(() => found(all, typed).filter((c) => !c.why).slice(0, 12), [all, typed]);
  const close = () => (setOpen(null), setAt(-1));
  const run = (c: Command) => {
    if (c.why) return;
    close();
    setSearching(false);
    setTyped("");
    c.run();
    focusBack();
  };
  // A press anywhere else closes what is open; Ctrl+Shift+P is the palette from anywhere in the window.
  useEffect(() => {
    const away = (x: PointerEvent) => bar.current && !bar.current.contains(x.target as Node) && (setOpen(null), setSearching(false));
    const keys = (x: globalThis.KeyboardEvent) => {
      if (!(x.ctrlKey && x.shiftKey && x.code === "KeyP")) return;
      x.preventDefault();
      if (x.repeat || modalOpen()) return; // a dialog is over the page: no command is run behind it
      field.current?.focus();
      field.current?.select();
    };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", keys);
    return () => (window.removeEventListener("pointerdown", away, true), window.removeEventListener("keydown", keys));
  }, []);
  const onMenuKey = (x: KeyboardEvent<HTMLDivElement>) => {
    if (open === null) return;
    const items = menus[open]?.items ?? [];
    const to =
      x.key === "ArrowDown" ? () => setAt(step(items, at, 1))
      : x.key === "ArrowUp" ? () => setAt(step(items, at < 0 ? 0 : at, -1))
      : x.key === "ArrowRight" ? () => (setOpen((open + 1) % menus.length), setAt(-1))
      : x.key === "ArrowLeft" ? () => (setOpen((open - 1 + menus.length) % menus.length), setAt(-1))
      : x.key === "Escape" ? () => (close(), focusBack())
      : (x.key === "Enter" || x.key === " ") && items[at] ? () => items[at] && run(items[at])
      : null;
    if (!to) return;
    x.preventDefault();
    x.stopPropagation();
    to();
  };
  const onSearchKey = (x: KeyboardEvent<HTMLInputElement>) => {
    if (x.key === "ArrowDown") setHit(Math.min(hits.length - 1, hit + 1));
    else if (x.key === "ArrowUp") setHit(Math.max(0, hit - 1));
    else if (x.key === "Enter") hits[hit] && run(hits[hit]);
    else if (x.key === "Escape") (setSearching(false), setTyped(""), focusBack());
    else return;
    x.preventDefault();
    x.stopPropagation();
  };
  return (
    <div ref={bar} className="flex h-8 shrink-0 items-center gap-1 border-b border-line bg-bg-1 px-1.5">
      <div role="menubar" aria-label="The editor's menus" className="flex items-center" onKeyDown={onMenuKey}>
        {menus.map((m, i) => (
          <div key={m.name} className="relative">
            <button
              type="button" role="menuitem" aria-haspopup="menu" aria-expanded={open === i}
              onClick={() => (setOpen(open === i ? null : i), setAt(-1))} onPointerEnter={() => open !== null && open !== i && (setOpen(i), setAt(-1))}
              className={cx("h-6 rounded-xs px-2 text-xs", open === i ? "bg-bg-3 text-text-0" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}
            >
              {m.name}
            </button>
            {open === i && (
              <div role="menu" aria-label={m.name} className="absolute top-full left-0 z-40 mt-0.5 min-w-56 rounded-sm border border-line-strong bg-bg-0 p-1 shadow-xl">
                {m.items.length === 0 && <p className="px-2 py-1 text-xs text-text-3">Nothing here for this map.</p>}
                {m.items.map((c, n) =>
                  c === null ? (
                    <div key={`line-${n}`} role="separator" className="my-1 border-t border-line" />
                  ) : (
                    <button
                      key={c.id} type="button" role={c.on === undefined ? "menuitem" : "menuitemcheckbox"} aria-checked={c.on} aria-disabled={!!c.why} title={c.why ?? undefined}
                      onClick={() => run(c)} onPointerEnter={() => setAt(c.why ? -1 : n)} className={item(at === n, !!c.why)}
                    >
                      <span className="grid w-3.5 shrink-0 place-items-center text-gold">{c.on && <Check size={12} aria-hidden />}</span>
                      <span className="min-w-0 flex-1 truncate">{c.name}</span>
                      {c.keys && <kbd className="shrink-0 font-mono text-2xs text-text-3">{c.keys}</kbd>}
                    </button>
                  ),
                )}
              </div>
            )}
          </div>
        ))}
      </div>
      <div className="flex-1" />
      <div className="relative">
        <Search size={12} aria-hidden className="pointer-events-none absolute top-1/2 left-2 -translate-y-1/2 text-text-3" />
        <input
          ref={field} type="search" role="combobox" aria-label="Search the editor's commands" aria-expanded={searching && hits.length > 0} aria-controls={`${id}-hits`}
          aria-activedescendant={searching && hits[hit] ? `${id}-${hits[hit].id}` : undefined} placeholder="Search commands   Ctrl+Shift+P" title="Every command of the menus, by its name"
          value={typed} onChange={(e) => (setTyped(e.target.value), setHit(0), setSearching(true))} onFocus={() => (setSearching(true), setOpen(null))} onKeyDown={onSearchKey}
          className="h-6 w-64 rounded-xs border border-line bg-bg-2 pr-2 pl-6 text-xs text-text-0 placeholder:text-text-3 focus:border-gold/70 focus:outline-none"
        />
        {searching && (
          <div id={`${id}-hits`} role="listbox" aria-label="Commands found" className="absolute top-full right-0 z-40 mt-0.5 w-96 rounded-sm border border-line-strong bg-bg-0 p-1 shadow-xl">
            {hits.length === 0 && <p className="px-2 py-1 text-xs text-text-3">No command that can be run now has these words.</p>}
            {hits.map((c, n) => (
              <button key={c.id} id={`${id}-${c.id}`} type="button" role="option" aria-selected={n === hit} tabIndex={-1} onClick={() => run(c)} onPointerEnter={() => setHit(n)} className={item(n === hit, false)}>
                <span className="w-14 shrink-0 truncate text-2xs text-text-3">{c.menu}</span>
                <span className="min-w-0 flex-1 truncate">{c.name}</span>
                {c.keys && <kbd className="shrink-0 font-mono text-2xs text-text-3">{c.keys}</kbd>}
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
