// The toolbar's views button and its popover: switch between built-in and saved views, save, rename, duplicate, delete.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Check, LayoutList } from "lucide-react";
import { Button, TextInput, cx } from "../../components/ui/primitives";
import { keepInside, TIGHT, WORD } from "./common";
import type { useViews } from "./useViews";
import { inFront } from "../../components/paneFocus";

type Props = ReturnType<typeof useViews>;
const ITEM = "flex w-full items-center gap-1.5 rounded-sm px-2 py-1 text-left hover:bg-bg-3 disabled:text-text-3/50 disabled:hover:bg-transparent";

export function ViewsMenu(p: Props) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState<{ mode: "saveAs" | "rename"; text: string } | null>(null);
  const [confirm, setConfirm] = useState(false);
  const panel = useRef<HTMLDivElement>(null);
  const active = p.views.find((v) => v.id === p.activeId);
  const shown = active?.name ?? "All columns";
  const locked = p.readOnly !== null;
  useLayoutEffect(() => keepInside(panel.current));
  const close = () => (setOpen(false), setName(null), setConfirm(false));
  useEffect(() => {
    if (!open) return;
    panel.current?.focus();
    const down = (e: MouseEvent) => {
      const t = e.target as Element;
      if (!panel.current?.contains(t) && !t.closest?.("[data-views-button]")) close();
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, [open]);

  const row = (v: (typeof p.views)[number]) => (
    <button key={v.id} type="button" role="menuitemradio" aria-checked={v.id === p.activeId} className={ITEM} onClick={() => (p.activate(v.id), close())}>
      <span className="w-3 text-gold">{v.id === p.activeId && <Check size={12} />}</span>
      <span className="min-w-0 flex-1 truncate">{v.name}</span>
    </button>
  );
  const builtin = p.views.filter((v) => v.builtin);
  const saved = p.views.filter((v) => !v.builtin);
  const submit = () => {
    if (!name || !name.text.trim()) return;
    if (name.mode === "saveAs") p.saveAs(name.text);
    else p.rename(p.activeId, name.text);
    close();
  };

  return (
    <div className="relative">
      <Button tone="ghost" icon={LayoutList} className={TIGHT} data-views-button aria-expanded={open} aria-haspopup="dialog" onClick={() => (open ? close() : setOpen(true))} title={`View: ${shown}. Switch, save and manage views of this list`}>
        <span className={cx("max-w-36 truncate", WORD)}>View: {shown}</span>
        {p.modified && <span aria-label="changed" title="Changed since the view was saved" className="ml-1 inline-block size-1.5 rounded-full bg-gold align-middle" />}
      </Button>
      {open && (
        <div
          ref={panel}
          role="dialog"
          aria-label="Views"
          tabIndex={-1}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              close();
              inFront("[data-views-button]")?.focus();
            }
          }}
          className="absolute top-full right-0 z-30 mt-1 flex max-h-[70vh] w-[300px] flex-col overflow-auto rounded-md border border-line-strong bg-bg-1 p-1 text-xs float-shadow outline-none"
        >
          <div className="px-2 py-1 text-2xs text-text-3">Built-in</div>
          {builtin.map(row)}
          {saved.length > 0 && <div className="px-2 pt-2 pb-1 text-2xs text-text-3">Saved</div>}
          {saved.map(row)}
          <div className="my-1 border-t border-line" />
          {p.readOnly && <div className="px-2 py-1 text-text-2">{p.readOnly}</div>}
          {name ? (
            <form
              className="flex items-center gap-1 px-1 py-1"
              onSubmit={(e) => (e.preventDefault(), submit())}
            >
              <TextInput autoFocus aria-label="View name" className="min-w-0 flex-1" maxLength={80} value={name.text} onChange={(e) => setName({ ...name, text: e.target.value })} />
              <Button type="submit" disabled={!name.text.trim()}>
                {name.mode === "saveAs" ? "Save" : "Rename"}
              </Button>
            </form>
          ) : (
            <>
              {p.modified && active && !active.builtin && (
                <button type="button" className={ITEM} disabled={locked} onClick={() => (p.save(), close())}>
                  Save
                </button>
              )}
              <button type="button" className={ITEM} disabled={locked} onClick={() => setName({ mode: "saveAs", text: "" })}>
                Save as new…
              </button>
              {active && !active.builtin && (
                <button type="button" className={ITEM} disabled={locked} onClick={() => setName({ mode: "rename", text: active.name })}>
                  Rename…
                </button>
              )}
              <button type="button" className={ITEM} disabled={locked} onClick={() => (p.duplicate(p.activeId), close())}>
                Duplicate
              </button>
              {active && !active.builtin && (
                <button
                  type="button"
                  className={cx(ITEM, confirm && "text-err")}
                  disabled={locked}
                  onClick={() => (confirm ? (p.remove(p.activeId), close()) : setConfirm(true))}
                >
                  {confirm ? "Confirm delete" : "Delete"}
                </button>
              )}
              {p.modified && (
                <button type="button" className={ITEM} onClick={() => (p.reset(), close())}>
                  Reset changes
                </button>
              )}
            </>
          )}
        </div>
      )}
    </div>
  );
}
