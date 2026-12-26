// The toolbar: the second row of the editor (what is shown), or in the map inspector the one row with everything.

import { lazy, Suspense, useState, type ReactNode, type RefObject } from "react";
import { Columns3, CopyPlus, Filter, LayoutGrid, LayoutPanelLeft, PanelRight, Plus, Rows3, Search, Sigma, Trash2, X } from "lucide-react";
import type { GridView, NewRowForm, RowView, TableInfo } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { Button, cx, IconButton, TextInput } from "../../components/ui/primitives";
import { asksKind, createWords, formOf } from "./create.ts";
import { stepsEqual, TIGHT, TIGHT_WIDE, WORD, WORD_WIDE, WORLD_TIGHT, WORLD_WORD } from "./common";
import type { ColumnManagerProps } from "./ColumnManager";
import { DENSITY, type Density } from "./layout";
import type { TileMode } from "./useTileMode";
import type { useViews } from "./useViews";
import { ViewsMenu } from "./ViewsMenu";
import type { Seen } from "./seen";
import { AUTOMATIC, fromWords } from "./pageAdvice";

const ColumnManager = lazy(() => import("./ColumnManager"));
const NewNpc = lazy(() => import("./NewNpc"));
import { PinnedOnly } from "../record/RowStar";
const NewNumber = lazy(() => import("./NewNumber"));
const NewThing = lazy(() => import("./NewThing"));

export interface ToolbarProps {
  info: TableInfo;
  head: GridView | null;
  isList: boolean;
  busy: boolean;
  total: number;
  selectedCount: number;
  /** The active row, which a new item is like. */
  near: RowView | undefined;
  text: string;
  setText: (text: string) => void;
  /** A place of the typed filter the list did not understand, cut out of the text, and why (filters.ts `typedProblem`). */
  filterSaid: { before: string; at: string; after: string; message: string } | null;
  filterRef: RefObject<HTMLInputElement | null>;
  /** The combined filter (expression and chips) is not empty. */
  filtered: boolean;
  filterOpen: boolean;
  toggleFilter: () => void;
  canGrow: boolean;
  canRemove: boolean;
  positionLocked: boolean;
  undo: () => void;
  redo: () => void;
  insertRow: (duplicate: boolean) => void;
  /** Ins: a new row after the active one. */
  insertKey: () => void;
  /** The add button: a new row (of kind `like`: [`create.ts`] `kindKey`; or as the creation form asks, NewThing.tsx), then its editor. */
  create: (like?: number, form?: NewRowForm, read?: Seen) => void;
  /** The read of the table the rows shown are of (`useGrid`). */
  seen: () => Seen | undefined;
  /** A new row with the number chosen, or the next free one; `open`: then its editor. */
  createNumbered: (open: boolean, at: number | null, key?: string) => void;
  removeRows: () => void;
  openBatch: () => void;
  openExport: () => void;
  openImport: () => void;
  showShortcuts: () => void;
  setCodePage: (label: string) => Promise<void>;
  density: Density;
  setDensity: (d: Density) => void;
  cols: Omit<ColumnManagerProps, "onClose">;
  views: ReturnType<typeof useViews>;
  tileMode: TileMode;
  /** The record panel beside the grid or tiles. */
  record: { open: boolean; toggle: () => void };
}

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none disabled:text-text-3";

export function DensitySelect({ density, setDensity }: Pick<ToolbarProps, "density" | "setDensity">) {
  return (
    <select aria-label="Row density" className={SELECT} value={density} onChange={(e) => setDensity(e.target.value as Density)}>
      <option value="compact">Compact ({DENSITY.compact} px)</option>
      <option value="comfortable">Comfortable ({DENSITY.comfortable} px)</option>
      <option value="spacious">Spacious ({DENSITY.spacious} px)</option>
    </select>
  );
}

