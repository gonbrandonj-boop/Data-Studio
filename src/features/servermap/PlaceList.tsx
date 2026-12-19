// The list of everything placed on the map, beside its 3D picture: the client's places and the server's rows by kind,
// each with its row and its name or file (placeLines.ts). A typed text and a chosen kind filter it. A row clicked is
// chosen as a click in the picture chooses it, and the picture's choice is the row marked here; "Look at it" (or a
// double click) flies to it as the card's does. The list is one stop of the Tab key: the arrows, Home and End choose
// the row before, after, first and last, and Enter looks at the one chosen. Only the rows on screen are drawn, so the
// largest map scrolls as a small one. Lazy: the page loads it when it is opened.

import { useDeferredValue, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { LocateFixed, X } from "lucide-react";
import { formatCount } from "../../lib/format";
import { cx, IconButton, TextInput } from "../../components/ui/primitives";
import type { LayerDef } from "../world/mapModel";
import { COLOURS } from "./drawShapes";
import { TITLES } from "./MapPanel";
import { filterKinds, kindKey, lineAt, lineCount, lineOf, placeKinds, stepLine, thingCount, type PlaceKind } from "./placeLines";
import type { Kind, Layer } from "./shapes";

/** The height of a line, in pixels. */
const LINE = 26;
const side = (k: PlaceKind) => (k.client ? "client" : "server");

export default function PlaceList({ client, server, chosen, onPick, onClose }: {
  /** Without it the list fills the dock it is in, which has its own name and close. */
  onClose?: () => void;
  /** The page's own layers: the client's places (useClientPlaces) and the server's rows. */
  client: readonly LayerDef[];
  server: readonly Layer[];
  /** The place chosen on the page: its kind (`kindKey`) and its row. */
  chosen: { key: string; row: number } | null;
  /** A row clicked: chosen as a click in the picture chooses it; `look`: looked at too. */
  onPick: (kind: PlaceKind, row: number, look: boolean) => void;
}) {
  const kinds = useMemo(() => placeKinds(client, server, (list) => TITLES[list as Kind][1], (list) => COLOURS[list as Kind]), [client, server]);
  const [typed, setTyped] = useState(""), [only, setOnly] = useState("");
  // Typing is not held up by a long list being gone through.
  const wanted = useDeferredValue(typed);
  // A kind chosen that the map no longer has (its last thing deleted) is every kind again.
  const kind = kinds.some((k) => kindKey(k) === only) ? only : null;
  const sections = useMemo(() => filterKinds(kinds, wanted, kind), [kinds, wanted, kind]);
  const all = useMemo(() => kinds.reduce((n, k) => n + k.rows.length, 0), [kinds]), left = thingCount(sections);

  const scroller = useRef<HTMLDivElement>(null);
  const lines = lineCount(sections);
  const rows = useVirtualizer({ count: lines, getScrollElement: () => scroller.current, estimateSize: () => LINE, overscan: 12, scrollPaddingStart: LINE });
  // The place chosen, in the picture or here, is brought into view when the filter leaves it in.
  const key = chosen?.key, row = chosen?.row;
  const line = useMemo(() => (key !== undefined && row !== undefined ? lineOf(sections, key, row) : -1), [sections, key, row]);
  useEffect(() => {
    if (line >= 0) rows.scrollToIndex(line, { align: "auto" });
  }, [line, rows]);
  // Another filter is read from its top, or from the place chosen when it is in it.
  useEffect(() => {
    if (line < 0) rows.scrollToOffset(0);
    else rows.scrollToIndex(line, { align: "auto" });
    // `line` is left out: a place chosen while the filter stays is the effect's above.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wanted, kind, rows]);

  // The row named to a screen reader is one that is drawn: the chosen one scrolled away is not named.
  const id = useId(), shown = rows.getVirtualItems();
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    if (x.ctrlKey || x.altKey || x.metaKey) return;
    // With none chosen the arrows start from what is on screen.
    const top = rows.range?.startIndex ?? 0;
    const to =
      x.key === "ArrowDown" ? stepLine(sections, line >= 0 ? line : top - 1, 1)
      : x.key === "ArrowUp" ? stepLine(sections, line >= 0 ? line : top + 1, -1)
      : x.key === "Home" ? stepLine(sections, -1, 1)
      : x.key === "End" ? stepLine(sections, lines, -1)
      : x.key === "Enter" ? line
      : null;
    if (to === null) return;
    x.preventDefault();
    const l = lineAt(sections, to);
    if (l && !l.heading) onPick(l.kind, l.row, x.key === "Enter");
  };

  return (
    <aside aria-label="Placed on the map" className={cx("flex flex-col bg-bg-0 text-xs", onClose ? "w-72 shrink-0 border-r border-line" : "min-h-0 flex-1")}>
      <header className="flex flex-col gap-1.5 border-b border-line p-2">
        {onClose && (
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-sm font-semibold text-text-0">Placed on the map</h2>
            <IconButton icon={X} label="Close the list" onClick={onClose} />
          </div>
        )}
        <TextInput type="search" aria-label="Filter by name or file" placeholder="Name or file" value={typed} onChange={(e) => setTyped(e.target.value)} />
        <select
          aria-label="Category" value={kind ?? ""} onChange={(e) => setOnly(e.target.value)}
          className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none"
        >
          <option value="">Every category</option>
          {kinds.map((k) => <option key={kindKey(k)} value={kindKey(k)}>{`${k.name} (${side(k)}): ${formatCount(k.rows.length)}`}</option>)}
        </select>
        <p role="status" className="text-2xs text-text-2">{left === all ? `${formatCount(all)} placed` : `${formatCount(left)} of ${formatCount(all)} placed`}</p>
      </header>
      {left === 0 && <p className="p-3 text-text-2">{all === 0 ? "Nothing is placed on this map." : "Nothing is left by this filter."}</p>}
      <div
        ref={scroller} role="listbox" tabIndex={0} aria-label="Placed on the map" aria-activedescendant={shown.some((v) => v.index === line) ? `${id}-${line}` : undefined} onKeyDown={onKey}
        title="Arrows, Home and End choose a row; Enter looks at it"
        className="min-h-0 flex-1 overflow-y-auto focus-visible:outline-offset-[-2px]"
      >
        <div className="relative" style={{ height: rows.getTotalSize() }}>
          {shown.map((v) => {
            const l = lineAt(sections, v.index);
            if (!l) return null;
            const at = { height: LINE, transform: `translateY(${v.start}px)` };
            if (l.heading)
              return (
                <div key={kindKey(l.kind)} role="presentation" style={at} className="absolute inset-x-0 top-0 flex items-center gap-2 border-b border-line bg-bg-1 px-2 font-medium text-text-1">
                  <span aria-hidden className="size-2.5 shrink-0 rounded-[3px] border border-line-strong" style={{ backgroundColor: l.kind.colour }} />
                  <span className="min-w-0 flex-1 truncate">{l.kind.name}</span>
                  <span className="text-2xs text-text-3">{side(l.kind)}</span>
                  <span className="font-mono text-2xs text-text-2 tabular" title={l.kind.total > l.kind.rows.length ? `${formatCount(l.kind.total - l.kind.rows.length)} more in the file have no place and are not listed` : undefined}>{formatCount(l.count)}</span>
                </div>
              );
            const on = key === kindKey(l.kind) && row === l.row, name = l.name || "(no name)", said = `${l.kind.name} (${side(l.kind)}), row ${l.row}: ${name}`;
            return (
              <div
                key={`${kindKey(l.kind)}:${l.row}`} id={`${id}-${v.index}`} role="option" aria-selected={on} aria-label={said} title={said} style={at}
                onClick={() => onPick(l.kind, l.row, false)} onDoubleClick={() => onPick(l.kind, l.row, true)}
                className={cx("group absolute inset-x-0 top-0 flex cursor-pointer items-center gap-2 pr-1 pl-2 select-none", on ? "bg-gold/10 text-text-0 shadow-[inset_3px_0_var(--color-gold)]" : "text-text-1 hover:bg-bg-2")}
              >
                <span className="w-12 shrink-0 text-right font-mono text-2xs text-text-2 tabular">{l.row}</span>
                <span className="min-w-0 flex-1 truncate">{name}</span>
                {/* The mouse's way to look; the keys' is Enter on the row chosen. */}
                <IconButton
                  icon={LocateFixed} label="Look at it" tabIndex={-1} aria-hidden onMouseDown={(x) => x.preventDefault() /* the list keeps the focus */}
                  onClick={(x) => (x.stopPropagation(), onPick(l.kind, l.row, true))} onDoubleClick={(x) => x.stopPropagation()}
                  className={cx("h-6! w-6!", !on && "opacity-0 group-hover:opacity-100")}
                />
              </div>
            );
          })}
        </div>
      </div>
    </aside>
  );
}
