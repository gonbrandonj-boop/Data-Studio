// The World Outliner: everything placed on the map, beside its 3D picture. The client's places and the server's rows
// stand under their categories (placeLines.ts), each with its row and its name or file, or the label the editor gave
// it. A typed text, a category and a state filter it; it is grouped by category, by kind, by file or by the editor's
// own folders, and a group's heading closes and opens it. A row clicked is chosen as a click in the picture chooses
// it (Ctrl adds or takes out one, Shift takes the rows from the last one clicked), and what the picture has chosen is
// marked here; "Look at it" (or a double click) flies to it. The eye of a row or of a heading hides and shows its
// things in the picture. Folders and labels are the editor's own (useOutline): nothing of them is in the game's files.
// The list is one stop of the Tab key: the arrows, Home and End choose the row before, after, first and last, Enter
// looks at the one chosen, F2 names it, and the left arrow closes its group. Only the rows on screen are drawn, so the
// largest map scrolls as a small one, and the list is drawn again only when one of the things it shows changed: not
// while the pointer moves over the picture. Lazy: the page loads it when it is opened.

import { memo, useDeferredValue, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual";
import { ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown, Eye, EyeOff, FolderPlus, ListChecks, LocateFixed, Lock, LockOpen, Pencil, Trash2, TriangleAlert, X } from "lucide-react";
import { formatCount } from "../../lib/format";
import { countRender } from "../../lib/devRenders";
import { cx, IconButton, TextInput } from "../../components/ui/primitives";
import {
  CATEGORIES, GROUP_WORDS, GROUPINGS, groupsOf, groupsWith, idAt, idOf, kindKey, layoutOf, leftBy, lineAt, lineOf, SHOW_WORDS, SHOWS, sizeOf, stepLine, thingAt, thingCount, thingIds, thingKey,
  rangeOf, thingsOf, type Category, type Group, type GroupBy, type Marks, type PlaceKind, type Show,
} from "./placeLines";
import type { OutlineState } from "./useOutline";

/** The height of a line, in pixels. */
const LINE = 26;
const SELECT = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-xs text-text-0 focus:border-gold/70 focus:outline-none";
const SMALL = "h-6! w-6!";
const NONE_CLOSED: ReadonlySet<string> = new Set();
export interface Placed { kind: PlaceKind; row: number }

export interface PlaceListProps {
  /** Without it the list fills the dock it is in, which has its own name and close. */
  onClose?: () => void;
  /** The kinds of the page's own layers, the hidden rows too (placeLines `placeKinds`): the client's places and the
   *  server's rows. The page makes them once, for this list and for the record of its folders and labels. */
  kinds: readonly PlaceKind[];
  /** The place selected on the page: its kind (`kindKey`) and its row. */
  chosen: { key: string; row: number } | null;
  /** Everything chosen, hidden and locked on the page, by `thingKey`. */
  picked: ReadonlySet<string>;
  hidden: ReadonlySet<string>;
  locked: ReadonlySet<string>;
  /** Thing `i` of a kind names a file the client does not have. */
  missing: (kind: PlaceKind, i: number) => boolean;
  outline: OutlineState;
  /** A row clicked: chosen as a click in the picture chooses it; `look`: looked at too. */
  onPick: (kind: PlaceKind, row: number, look: boolean) => void;
  /** Ctrl with a click: the row added to what is chosen, or taken out of it. Shift: these rows chosen; `cut` when the
   *  lines held more than a range takes at once (placeLines `RANGE_MOST`), which the page says. */
  onAdd: (things: readonly Placed[], how: "toggle" | "range", cut?: boolean) => void;
  onHide: (things: readonly Placed[], hide: boolean) => void;
}

type Editing = { what: "label"; id: number } | { what: "folder"; id: number } | { what: "new" };

/** A name typed in a line of the list: Enter or leaving keeps it, Escape does not; a refused one stays, with why. */
function Naming({ first, label, keep, done }: { first: string; label: string; keep: (text: string) => string | null; done: () => void }) {
  const [text, setText] = useState(first), [why, setWhy] = useState<string | null>(null);
  const finish = (leaving = false) => {
    const refused = keep(text);
    // Left with nothing of the user's in it (empty, or as it was), a refused name is let go: the field is not left
    // standing with no way out but a click into it. Anything typed stays, with why, to be put right.
    if (!refused || (leaving && (text.trim() === "" || text === first))) done();
    else setWhy(refused);
  };
  return (
    <TextInput
      autoFocus aria-label={label} aria-invalid={!!why} title={why ?? "Enter keeps it; Escape does not"} value={text}
      className={cx("h-5.5! min-w-0 flex-1 px-1! text-xs!", why && "border-err! focus:border-err!")}
      onChange={(e) => (setText(e.target.value), setWhy(null))} onBlur={() => (why ? done() : finish(true))} onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish();
        else if (e.key === "Escape") done();
      }}
    />
  );
}