export function CodePageSelect({ info, setCodePage }: { info: TableInfo; setCodePage: (label: string) => void }) {
  // A page chosen for this table shows as that page; any other shows as Automatic, with the page it gave.
  const byHand = info.pageFrom === "table";
  const now = info.codePages.find(([label]) => label === info.codePage)?.[1] ?? info.codePage;
  return (
    <select
      aria-label="Code page of byte text"
      title={`Code page this table's texts (names, descriptions) are shown and typed in: ${now}, ${fromWords(info.pageFrom)}. A page chosen here is kept for this table, also the next time it opens, until Automatic is chosen. The file does not record it, and no byte of it changes.`}
      className={SELECT}
      value={byHand ? info.codePage : AUTOMATIC}
      onChange={(e) => setCodePage(e.target.value)}
    >
      <option value={AUTOMATIC}>{byHand ? "Automatic" : `Automatic: ${now}`}</option>
      {info.codePages.map(([label, name]) => (
        <option key={label} value={label}>
          {name}
        </option>
      ))}
    </select>
  );
}

export function RowCount({ head, total, filtered, selectedCount }: Pick<ToolbarProps, "head" | "total" | "filtered" | "selectedCount">) {
  const rows = `${formatCount(total)} ${head && filtered ? `of ${formatCount(head.count)}` : "rows"}`;
  const selected = selectedCount > 0 && `${formatCount(selectedCount)} selected`;
  // Where both do not fit, the rows wrap out of sight: no number is ever cut, and what Delete works on always shows.
  return (
    <div className="flex h-4 flex-row-reverse flex-wrap justify-end overflow-hidden text-xs leading-4 whitespace-pre text-text-2 tabular" title={selected ? `${rows} · ${selected}` : rows}>
      {selected && <span className="text-gold">{selected}</span>}
      <span>{selected ? `${rows} · ` : rows}</span>
    </div>
  );
}

/** "Create new Item" and the like: a new row, then its editor. A new NPC asks its kind first (NewNpc.tsx). */
export function NewRow({ info, head, canGrow, busy, create, createNumbered, insertKey, positionLocked, isList, near, seen }: Pick<ToolbarProps, "info" | "head" | "canGrow" | "busy" | "create" | "createNumbered" | "insertKey" | "positionLocked" | "isList" | "near" | "seen">) {
  const [kinds, setKinds] = useState(false);
  const path = head?.path ?? [];
  const words = createWords(info.schemaId, path);
  const thing = words !== "New row"; // a list of a known thing: its editor opens on the new row
  const form = formOf(info.schemaId, path);
  const asks = asksKind(info.schemaId, path);
  const number = !asks && !form && !!head?.numbered;
  const at = near && !positionLocked ? near.index + 1 : null;
  const menu = asks || form !== null || number;
  return (
    <div className="relative">
      <Button
        tone="ghost"
        icon={Plus}
        className={cx(WORLD_TIGHT, !isList && "invisible")}
        disabled={!canGrow || busy}
        aria-haspopup={form || number ? "dialog" : asks ? "menu" : undefined}
        onClick={() => (menu ? setKinds((k) => !k) : thing ? create() : insertKey())}
        title={!canGrow ? "This list has a fixed length" : positionLocked || undefined ? `${words} at the end${thing ? ", then edit it" : ""}${positionLocked ? ". Its number is its place in the list" : ""}` : `${words} after the selected one${thing ? " (Ins adds a row without the editor)" : " (Ins)"}; a new item is of its type`}
      >
        <span className={WORLD_WORD}>{words}</span>
      </Button>
      {kinds && (
        <Suspense fallback={null}>
          {form ? (
            <NewThing tableId={info.tableId} path={path} thing={form} near={near ? { row: near.index, type: Number(near.cells[head?.columns.findIndex((c) => c.key === "key") ?? -1]?.text ?? 0) >> 8 } : null} seen={seen} onCreate={(f, read) => create(undefined, f, read)} onClose={() => setKinds(false)} />
          ) : number ? (
            <NewNumber tableId={info.tableId} path={path} words={words} near={near?.index ?? null} at={at} onCreate={(key) => createNumbered(thing, at, key)} onClose={() => setKinds(false)} />
          ) : (
            <NewNpc tableId={info.tableId} path={path} onPick={create} onClose={() => setKinds(false)} />
          )}
        </Suspense>
      )}
    </div>
  );
}

