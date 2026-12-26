// The model of an item, monster or NPC picked by number, by name or by search (modelPick.ts): a number box, and a
// combobox whose list narrows as one types, each model with its file name and how many rows use it. The model under the
// arrows or the mouse is drawn on the stage at once, as a draft that changes nothing (`onLook`); Enter or a click
// chooses it, Escape puts the stage back.

import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ChevronDown, ChevronsRight } from "lucide-react";
import { parseInteger } from "../table/numbers";
import { cx, IconButton } from "../../components/ui/primitives";
import { comboKey, listStart, marked, modelLabel, moveActive, nameOf, notInCatalog, openable, searchModels, usedBy, type Choice, type Choices } from "./modelPick.ts";

const BOX = "h-7 min-w-0 rounded-sm border bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none focus-visible:ring-1 focus-visible:ring-gold/60";
/** The boxes as the Properties panel draws its fields (`well`). */
const WELL = "h-[33px] min-w-0 rounded-xs border bg-[var(--well)] px-2 text-base text-text-0 focus:border-gold focus:outline-none focus:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_25%,transparent)]";
/** Options drawn at once; typing narrows the rest. */
const SHOWN = 300;

interface ModelPickerProps {
  /** The field's name, for the boxes' labels. */
  label: string;
  /** The number as typed or stored. */
  text: string;
  choices: Choices | null;
  /** The list shown is not yet the row's as it is now: choosing by name waits (useModelPick.ts). */
  reading?: boolean;
  changed: boolean;
  bad: boolean;
  onType: (text: string) => void;
  /** The model the list points at, drawn as a draft; null: none, the stage is put back. */
  onLook: (model: number | null) => void;
  onChoose: (model: number) => void;
  /** Opens a model's record in its catalog. */
  onOpen?: (c: Choice) => void;
  /** The number typed is left with Enter or by leaving the box (a weapon skin's, written then). */
  onCommit?: () => void;
  /** Drawn as a field of the Properties panel; left out, as the record editor's. There the name box keeps the keyboard
   *  while the list is read again (it takes no typing meanwhile), as no field of that panel is switched off by a write. */
  well?: boolean;
  /** The table cannot be edited: neither box takes typing. */
  locked?: boolean;
}

