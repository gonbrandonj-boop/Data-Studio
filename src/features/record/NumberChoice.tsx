// One box for a number that has names, "0 - None", with the list of them behind it: any number can be typed, or part of
// a name. The rules are numberNames.ts; the list exists only while it is open, so a form can have many of these.

import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { flushSync } from "react-dom";
import { ChevronDown } from "lucide-react";
import { cx } from "../../components/ui/primitives";
import type { Option } from "./form.ts";
import { comboKey, marked, moveActive } from "./modelPick.ts";
import { choiceLabel, listPlace, searchChoices, sureChoice, typedChoice } from "./numberNames.ts";

interface Props {
  label: string;
  /** The number as stored or typed. */
  text: string;
  options: readonly Option[];
  onType: (text: string) => void;
  bad?: boolean;
  className?: string;
  title?: string;
  placeholder?: string;
}

export function NumberChoice({ label, text, options, onType, bad = false, className, title, placeholder }: Props) {
  const id = useId();
  const box = useRef<HTMLInputElement>(null);
  /** The list: what it looks for, and the choice under the keys or the mouse. */
  const [open, setOpen] = useState<{ query: string; active: number; keyed: boolean } | null>(null);
  /** What is being typed; null: the box shows the number with its name. */
  const [typed, setTyped] = useState<string | null>(null);
  /** The number before this typing: a name typed after a digit ("15 s") must not leave the digit behind. */
  const before = useRef(text);
  const shown = choiceLabel(options, text);
  const hits = open ? searchChoices(options, open.query) : [];

  const show = () => {
    if (!bad) before.current = text;
    setOpen({ query: "", active: options.findIndex(([n]) => String(n) === text), keyed: true });
  };
  const close = () => (setOpen(null), setTyped(null));
  const choose = (option: Option) => (close(), onType(String(option[0])));
  /** Closes it; words no choice was taken for stay in the box, which the form refuses: it never guesses, and drops none. */
  const leave = () => {
    close();
    if (typed?.trim() && !typedChoice(options, typed).number) onType(typed);
  };
  const change = (value: string) => {
    if (typed === null && !open && !bad) before.current = text;
    const t = typedChoice(options, value);
    setTyped(value);
    setOpen({ query: t.text, active: t.active, keyed: true });
    if (t.number) onType(t.text);
    else if (text !== before.current) onType(before.current);
  };
  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    // Ctrl+Enter is the window's, which reads what was typed as soon as this returns: words are their choice first when
    // there is no doubt, else refused, so the window says so and stays.
    if (e.ctrlKey && e.key === "Enter" && typed !== null && !typedChoice(options, typed).number) {
      const sure = open && open.active > 0 ? hits[open.active] : sureChoice(options, typed);
      return flushSync(() => (sure ? choose(sure) : leave()));
    }
    const does = comboKey(open !== null, e.key);
    if (does === null || e.altKey || e.ctrlKey || e.key === "Tab") return; // Tab leaves the box: onBlur
    (e.preventDefault(), e.stopPropagation()); // Escape here is the list's, not the window's
    if (does === "open") return show();
    if (does === "move") return setOpen((o) => o && { ...o, active: moveActive(o.active, e.key, hits.length), keyed: true });
    const at = hits[open?.active ?? -1];
    if (does === "choose") return at ? choose(at) : leave();
    close();
  };

  return (
    <span className="relative flex min-w-0 flex-1 items-center">
      <input
        ref={box} role="combobox" aria-label={label} aria-invalid={bad || undefined} aria-expanded={open !== null} aria-controls={open ? `${id}-list` : undefined} aria-autocomplete="list"
        aria-activedescendant={open && open.active >= 0 ? `${id}-${open.active}` : undefined}
        title={title ?? shown} placeholder={placeholder} spellCheck={false} autoComplete="off" value={typed ?? shown}
        onFocus={(e) => e.target.select()} onClick={(e) => !open && (show(), e.currentTarget.select())} onChange={(e) => change(e.target.value)} onKeyDown={onKey} onBlur={leave}
        className={cx("min-w-0 flex-1 truncate !pr-6 tabular", className)}
      />
      <ChevronDown size={12} aria-hidden className="pointer-events-none absolute right-2 text-text-2" />
      {open && <Choices id={id} label={label} box={box} hits={hits} text={text} {...open} point={(active) => setOpen({ ...open, active, keyed: false })} choose={choose} close={leave} />}
    </span>
  );
}

/** The open list, in the window's top layer (`popover`): no panel that scrolls cuts it off, and it is still the box's own. */
function Choices({ id, label, box, hits, text, query, active, keyed, point, choose, close }: {
  id: string; label: string; box: RefObject<HTMLInputElement | null>; hits: Option[]; text: string; query: string; active: number; keyed: boolean;
  point: (at: number) => void; choose: (option: Option) => void; close: () => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const put = () => {
    if (!list.current || !box.current) return;
    const place = listPlace(box.current.getBoundingClientRect(), { width: window.innerWidth, height: window.innerHeight });
    Object.assign(list.current.style, Object.fromEntries(Object.entries({ top: "auto", bottom: "auto", ...place }).map(([k, v]) => [k, typeof v === "number" ? `${v}px` : v])));
  };
  useLayoutEffect(() => {
    put();
    if (!list.current?.matches(":popover-open")) list.current?.showPopover();
  });
  // Scrolled to by the keys only: a choice the mouse points at is where the mouse is.
  useEffect(() => {
    if (keyed) list.current?.querySelector(`[data-at="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [keyed, active, query]);
  // The list follows its box, and closes when the box is scrolled out of sight.
  useEffect(() => {
    const moved = (e: Event) => {
      if (e.target instanceof Node && list.current?.contains(e.target)) return;
      const r = box.current?.getBoundingClientRect();
      if (r && document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === box.current) put();
      else close();
    };
    window.addEventListener("scroll", moved, true);
    window.addEventListener("resize", moved);
    return () => (window.removeEventListener("scroll", moved, true), window.removeEventListener("resize", moved));
  }); // `close` is another one each time
  return (
    <ul
      ref={list} id={`${id}-list`} popover="manual" role="listbox" aria-label={label}
      // Its scrollbar is pressed without the box losing the keys, which would close the list.
      onMouseDown={(e) => e.preventDefault()}
      className="fixed inset-auto m-0 overflow-y-auto overscroll-contain rounded-sm border border-line-strong bg-bg-1 p-0 py-1 text-left shadow-lg"
    >
      {hits.map(([n, name], at) => (
        <li
          key={n} id={`${id}-${at}`} data-at={at} role="option" aria-selected={at === active}
          onMouseMove={(e) => e.buttons === 0 && (e.movementX || e.movementY) && at !== active && point(at)} onClick={() => choose([n, name])}
          className={cx("flex cursor-pointer items-baseline gap-2 px-2 py-1 text-sm", at === active ? "bg-gold/15 text-text-0" : "text-text-1", String(n) === text && "font-semibold")}
        >
          <span className="w-7 shrink-0 text-right font-mono text-xs text-text-2 tabular">{n}</span>
          <span className="min-w-0 flex-1 break-words">
            {marked(name, query).map((part, i) => (part.hit ? <mark key={i} className="rounded-[2px] bg-gold/30 text-text-0">{part.text}</mark> : <span key={i}>{part.text}</span>))}
          </span>
        </li>
      ))}
      {hits.length === 0 && <li className="px-2 py-1 text-xs text-text-2">{/\d/.test(query) ? "This number has no name" : "No name matches"}</li>}
    </ul>
  );
}