// Each word shows from the window width at which the table's name and the longest count ("16,384 of 28,171 · 16,384
// selected") stay whole beside it. Drops and a file's badge take of the same room: `data-tight` says which.
const DELETE_WORD = `${WORLD_WORD} in-data-[tight=file]:@max-[1235px]:sr-only in-data-[tight=server]:@max-[1235px]:sr-only in-data-[tight=drops]:@max-[1305px]:sr-only`;
const DUPLICATE_WORD = `${WORLD_WORD} in-data-[tight=file]:@max-[1235px]:sr-only in-data-[tight=server]:@max-[1305px]:sr-only in-data-[tight=drops]:@max-[1375px]:sr-only`;
const ROW_ACTION = "in-data-tight:@max-[1399px]:px-1.5";

/** What the selected rows can do. */
export function RowActions({ canGrow, canRemove, busy, selectedCount, insertRow, removeRows, openBatch, positionLocked }: Pick<ToolbarProps, "info" | "canGrow" | "canRemove" | "busy" | "selectedCount" | "insertRow" | "removeRows" | "openBatch" | "positionLocked">) {
  return (
    <>
      <Button tone="ghost" icon={CopyPlus} className={ROW_ACTION} disabled={!canGrow || selectedCount !== 1 || busy} onClick={() => insertRow(true)} title={"Copy the selected row (it gets a new key or id)"}>
        <span className={DUPLICATE_WORD}>Duplicate</span>
      </Button>
      <Button tone="ghost" icon={Trash2} className={ROW_ACTION} disabled={!canRemove || busy} onClick={removeRows} title={positionLocked ? "Only rows at the end can be removed here" : "Remove the selected rows"}>
        <span className={DELETE_WORD}>Delete</span>
      </Button>
      <Button tone="ghost" icon={Sigma} className={TIGHT} disabled={selectedCount === 0 || busy} onClick={() => openBatch()} title="Set, add to or scale one column on every selected row, or scale several columns by a percent">
        <span className={WORLD_WORD}>Batch edit…</span>
      </Button>
    </>
  );
}

const FILTER_SAID = "filter-said";

/** Under the toolbar, over the grid (the toolbar keeps its height) and never wider than it: the filter as typed with the place the list
 *  did not understand marked, and why. The rows shown are those the filter finds as the list read it. */
function FilterSaid({ before, at, after, message }: { before: string; at: string; after: string; message: string }) {
  return (
    <div id={FILTER_SAID} role="status" className="absolute top-full left-3 z-30 mt-1 w-fit max-w-[calc(100%-1.5rem)] rounded-sm border border-warn/60 bg-bg-1 px-2.5 py-1.5 text-xs float-shadow">
      {at && (
        <p className="font-mono break-all whitespace-pre-wrap text-text-1">
          {before}
          <mark className="rounded-xs bg-warn/25 text-text-0 underline decoration-warn decoration-wavy underline-offset-2">{at}</mark>
          {after}
        </p>
      )}
      <p className={cx("text-text-0", at && "mt-1")}>{message}</p>
    </div>
  );
}

/** `tools`: the switch to the page that can take the grid's place. `quick`: the list's quick filters. `about`: the map
 *  inspector's About this list button (the header has its own). */