function PlaceList({ kinds, chosen, picked, hidden, locked, missing, outline, onPick, onAdd, onHide, onClose }: PlaceListProps) {
  countRender("outliner");
  const things = useMemo(() => thingsOf(kinds), [kinds]);
  const [typed, setTyped] = useState(""), [only, setOnly] = useState<Category | "">(""), [show, setShow] = useState<Show>("all");
  // Typing is not held up by a long list being gone through.
  const wanted = useDeferredValue(typed);
  // A category chosen that the map no longer has (its last thing deleted) is every category again.
  const category = only && kinds.some((k) => k.category === only) ? only : null;
  const labels = outline.by;
  const marks = useMemo<Marks>(
    () => ({ label: (k) => labels.get(k)?.label ?? "", folder: (k) => labels.get(k)?.folder ?? null, hidden: (k) => hidden.has(k), locked: (k) => locked.has(k), chosen: (k) => picked.has(k), missing }),
    [labels, hidden, locked, picked, missing],
  );
  // What a filter does not ask is not a reason to go through the list again.
  const state = show === "chosen" ? picked : show === "hidden" ? hidden : show === "locked" ? locked : show === "missing" ? missing : null;
  const said = wanted.trim() || show === "labelled" ? labels : null;
  const left = useMemo(
    () => leftBy(things, { typed: wanted, category, show }, marks),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [things, wanted, category, show, state, said],
  );
  const by = outline.group, folders = outline.folders, inFolders = by === "folder" ? labels : null;
  const groups = useMemo(
    () => groupsOf(things, left, by, marks, folders),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [things, left, by, folders, inFolders],
  );
  // What a search finds is shown: a closed group is open while a text is typed.
  const searching = wanted.trim() !== "", closed = searching ? NONE_CLOSED : outline.closed;
  const layout = useMemo(() => layoutOf(groups, closed), [groups, closed]);
  const all = things.count, shownCount = thingCount(groups);

  const scroller = useRef<HTMLDivElement>(null);
  /** The line a name is being typed in: drawn wherever the list is scrolled to, so what is typed is not lost. */
  const typedLine = useRef(-1);
  const rows = useVirtualizer({
    count: layout.lines, getScrollElement: () => scroller.current, estimateSize: () => LINE, overscan: 12, scrollPaddingStart: LINE,
    rangeExtractor: (range) => {
      const lines = defaultRangeExtractor(range), k = typedLine.current, first = lines[0], last = lines.at(-1);
      if (k < 0 || k >= range.count || first === undefined || last === undefined || (k >= first && k <= last)) return lines;
      return k < first ? [k, ...lines] : [...lines, k];
    },
  });
  // The place selected, in the picture or here, is brought into view when the filter leaves it in: its group is opened.
  const key = chosen?.key, row = chosen?.row;
  const id = useMemo(() => (key !== undefined && row !== undefined ? idOf(things, key, row) : -1), [things, key, row]);
  const line = useMemo(() => lineOf(layout, id), [layout, id]);
  const reveal = useRef({ groups, open: outline.open });
  reveal.current = { groups, open: outline.open };
  useEffect(() => {
    if (id >= 0) reveal.current.open(groupsWith(reveal.current.groups, id));
  }, [id]);
  useEffect(() => {
    if (line >= 0) rows.scrollToIndex(line, { align: "auto" });
  }, [line, rows]);
  // Another filter or grouping is read from its top, or from the place selected when it is in it.
  useEffect(() => {
    if (line < 0) rows.scrollToOffset(0);
    else rows.scrollToIndex(line, { align: "auto" });
    // `line` is left out: a place selected while the filter stays is the effect's above.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wanted, category, show, by, rows]);

  const placedOf = (ids: readonly number[]): Placed[] => ids.flatMap((n) => {
    const t = thingAt(things, n);
    return t ? [{ kind: t.kind, row: t.row }] : [];
  });
  /** A group's things, those of the groups under it too. */
  const idsOf = (g: Group): number[] => {
    const out: number[] = [];
    for (const each of g.count === sizeOf(g.ids) ? [g] : groups.filter((x) => x.parent === g.key)) for (let n = 0, size = sizeOf(each.ids); n < size; n++) out.push(idAt(each.ids, n));
    return out;
  };
  // How much of a group is hidden: counted once for a heading on screen, and again when what is hidden changes.
  const hiddenIn = useMemo(() => new Map<string, number>(), [groups, hidden]); // eslint-disable-line react-hooks/exhaustive-deps
  // How much of a group can be hidden at all: all of it, but for the parts of one model (a dungeon's pieces).
  const anyFixed = useMemo(() => kinds.some((k) => k.fixed), [kinds]);
  const fixedIn = useMemo(() => new Map<string, number>(), [groups]); // eslint-disable-line react-hooks/exhaustive-deps
  const hideable = (g: Group): number => {
    if (!anyFixed) return g.count;
    let n = fixedIn.get(g.key);
    if (n === undefined) fixedIn.set(g.key, (n = placedOf(idsOf(g)).reduce((sum, p) => sum + (p.kind.fixed ? 1 : 0), 0)));
    return g.count - n;
  };
  const hiddenOf = (g: Group): number => {
    if (!hidden.size) return 0;
    let n = hiddenIn.get(g.key);
    if (n === undefined) hiddenIn.set(g.key, (n = placedOf(idsOf(g)).reduce((sum, p) => sum + (hidden.has(thingKey(p.kind, p.row)) ? 1 : 0), 0)));
    return n;
  };

  const [editing, setEditing] = useState<Editing | null>(null);
  /** The line last clicked: a Shift click takes the rows from it. */
  const anchor = useRef(-1);
  const click = (x: MouseEvent, at: number, thing: number) => {
    const t = thingAt(things, thing);
    if (!t) return;
    if (x.shiftKey) {
      const from = anchor.current >= 0 ? lineOf(layout, anchor.current) : line;
      const range = rangeOf(layout, from >= 0 ? from : at, at);
      return onAdd(placedOf(range.ids), "range", range.cut);
    }
    anchor.current = thing;
    if (x.ctrlKey || x.metaKey) onAdd([{ kind: t.kind, row: t.row }], "toggle");
    else onPick(t.kind, t.row, false);
  };

  // The row named to a screen reader is one that is drawn: the chosen one scrolled away is not named.
  const uid = useId(), drawn = rows.getVirtualItems();
  typedLine.current =
    editing?.what === "label" ? lineOf(layout, editing.id)
    : editing?.what === "folder" ? (layout.starts[layout.shown.findIndex((g) => g.folder === editing.id)] ?? -1)
    : -1;
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    // A name left standing refused (its field no longer has the keys) is let go by Escape here too.
    if (editing) return void (x.key === "Escape" && setEditing(null));
    if (x.ctrlKey || x.altKey || x.metaKey) return;
    // The row is brought into view first: its field is where the name is typed.
    if (x.key === "F2" && id >= 0 && line >= 0 && outline.ready) return (x.preventDefault(), rows.scrollToIndex(line, { align: "auto" }), setEditing({ what: "label", id }));
    if (x.key === "ArrowLeft" && id >= 0) {
      const inner = groupsWith(groups, id).at(-1);
      return inner && !searching && !outline.closed.has(inner) ? (x.preventDefault(), outline.toggle(inner)) : undefined;
    }
    // With none chosen the arrows start from what is on screen.
    const top = rows.range?.startIndex ?? 0;
    const to =
      x.key === "ArrowDown" ? stepLine(layout, line >= 0 ? line : top - 1, 1)
      : x.key === "ArrowUp" ? stepLine(layout, line >= 0 ? line : top + 1, -1)
      : x.key === "Home" ? stepLine(layout, -1, 1)
      : x.key === "End" ? stepLine(layout, layout.lines, -1)
      : x.key === "Enter" ? line
      : null;
    if (to === null) return;
    x.preventDefault();
    const l = lineAt(layout, to), t = l && !l.heading ? thingAt(things, l.id) : null;
    if (t) (anchor.current = (l as { id: number }).id, onPick(t.kind, t.row, x.key === "Enter"));
  };

  // By the keys chosen, not by a walk over every thing of the map at each click.
  const pickedHere = useMemo(() => thingIds(things, picked), [things, picked]);
  const heads = groups.filter((g) => g.count > 0 || g.folder !== undefined).map((g) => g.key);
  return (
    <aside aria-label="Placed on the map" className={cx("flex flex-col bg-bg-0 text-xs", onClose ? "w-72 shrink-0 border-r border-line" : "min-h-0 flex-1")}>
      <header className="flex flex-col gap-1.5 border-b border-line p-2">
        {onClose && (
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-sm font-semibold text-text-0">Placed on the map</h2>
            <IconButton icon={X} label="Close the list" onClick={onClose} />
          </div>
        )}
        <TextInput type="search" aria-label="Search by name, file or label" placeholder="Name, file or label" value={typed} onChange={(e) => setTyped(e.target.value)} />
        <div className="flex gap-1.5">
          <select aria-label="Category" value={category ?? ""} onChange={(e) => setOnly(e.target.value as Category | "")} className={SELECT}>
            <option value="">Every category</option>
            {CATEGORIES.filter((c) => kinds.some((k) => k.category === c)).map((c) => (
              <option key={c} value={c}>{`${c}: ${formatCount(kinds.reduce((n, k) => n + (k.category === c ? k.rows.length : 0), 0))}`}</option>
            ))}
          </select>
          <select aria-label="State" value={show} onChange={(e) => setShow(e.target.value as Show)} className={SELECT} title="Leaves only the things in this state">
            {SHOWS.map((s) => <option key={s} value={s}>{SHOW_WORDS[s]}</option>)}
          </select>
        </div>
        <div className="flex items-center gap-1">
          <select aria-label="Group" value={by} disabled={!outline.ready} onChange={(e) => outline.setGroup(e.target.value as GroupBy)} className={SELECT} title="How the list is grouped: kept with the map, in the studio's own folder">
            {GROUPINGS.map((g) => <option key={g} value={g}>{GROUP_WORDS[g]}</option>)}
          </select>
          <IconButton icon={ChevronsDownUp} label="Close every group" disabled={!outline.ready} onClick={() => outline.closeAll(heads)} className={SMALL} />
          <IconButton icon={ChevronsUpDown} label="Open every group" disabled={!outline.ready} onClick={() => outline.closeAll([])} className={SMALL} />
          <IconButton icon={FolderPlus} label="New folder (the editor's own: the game's files are not changed)" disabled={!outline.ready} onClick={() => (outline.setGroup("folder"), setEditing({ what: "new" }))} className={SMALL} />
        </div>
        {editing?.what === "new" && (
          <div className="flex items-center gap-1.5">
            <Naming first="" label="The new folder's name" keep={outline.addFolder} done={() => setEditing(null)} />
          </div>
        )}
        {/* Always there once a folder is: the rows under it do not jump when something is chosen (a double click's
            second press would land on another row). */}
        {folders.length > 0 && (
          <select
            aria-label="Put what is chosen in a folder" value="" className={SELECT} disabled={pickedHere.length === 0}
            onChange={(e) => e.target.value && outline.putIn(pickedHere.map((n) => ({ kind: thingAt(things, n)!.kind, i: thingAt(things, n)!.i })), e.target.value === "none" ? null : Number(e.target.value))}
          >
            <option value="">{pickedHere.length ? `Put the ${formatCount(pickedHere.length)} chosen in…` : "Choose things to put them in a folder"}</option>
            {folders.map((f) => <option key={f.id} value={f.id}>{f.name}</option>)}
            <option value="none">No folder</option>
          </select>
        )}
        <p role="status" className="text-2xs text-text-2">{shownCount === all ? `${formatCount(all)} placed` : `${formatCount(shownCount)} of ${formatCount(all)} placed`}{picked.size > 1 ? `, ${formatCount(pickedHere.length)} chosen` : ""}{hidden.size ? `, ${formatCount(hidden.size)} hidden` : ""}</p>
        {outline.problem && <p role="alert" className="text-2xs wrap-anywhere text-warn">{outline.problem}</p>}
        {outline.lost > 0 && (
          <p className="text-2xs text-text-2" role="note">
            {formatCount(outline.lost)} kept label{outline.lost === 1 ? "" : "s"} or folder place{outline.lost === 1 ? " is" : "s are"} of {outline.lost === 1 ? "a thing" : "things"} no longer on the map; {outline.lost === 1 ? "it is" : "they are"} kept in case {outline.lost === 1 ? "it comes" : "they come"} back.{" "}
            <button type="button" className="underline hover:text-text-0" onClick={outline.forgetLost}>Forget {outline.lost === 1 ? "it" : "them"}</button>
          </p>
        )}
      </header>
      {shownCount === 0 && !groups.length && <p className="p-3 text-text-2">{all === 0 ? "Nothing is placed on this map." : "Nothing is left by this filter."}</p>}
      <div
        ref={scroller} role="listbox" aria-multiselectable tabIndex={0} aria-label="Placed on the map" aria-activedescendant={drawn.some((v) => v.index === line) ? `${uid}-${line}` : undefined} onKeyDown={onKey}
        title="Arrows, Home and End choose a row; Enter looks at it; F2 names it; the left arrow closes its group"
        className="min-h-0 flex-1 overflow-y-auto focus-visible:outline-offset-[-2px]"
      >
        <div className="relative" style={{ height: rows.getTotalSize() }}>
          {drawn.map((v) => {
            const l = lineAt(layout, v.index);
            if (!l) return null;
            const at = { height: LINE, transform: `translateY(${v.start}px)` };
            if (l.heading) {
              const g = l.group, can = hideable(g), gone = can > 0 ? hiddenOf(g) : 0, allGone = gone === can && can > 0, naming = editing?.what === "folder" && editing.id === g.folder;
              // A folder is a layer of the editor's own: its eye and its lock are kept with the map and follow its things.
              const layer = g.folder === undefined ? undefined : folders.find((f) => f.id === g.folder);
              return (
                <div
                  key={g.key} role="presentation" style={at} data-group={g.key}
                  className={cx("group absolute inset-x-0 top-0 flex items-center gap-1.5 border-b border-line pr-1 font-medium text-text-1", g.depth ? "bg-bg-0 pl-5" : "bg-bg-1 pl-1")}
                >
                  <IconButton icon={l.open ? ChevronDown : ChevronRight} label={searching ? "Every group is open while a search is typed" : `${l.open ? "Close" : "Open"} ${g.name}`} disabled={searching} tabIndex={-1} onMouseDown={(x) => x.preventDefault()} onClick={() => outline.toggle(g.key)} className={SMALL} />
                  {g.colour && <span aria-hidden className="size-2.5 shrink-0 rounded-[3px] border border-line-strong" style={{ backgroundColor: g.colour }} />}
                  {naming ? (
                    <Naming first={g.name} label="The folder's name" keep={(text) => outline.nameFolder(g.folder!, text)} done={() => setEditing(null)} />
                  ) : (
                    <span className="min-w-0 flex-1 cursor-default truncate" title={g.name} onDoubleClick={() => searching || outline.toggle(g.key)}>{g.name}</span>
                  )}
                  {g.side && <span className="text-2xs text-text-3">{g.side}</span>}
                  <span className="font-mono text-2xs text-text-2 tabular" title={g.more > 0 ? `${formatCount(g.more)} more in the file have no place and are not listed` : undefined}>{formatCount(g.count)}</span>
                  {g.folder !== undefined && !naming && (
                    <>
                      <IconButton icon={ListChecks} label={g.count ? `Choose everything in the folder ${g.name}` : `The folder ${g.name} is empty`} disabled={g.count === 0} tabIndex={-1} onMouseDown={(x) => x.preventDefault()} onClick={() => onAdd(placedOf(idsOf(g)), "range")} className={cx(SMALL, "opacity-0 group-hover:opacity-100")} />
                      <IconButton icon={Pencil} label={`Rename the folder ${g.name}`} tabIndex={-1} onClick={() => setEditing({ what: "folder", id: g.folder! })} className={cx(SMALL, "opacity-0 group-hover:opacity-100")} />
                      <IconButton icon={Trash2} label={`Take the folder ${g.name} out: its things stay on the map, in no folder`} tabIndex={-1} onClick={() => outline.removeFolder(g.folder!)} className={cx(SMALL, "opacity-0 group-hover:opacity-100")} />
                    </>
                  )}
                  {layer && !naming && (
                    <>
                      <IconButton
                        icon={layer.locked ? Lock : LockOpen} aria-pressed={!!layer.locked} tabIndex={-1} onMouseDown={(x) => x.preventDefault()}
                        label={layer.locked ? `Unlock the folder ${g.name}: its things can be chosen in the picture and changed again` : `Lock the folder ${g.name}: its things are not chosen in the picture and not changed. Kept with the map; the game's files are not changed`}
                        onClick={() => outline.setFolder(layer.id, { locked: !layer.locked })} className={cx(SMALL, !layer.locked && "opacity-0 group-hover:opacity-100")}
                      />
                      <IconButton
                        icon={layer.hidden ? EyeOff : Eye} aria-pressed={!!layer.hidden} tabIndex={-1} onMouseDown={(x) => x.preventDefault()}
                        label={layer.hidden ? `Show the folder ${g.name} in the picture again` : `Hide the folder ${g.name} in the picture: its things stay in the map's files and are saved as before. Kept with the map`}
                        onClick={() => outline.setFolder(layer.id, { hidden: !layer.hidden })} className={cx(SMALL, !layer.hidden && "opacity-0 group-hover:opacity-100")}
                      />
                    </>
                  )}
                  {can > 0 && !layer && (
                    <IconButton
                      icon={allGone ? EyeOff : Eye} label={allGone ? `Show ${g.name} in the picture` : `Hide ${g.name} in the picture`} tabIndex={-1} onMouseDown={(x) => x.preventDefault()}
                      onClick={() => onHide(placedOf(idsOf(g)), !allGone)} className={cx(SMALL, gone === 0 && "opacity-0 group-hover:opacity-100", gone > 0 && !allGone && "text-text-3")}
                    />
                  )}
                </div>
              );
            }
            const t = thingAt(things, l.id);
            if (!t) return null;
            const k = thingKey(t.kind, t.row), on = picked.has(k) || (key === kindKey(t.kind) && row === t.row), gone = hidden.has(k), held = locked.has(k), lost = missing(t.kind, t.i);
            const label = labels.get(k)?.label ?? "", name = t.name || "(no name)", half = t.kind.client ? "client" : "server";
            const words = `${t.kind.name} (${half}), row ${t.row}: ${label ? `${label} (${name})` : name}${gone ? ", hidden" : ""}${held ? ", locked" : ""}${lost ? ", its file is not in the client" : ""}`;
            return (
              <div
                key={k} id={`${uid}-${v.index}`} role="option" aria-selected={on} aria-label={words} title={words} style={at} data-thing={k}
                onClick={(x) => click(x, v.index, l.id)} onDoubleClick={() => onPick(t.kind, t.row, true)}
                className={cx(
                  "group absolute inset-x-0 top-0 flex cursor-pointer items-center gap-1.5 pr-1 select-none", l.group.depth ? "pl-5" : "pl-2",
                  on ? "bg-gold/10 text-text-0 shadow-[inset_3px_0_var(--color-gold)]" : "text-text-1 hover:bg-bg-2", gone && "text-text-3",
                )}
              >
                <span className="w-11 shrink-0 text-right font-mono text-2xs text-text-2 tabular">{t.row}</span>
                {editing?.what === "label" && editing.id === l.id ? (
                  <Naming first={label} label={`Your own name for ${name}; empty for none`} keep={(text) => outline.label({ kind: t.kind, i: t.i }, text)} done={() => (setEditing(null), scroller.current?.focus({ preventScroll: true }))} />
                ) : (
                  <span className="min-w-0 flex-1 truncate">{label ? <>{label} <span className="text-text-3">{name}</span></> : name}</span>
                )}
                {lost && <TriangleAlert aria-hidden className="size-3.5 shrink-0 text-warn" />}
                {held && <Lock aria-hidden className="size-3 shrink-0 text-text-3" />}
                {/* The mouse's ways; the keys' are F2 and Enter on the row chosen. */}
                {outline.ready && !editing && (
                  <IconButton
                    icon={Pencil} label="Give it your own name (F2)" tabIndex={-1} aria-hidden onMouseDown={(x) => x.preventDefault()}
                    onClick={(x) => (x.stopPropagation(), setEditing({ what: "label", id: l.id }))} onDoubleClick={(x) => x.stopPropagation()} className={cx(SMALL, "opacity-0 group-hover:opacity-100")}
                  />
                )}
                {!t.kind.fixed && (
                  <IconButton
                    icon={gone ? EyeOff : Eye} label={gone ? "Show it in the picture" : "Hide it in the picture"} tabIndex={-1} aria-hidden onMouseDown={(x) => x.preventDefault()}
                    onClick={(x) => (x.stopPropagation(), onHide([{ kind: t.kind, row: t.row }], !gone))} onDoubleClick={(x) => x.stopPropagation()} className={cx(SMALL, !gone && "opacity-0 group-hover:opacity-100")}
                  />
                )}
                <IconButton
                  icon={LocateFixed} label="Look at it" tabIndex={-1} aria-hidden onMouseDown={(x) => x.preventDefault() /* the list keeps the focus */}
                  onClick={(x) => (x.stopPropagation(), onPick(t.kind, t.row, true))} onDoubleClick={(x) => x.stopPropagation()}
                  className={cx(SMALL, !on && "opacity-0 group-hover:opacity-100")}
                />
              </div>
            );
          })}
        </div>
      </div>
    </aside>
  );
}

export default memo(PlaceList);
