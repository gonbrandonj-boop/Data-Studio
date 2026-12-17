// The items of an item table to choose from: the item grid's own filters (goods.ts), its sorts, and every match, page by
// page as one scrolls. Beside a merchant's goods (MerchantGoods.tsx) and in Compare items (CompareItems.tsx). Reads only.

import { useEffect, useId, useMemo, useRef, useState, type HTMLAttributes, type KeyboardEvent } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown, ArrowUp } from "lucide-react";
import type { IconCell, RowView, SortKey, Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { useAnnounce } from "../table/Announcer";
import { Button, cx, TextInput } from "../../components/ui/primitives";
import { formatCount } from "../../lib/format";
import { PAGE } from "../table/common";
import { IconSprite } from "../table/IconSprite";
import { MOST_COMPARED } from "../table/menu.ts";
import { chosen } from "../table/quick.ts";
import { nextSort } from "../table/sort";
import { useOwnNames } from "../table/ownTypes";
import { useGrid } from "../table/useGrid";
import { asksOnly, COLORS, goodsFilter, goodsKinds, hasLevels, isLapis, isSet, kindOf, listKey, menusOf, NO_FIND, searchIn, settled, sortOf, stepTo, withChoice, withKind, type Choice, type Find, type Item, type ItemsOf } from "./goods.ts";

const ITEMS: Step[] = ["items"];
const ROW = 32, ICON = 24;
const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-sm text-text-0";
const HEADS: [key: string, title: string, width: string][] = [["type", "Type", "48px"], ["type_id", "ID", "40px"], ["name", "Name", "minmax(150px,1fr)"], ["required_level", "Level", "60px"], ["family", "Faction", "136px"], ["jobs", "Class", "150px"]];
/** A list of numbers: no order of them says anything to a reader. */
const UNSORTED = "jobs";

/** An item of the list: its key, type, id, name and icon. */
export type ListedItem = Item & { key: number; name: string; icon?: IconCell | null };

/** The filters and sort each list was left with for an item table, kept while the studio runs: the next NPC's goods open with them. */
const left = new Map<string, { find: Find; sort: SortKey[] }>();

export function ItemList({ id, label, table, onPick, onAdd, onCompare, rowProps, height = "h-[420px]" }: {
  /** Whose filters and sort are kept. */
  id: string;
  label: string;
  /** The item table. Give the list its `tableId` as key: a choice and the marks are of one table. */
  table: ItemsOf;
  /** The row chosen with the mouse or the keys. */
  onPick?: (item: ListedItem | undefined) => void;
  /** A double click, or Enter. */
  onAdd: (item: ListedItem) => void;
  /** Rows can be marked to compare: called with their keys. */
  onCompare?: (keys: number[]) => void;
  rowProps?: (item: ListedItem) => HTMLAttributes<HTMLDivElement>;
  height?: string;
}) {
  const grid = useId();
  const keep = listKey(id, table);
  const announce = useAnnounce();
  const own = useOwnNames(table.archiveId);
  const kinds = useMemo(() => goodsKinds(own), [own]);
  const [{ find: kept, sort }, setView] = useState(() => left.get(keep) ?? { find: NO_FIND, sort: [] as SortKey[] });
  const find = useMemo(() => searchIn(kept, own), [kept, own]);
  const view = { find, sort };
  const change = (next: Partial<typeof view>) => {
    left.set(keep, { ...view, ...next });
    setView({ ...view, ...next });
    setChoice(null);
    scroller.current?.scrollTo({ top: 0 });
  };
  const setFind = (next: Partial<Find>) => change({ find: { ...find, ...next } });
  // Typing waits a little: each filter is a pass over the whole table.
  const wanted = goodsFilter(find, own);
  const [filter, setFilter] = useState(wanted);
  useEffect(() => {
    if (wanted === filter) return;
    // What was chosen meanwhile is in rows that go now.
    const timer = setTimeout(() => (setFilter(wanted), setChoice(null)), 150);
    return () => clearTimeout(timer);
  }, [wanted, filter]);
  const keys = useMemo(() => sortOf(sort), [sort]);
  const { head, error, row, load, version } = useGrid(table.tableId, ITEMS, filter, keys, 0, useApp((s) => s.tablesRevision), table.archiveId);
  const count = head?.matched ?? 0;
  const column = useMemo(() => new Map(head?.columns.map((c, i) => [c.key, i])), [head?.columns]);
  // A table without a column has no header, filter or sort of it.
  const has = (key: string) => !head || column.has(key);
  const heads = HEADS.filter(([key]) => has(key));
  const columns = { gridTemplateColumns: ["28px", ...heads.map(([, , width]) => width)].join(" ") };
  const cell = (r: RowView, key: string) => r.cells[column.get(key) ?? -1];
  const itemOf = (r: RowView | undefined): ListedItem | undefined => {
    const key = r && Number(cell(r, "key")?.text);
    return key ? { key, type: key >> 8, id: key & 255, name: r.name ?? r.label, icon: r.icon } : undefined; // without a key it is no item
  };

  const scroller = useRef<HTMLDivElement>(null);
  const rows = useVirtualizer({ count, getScrollElement: () => scroller.current, estimateSize: () => ROW, overscan: 10, scrollPaddingStart: ROW });
  const shown = rows.getVirtualItems();
  useEffect(() => {
    for (const page of new Set(shown.map((v) => Math.floor(v.index / PAGE)))) void load(page);
  }, [shown, load]);

  // What is chosen is an item, not a place: another item there after an edit is not chosen.
  const [choice, setChoice] = useState<Choice | null>(null);
  const there = choice ? itemOf(row(choice.at)) : undefined;
  const on = settled(choice, there?.key);
  useEffect(() => {
    if (on?.key !== choice?.key) setChoice(on);
  }, [on, choice]);
  const at = on?.at ?? null;
  // Until the rows are those of the filter as typed, nothing is done with one.
  const pick = on && filter === wanted ? there : undefined;
  // eslint-disable-next-line react-hooks/exhaustive-deps -- `pick` is made again each render: its key says whether it is another, `version` whether its row was read again
  useEffect(() => onPick?.(pick), [pick?.key, version]);
  const [marked, setMarked] = useState<ReadonlyMap<number, string>>(new Map());
  const full = marked.size >= MOST_COMPARED;
  const mark = (item: ListedItem) => {
    const was = marked.has(item.key);
    if (full && !was) return announce(`${MOST_COMPARED} items at most`);
    const next = was ? new Map([...marked].filter(([k]) => k !== item.key)) : new Map(marked).set(item.key, item.name);
    setMarked(next);
    announce(`${was ? "Unmarked" : "Marked"} ${item.name} (${next.size} of ${MOST_COMPARED})`);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.target !== e.currentTarget || e.ctrlKey || e.altKey) return; // a header or a mark has its own keys
    if (e.key === "Enter" && pick) return e.preventDefault(), onAdd(pick);
    if (e.key === " ") return e.preventDefault(), void (onCompare && pick && mark(pick));
    const to = stepTo(count, at, e.key);
    if (to === null) return;
    e.preventDefault();
    setChoice({ at: to, key: itemOf(row(to))?.key ?? null });
    rows.scrollToIndex(to);
  };
  const level = (name: "from" | "to", said: string) => (
    <TextInput value={find[name]} inputMode="numeric" aria-label={said} placeholder="any" disabled={!hasLevels(find)} onChange={(e) => setFind({ [name]: e.target.value })} className="w-14" />
  );

  return (
    <>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-xs text-text-1">
        <label className="flex items-center gap-1.5">
          Type
          <select value={kindOf(find)} onChange={(e) => change({ find: withKind(find, kinds.find((k) => k.id === e.target.value)!, own) })} className={SELECT}>
            {kinds.filter((k) => !k.group).map((k) => <option key={k.id} value={k.id}>{k.name}</option>)}
            {[...new Set(kinds.map((k) => k.group))].filter(Boolean).map((g) => (
              <optgroup key={g} label={g}>
                {kinds.filter((k) => k.group === g).map((k) => <option key={k.id} value={k.id}>{k.name}</option>)}
              </optgroup>
            ))}
          </select>
        </label>
        {menusOf(find, own).filter((q) => asksOnly(q, has)).map((q) => (
          <label key={q.id} className="flex items-center gap-1.5">
            {q.name}
            <select value={chosen(find.chips, q.id) ?? ""} onChange={(e) => change({ find: withChoice(find, q, e.target.value || null, own) })} className={SELECT}>
              <option value="">All</option>
              {q.choices.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
            </select>
          </label>
        ))}
        {has("required_level") && <span className="flex items-center gap-1.5">Level {level("from", "Lowest level")} to {level("to", "Highest level")}</span>}
        {has("stroke") && <label className="flex items-center gap-1.5">
          Name color
          <select value={find.color ?? ""} onChange={(e) => setFind({ color: e.target.value === "" ? null : Number(e.target.value) })} className={SELECT}>
            <option value="">All</option>
            {COLORS.map((name, n) => <option key={name} value={n}>{name}</option>)}
          </select>
        </label>}
        <TextInput value={find.words} onChange={(e) => setFind({ words: e.target.value })} placeholder="Name, or type and ID" title={'Part of a name, or a number. 11 finds type 11, ID 11 and names with 11 in them. "1 11" or 1011 finds type 1, ID 11. "type 1" finds that type.'} aria-label="Find items by name, or by type and ID" className="w-44" />
        {isSet(find) && <Button className="h-7 text-xs" onClick={() => change({ find: NO_FIND })}>Clear</Button>}
      </div>
      <div className="flex min-h-7 flex-wrap items-center gap-2 text-xs text-text-2">
        <p aria-live="polite">{error ?? (!head ? "Loading…" : `${formatCount(count)} ${count === 1 ? "item" : "items"}`)}</p>
        {onCompare && marked.size > 0 && (
          <span className="ml-auto flex items-center gap-2">
            <span title={[...marked.values()].join(", ")}>{marked.size} of {MOST_COMPARED} marked{full ? `: ${MOST_COMPARED} items at most` : ""}</span>
            <Button className="h-7 text-xs" disabled={marked.size < 2} title={marked.size < 2 ? "Mark one more item" : undefined} onClick={() => onCompare([...marked.keys()])}>Compare…</Button>
            <Button tone="ghost" className="h-7 text-xs" onClick={() => setMarked(new Map())}>Unmark all</Button>
          </span>
        )}
      </div>
      <div
        ref={scroller} role="grid" aria-label={label} aria-rowcount={count + 1} tabIndex={0} onKeyDown={onKey}
        aria-activedescendant={there && at !== null ? `${grid}-${at}` : undefined}
        className={cx("overflow-auto rounded-sm border border-line text-xs outline-none focus-visible:border-gold", height)}
      >
        <div className="min-w-[612px]">
          <div role="row" aria-rowindex={1} className="sticky top-0 z-[1] grid border-b border-line bg-bg-1" style={{ height: ROW, ...columns }}>
            <span role="columnheader"><span className="sr-only">{onCompare ? "Compare" : "Number"}</span></span>
            {heads.map(([key, title]) => {
              const by = sort.find((s) => s.key === key);
              const Arrow = by?.descending ? ArrowDown : ArrowUp;
              return (
                <div key={key} role="columnheader" aria-sort={by && (by.descending ? "descending" : "ascending")} className="flex min-w-0">
                  {key === UNSORTED ? <span className="truncate px-1 py-2 font-medium text-text-1">{title}</span> : <button type="button" title={`Sort by ${title.toLowerCase()}`} onClick={() => change({ sort: nextSort(sort, key, false) })} className="flex w-full min-w-0 items-center gap-1 px-1 text-left font-medium text-text-1 hover:bg-bg-2">
                    <span className="truncate">{title}</span>
                    {by && <Arrow size={10} className="shrink-0" />}
                  </button>}
                </div>
              );
            })}
          </div>
          <div className="relative" style={{ height: rows.getTotalSize() }}>
            {shown.map((v) => {
              const r = row(v.index);
              const item = itemOf(r);
              const gem = item && isLapis(item.type); // its columns say what it fits
              const named = (key: string) => (gem ? "–" : r && (cell(r, key)?.label ?? cell(r, key)?.text));
              return (
                <div
                  key={`${v.index}:${item?.key}`} id={`${grid}-${v.index}`} role="row" aria-rowindex={v.index + 2} aria-selected={v.index === at}
                  {...(item && rowProps?.(item))}
                  onClick={(e) => item && (setChoice({ at: v.index, key: item.key }), onCompare && e.ctrlKey && mark(item))}
                  onDoubleClick={() => item && pick?.key === item.key && onAdd(item)}
                  style={{ height: ROW, ...columns, transform: `translateY(${v.start}px)` }}
                  className={cx("absolute inset-x-0 top-0 grid cursor-pointer items-center border-b border-line select-none", v.index === at ? "bg-gold/10 text-text-0 shadow-[inset_3px_0_var(--color-gold)]" : "text-text-1 hover:bg-bg-2")}
                >
                  {r && item && (
                    <>
                      <span role="gridcell" className="flex justify-center">
                        {onCompare && <input type="checkbox" tabIndex={-1} aria-label={`Compare ${item.name}`} title={full && !marked.has(item.key) ? `${MOST_COMPARED} items at most` : "Mark to compare (Space)"} disabled={full && !marked.has(item.key)} checked={marked.has(item.key)} onChange={() => mark(item)} onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} className="h-3.5 w-3.5 accent-gold" />}
                      </span>
                      <span role="gridcell" className="px-1 font-mono tabular" title={cell(r, "type")?.label}>{item.type}</span>
                      <span role="gridcell" className="px-1 font-mono tabular">{item.id}</span>
                      <span role="gridcell" className="flex min-w-0 items-center gap-2 px-1" title={item.name}>
                        {r.icon && <IconSprite cell={r.icon} size={ICON} label="" />}
                        <span className="truncate font-medium text-text-0">{item.name}</span>
                      </span>
                      {has("required_level") && <span role="gridcell" className="px-1 tabular">{gem ? "–" : cell(r, "required_level")?.text}</span>}
                      {has("family") && <span role="gridcell" className="truncate px-1" title={named("family")}>{named("family")}</span>}
                      {has("jobs") && <span role="gridcell" className="truncate px-1" title={named("jobs")}>{named("jobs")}</span>}
                    </>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </div>
      {head && count === 0 && !error && <p className="text-xs text-text-2">No item is found.{isSet(find) ? " Change or clear the filters." : ""}</p>}
    </>
  );
}