export function Toolbar(p: ToolbarProps & { tools?: ReactNode; quick?: ReactNode; about?: ReactNode }) {
  const { isList, text, setText } = p;
  const [colsOpen, setColsOpen] = useState(false);
  const hiddenColumns = p.cols.columns.filter((c) => p.cols.layout.hidden.includes(c.key)).length;
  const shownCount = `${p.cols.columns.length - hiddenColumns}/${p.cols.columns.length}`;
  return (
    // One height in every view of a table, so the grid under it never jumps. A row with quick filters that does not
    // fit its area takes a second line (styles/studio.css): nothing lies over its neighbour or leaves the window. The
    // filters keep their place on the first line; the tools at the right end go down together.
    <div data-tight={p.quick ? "full" : ""} className={cx("relative flex shrink-0 items-center gap-2 border-b border-line bg-bg-0 px-3", "h-11")}>
      {isList && p.filterSaid && <FilterSaid {...p.filterSaid} />}
      {p.tools}
      {isList && (
        <>
          <div className={cx("relative", p.quick ? "max-w-[200px] min-w-[130px] flex-[1_1_130px]" : "w-[clamp(200px,26vw,360px)] min-w-[150px] shrink")}>
            <Search size={14} className="pointer-events-none absolute top-1/2 left-2 -translate-y-1/2 text-text-2" />
            <TextInput
              ref={p.filterRef}
              className={cx("w-full pl-7", text && "pr-7")}
              aria-label="Filter rows"
              aria-invalid={p.filterSaid ? true : undefined}
              aria-describedby={p.filterSaid ? FILTER_SAID : undefined}
              placeholder={p.quick ? "level>=60, name~wolf" : "Find text, or level>=60, name~wolf"}
              title="Plain text matches any cell. Conditions: level>=60, name~wolf (a comma: both). With brackets: level>=60 && (country=0 || country=2), !(grade=0). Signs: = != < <= > >= ~ !~ ^= @"
              value={text}
              onChange={(e) => setText(e.target.value)}
            />

            {text && (
              <button type="button" aria-label="Clear filter" className="absolute top-0 right-0 flex size-7 items-center justify-center rounded-sm text-text-2 hover:text-text-0" onClick={() => { setText(""); p.filterRef.current?.focus(); }}>
                <X size={14} />
              </button>
            )}
          </div>
          <Button tone="ghost" icon={Filter} className={cx(TIGHT, "aria-expanded:bg-bg-3 aria-expanded:text-gold")} data-filter-button aria-expanded={p.filterOpen} aria-haspopup="dialog" onClick={p.toggleFilter} title="Filter on a column">
            <span className={WORD}>Filter</span>
          </Button>
          <PinnedOnly info={p.info} head={p.head && stepsEqual(p.head.path, p.views.path) ? p.head : null} chips={p.views.chips} setChips={p.views.setChips} />
        </>
      )}
      {p.about}
      {(isList && p.quick) || <div className="flex-1" />}
      <div data-tools-end className="ml-auto flex shrink-0 items-center gap-2 empty:hidden">
      {isList && <ViewsMenu {...p.views} />}
      {isList && (
        <div className="relative">
          <Button
            tone="ghost"
            icon={Columns3}
            className={TIGHT_WIDE}
            data-columns-button
            aria-expanded={colsOpen}
            aria-haspopup="dialog"
            onClick={() => setColsOpen((o) => !o)}
            title={`Show, hide, reorder, pin and resize columns${hiddenColumns ? `. ${hiddenColumns} of ${p.cols.columns.length} are hidden` : ""}`}
          >
            <span className={WORD_WIDE}>Columns</span>
            {hiddenColumns > 0 && <span className="ml-1 text-text-2 tabular">{shownCount}</span>}
          </Button>
          {colsOpen && (
            <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Columns" />}>
              <ColumnManager {...p.cols} onClose={() => setColsOpen(false)} />
            </Suspense>
          )}
        </div>
      )}
      {isList && !p.tileMode.column && (
        <Button
          tone={p.record.open ? "default" : "ghost"}
          icon={PanelRight}
          className={TIGHT_WIDE}
          aria-pressed={p.record.open}
          onClick={p.record.toggle}
          title="Every field of the selected row beside the list (Alt+Enter)"
        >
          <span className={WORD_WIDE}>Record</span>
        </Button>
      )}
      {p.tileMode.available && (
        <div role="group" aria-label="View mode" className="flex shrink-0 gap-0.5 rounded-sm bg-bg-1 ring-1 ring-line">
          <IconButton icon={Rows3} label="Grid" active={p.tileMode.mode === "grid"} aria-pressed={p.tileMode.mode === "grid"} onClick={() => p.tileMode.setMode("grid")} />
          <IconButton icon={LayoutGrid} label="Tiles" active={p.tileMode.mode === "tiles"} aria-pressed={p.tileMode.mode === "tiles"} onClick={() => p.tileMode.setMode("tiles")} />
          {p.tileMode.staged && <IconButton icon={LayoutPanelLeft} label="Record view: the list, the row's model and its fields side by side" active={p.tileMode.mode === "record"} aria-pressed={p.tileMode.mode === "record"} onClick={() => p.tileMode.setMode("record")} />}
        </div>
      )}
      </div>
    </div>
  );
}