export function ModelPicker({ label, text, choices, reading = false, changed, bad, onType, onLook, onChoose, onOpen, onCommit, well = false, locked = false }: ModelPickerProps) {
  const box = well ? WELL : BOX;
  const id = useId();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(-1);
  /** The first of the hits drawn: past 0 when the list opened on a current model further on. */
  const [start, setStart] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  const catalog = choices && !("why" in choices) ? choices : null;
  const hits = useMemo(() => (catalog ? searchModels(catalog.models, query) : []), [catalog, query]);
  const shown = hits.slice(start, start + SHOWN);
  const current = catalog?.models.find((c) => String(c.model) === text.trim());
  const target = openable(choices, text);
  const line = bad ? "border-err" : changed ? "border-gold/70" : well ? "border-text-0/5 hover:border-line-strong" : "border-line-strong";
  const words = notInCatalog(choices, text);

  // Scrolled to by the keys only: a row the mouse points at is where the mouse is, and scrolling to it moved the list.
  const byKey = useRef(false);
  useEffect(() => {
    if (open && byKey.current) listRef.current?.querySelector(`[data-at="${active}"]`)?.scrollIntoView({ block: "nearest" });
    byKey.current = false;
  }, [open, active]);
  useEffect(() => {
    if (reading && open) putBack(); // the list was another row's: closed, not chosen from
  }, [reading]); // eslint-disable-line react-hooks/exhaustive-deps

  const point = (at: number) => {
    setActive(at);
    onLook(shown[at]?.model ?? null);
  };
  const show = (q: string) => {
    byKey.current = true; // opened on the current model, or a search's best hit: scrolled to it
    const found = catalog ? searchModels(catalog.models, q) : [];
    // An empty search opens on the current model, wherever it is; a search on its best hit.
    const at = q.trim() === "" ? Math.max(0, found.findIndex((c) => c === current)) : 0;
    const from = listStart(found.length, at, SHOWN);
    setOpen(true);
    setQuery(q);
    setStart(from);
    setActive(found.length ? at - from : -1);
    onLook(found[at]?.model ?? null);
  };
  const close = () => (setOpen(false), setQuery(""), setActive(-1));
  const putBack = () => (close(), onLook(null));
  const choose = (c: Choice | undefined) => {
    if (!c || reading) return;
    close();
    onChoose(c.model);
  };
  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    const does = comboKey(open, e.key);
    if (does === null || e.altKey || e.ctrlKey || reading) return;
    if (does !== "putBack" || e.key === "Escape") e.preventDefault(); // Escape here is the list's, not the window's
    if (does === "open") return show("");
    if (does === "move") return (byKey.current = true), point(moveActive(active, e.key, shown.length));
    if (does === "choose") return choose(shown[active]);
    putBack();
  };
  const step = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && onCommit) return (e.preventDefault(), onCommit());
    const by = e.key === "ArrowUp" ? 1 : e.key === "ArrowDown" ? -1 : 0;
    const n = parseInteger(text);
    if (!by || n === null || e.altKey || e.ctrlKey) return;
    e.preventDefault();
    onType(String(Math.max(0, n + by * (e.shiftKey ? 10 : 1))));
  };

  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="relative flex min-w-0 items-center gap-1.5">
        <input
          aria-label={label} aria-invalid={bad || undefined} inputMode="numeric" disabled={locked} value={text} onKeyDown={step} onFocus={(e) => e.target.select()} onBlur={onCommit} onChange={(e) => onType(e.target.value)}
          className={cx(box, line, "font-mono tabular", catalog ? "w-16 shrink-0" : "w-full")}
        />
        {catalog && (
          <div className="relative min-w-0 flex-1">
            <input
              role="combobox" aria-label={`${label}, by name`} aria-expanded={open} aria-controls={`${id}-list`} aria-autocomplete="list"
              aria-activedescendant={open && active >= 0 ? `${id}-${active}` : undefined}
              placeholder="Type a name or number" spellCheck={false} disabled={locked || (reading && !well)} readOnly={well && reading} aria-busy={reading || undefined} value={open ? query : modelLabel(choices, text)}
              onKeyDown={onKey} onChange={(e) => show(e.target.value)} onClick={() => !open && !reading && show("")} onBlur={() => open && putBack()}
              className={cx(box, line, "w-full pr-6", !open && !current && "text-text-2")}
            />
            <ChevronDown size={12} aria-hidden className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-text-2" />
            {open && !reading && (
              <ul
                ref={listRef} id={`${id}-list`} role="listbox" aria-label={`${label}s of ${catalog.catalog}`}
                // Its scrollbar is pressed without the box losing the keys, which would close the list.
                onMouseDown={(e) => e.preventDefault()}
                className="absolute top-full right-0 left-0 z-30 mt-1 max-h-72 overflow-y-auto rounded-sm border border-line-strong bg-bg-1 py-1 float-shadow"
              >
                {start > 0 && <li className="px-2 py-1 text-xs text-text-2">{start} before: type to narrow</li>}
                {shown.map((c, at) => (
                  <li
                    key={c.model} id={`${id}-${at}`} data-at={at} role="option" aria-selected={at === active}
                    onMouseDown={(e) => e.preventDefault()} onMouseMove={(e) => e.buttons === 0 && (e.movementX || e.movementY) && at !== active && point(at)} onClick={() => choose(c)}
                    className={cx("flex cursor-pointer items-baseline gap-2 px-2 py-1 text-sm", at === active ? "bg-gold/15 text-text-0" : "text-text-1", c === current && "font-semibold")}
                  >
                    <span className="w-10 shrink-0 text-right font-mono text-xs text-text-2 tabular">{c.model}</span>
                    <span className="min-w-0 flex-1 truncate" title={nameOf(c)}>
                      {marked(nameOf(c), query).map((part, i) => (part.hit ? <mark key={i} className="rounded-xs bg-gold/30 text-text-0">{part.text}</mark> : <span key={i}>{part.text}</span>))}
                    </span>
                    <span className="shrink-0 text-xs text-text-2">{usedBy(c.uses, catalog.rows)}</span>
                  </li>
                ))}
                {shown.length === 0 && <li className="px-2 py-1 text-xs text-text-2">No model matches</li>}
                {hits.length > start + shown.length && <li className="px-2 py-1 text-xs text-text-2">{hits.length - start - shown.length} more: type to narrow</li>}
              </ul>
            )}
          </div>
        )}
        {catalog && onOpen && catalog.list && (
          <IconButton icon={ChevronsRight} label={`Open this model in ${catalog.catalog}`} disabled={!target || reading} onClick={() => target && onOpen(target)} />
        )}
      </div>
      {catalog && !reading && (
        <span className="text-2xs leading-snug break-words text-text-2">
          {catalog.models.length} models in {catalog.catalog}{current ? `; this one is ${usedBy(current.uses, catalog.rows)}` : ""}.{catalog.note && ` ${catalog.note}`}
        </span>
      )}
      {words && <span role="status" className="text-xs break-words text-warn">{words}</span>}
      {choices && "why" in choices && <span role="status" className="text-xs break-words text-warn">{choices.why}</span>}
      {(!choices || reading) && <span role="status" className="text-2xs text-text-2">Reading the list…</span>}
    </div>
  );
}

/** What a locked model field still gives (the picker's own when it is not locked): the » to its model's record in the
 *  catalog, or why there is no catalog; `reading`: the list is the row's no more, so the » waits. */
export function ModelOpen({ choices, reading, text, onOpen }: { choices: Choices | null; reading: boolean; text: string; onOpen: (c: Choice) => void }) {
  const target = openable(choices, text);
  if (choices && "why" in choices) return <span role="status" className="min-w-0 text-xs break-words text-warn">{choices.why}</span>;
  return target && choices ? <IconButton icon={ChevronsRight} label={reading ? "Reading the list…" : `Open this model in ${choices.catalog}`} disabled={reading} onClick={() => onOpen(target)} /> : null;
}
