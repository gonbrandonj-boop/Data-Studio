import { memo, type CSSProperties, type RefObject } from "react";
import { ChevronRight } from "lucide-react";
import type { ColumnView, RowView } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import type { EditorProps } from "./editors/shared";
import { NumberEditor } from "./editors/NumberEditor";
import { NumbersEditor } from "./editors/NumbersEditor";
import { TextEditor } from "./editors/TextEditor";
import { CellLabel } from "./CellLabel";
import { cellLook, foundLetters } from "./cellLook";
import { IconSprite } from "./IconSprite";
import { iconSize } from "./icons";
import { Hl } from "./Highlight";
import { DRILL, type Editing } from "./common";
import { cellDisplay, isLongText, TONE_CLASS } from "./record";
import { contains, hasRow, type Bounds, type Selection } from "./selection";
import type { GridProps } from "./Grid";
import { PinnedMark } from "../record/RowStar";

export type RowHandlers = Pick<GridProps, "onCellDown" | "onRowDown" | "onCellEnter" | "onMenu" | "startEdit" | "editRow" | "commit" | "cancelEdit" | "navigate" | "cellPath">;

interface RowProps {
  r: RowView | undefined;
  position: number;
  top: number;
  height: number;
  template: string;
  /** Display positions to render, ascending. */
  cols: number[];
  display: number[];
  columns: ColumnView[];
  /** By schema index: the column stands at the right (atRight). */
  right: boolean[];
  pinnedCount: number;
  /** x of each pinned column, past the row numbers. */
  pinnedLeft: number[];
  /** Stands for `sel` in the comparison: see rowSelection. */
  selKey: string;
  sel: Selection | null;
  bounds: Bounds;
  editing: Editing | null;
  /** The filter's plain words, marked in cell text, labels and row names. */
  search: string[];
  isList: boolean;
  hasNames: boolean;
  /** The list's type, for what an item's cells draw beside their value (cellLook). */
  typeName: string;
  editable: boolean;
  /** The row is pinned (usePinnedRows): a star stands after its name, as on a row of the list and on a tile. */
  starred: boolean;
  gridId: string;
  handlers: RefObject<RowHandlers>;
}

export function CellEditor(p: EditorProps) {
  const kind = p.column.kind;
  return kind === "numbers" ? <NumbersEditor {...p} /> : kind === "integer" || kind === "float" ? <NumberEditor {...p} /> : <TextEditor {...p} />;
}

/** One letter per class, as the client's `jobs` lists them: Fighter, Defender, Ranger, Archer, Mage, Priest. */
const LETTERS = [..."FDRAMP"];

function Row(p: RowProps) {
  const { r, position, template, cols, display, columns, pinnedCount, pinnedLeft, sel, bounds, editing, isList, hasNames, editable, gridId, handlers } = p;
  const h = () => handlers.current;
  const isSelected = isList && sel ? hasRow(sel, position, bounds) : false;
  const sticky = (ci: number): CSSProperties | undefined => (ci < pinnedCount ? { position: "sticky", left: pinnedLeft[ci], zIndex: 1 } : undefined);
  return (
    <div
      role="row"
      aria-rowindex={position + 2}
      // `--row` is the row's own ground: striped, and lit while the row is the one in front. The cells that stay in
      // place when the table scrolls sideways are painted with it, so nothing shows through them.
      className={cx(
        "group/row absolute right-0 left-0 grid items-stretch border-b border-line/65 bg-[var(--row)] text-sm",
        isSelected ? "[--row:var(--grid-current)]" : cx(position % 2 ? "[--row:var(--grid-row-alt)]" : "[--row:var(--grid-row)]", "hover:[--row:var(--color-bg-3)]"),
      )}
      style={{ top: p.top, height: p.height, gridTemplateColumns: template }}
    >
      {r ? (
        <>
          <div
            role="rowheader"
            aria-colindex={1}
            className={cx(
              "flex items-center truncate px-2 font-mono",
              isList
                ? cx("sticky left-0 z-[1] tabular", hasNames ? "gap-2" : "justify-end", isSelected
                  ? "bg-[var(--grid-current-name)] text-gold shadow-[inset_3px_0_var(--color-gold),1px_0_0_var(--color-line-strong)]"
                  : "bg-[var(--row)] text-text-2 shadow-[1px_0_0_var(--color-line-strong)]")
                : "text-text-1",
            )}
            onMouseDown={(e) => h().onRowDown(e, position)}
            onMouseEnter={(e) => h().onCellEnter(position, 0, e.buttons)}
            onContextMenu={isList ? (e) => h().onMenu(e, "row", position, -1) : undefined}
            onDoubleClick={() => h().editRow?.(position)}
            title={isList ? (r.name !== undefined ? `${r.label}: ${r.name}` : undefined) : r.label}
          >
            <span className={hasNames ? "min-w-11 shrink-0 text-right" : undefined}>
              <Hl text={r.label} words={p.search} />
            </span>
            {isList && r.icon && <IconSprite cell={r.icon} size={iconSize(p.height)} label={r.name ?? r.label} showInitial />}
            {r.form && <span className="shrink-0 rounded-xs border border-line px-1 font-sans text-2xs text-text-2">{r.form}</span>}
            {hasNames && r.name !== undefined && (
              <span className={cx("min-w-0 truncate font-sans", r.namePlaceholder ? "text-text-3/70 italic" : "font-semibold text-text-0")}>
                <Hl text={r.name} words={p.search} />
              </span>
            )}
            {/* Direction D v31's grid (grid.jsx:201): a star after the name of a pinned row. */}
            {p.starred && <PinnedMark />}
          </div>
          {cols.map((ci) => {
            const si = display[ci] as number;
            const cell = r.cells[si];
            if (!cell) return null;
            const isActive = sel?.active.row === position && sel.active.col === ci;
            const inBlock = sel ? contains(sel, { row: position, col: ci }, bounds) : false;
            const isEditing = editing?.row === position && editing.col === ci;
            const drill = DRILL.includes(cell.kind);
            const shown = cellDisplay(cell);
            const muted = shown.tone === "value" ? null : TONE_CLASS[shown.tone];
            const look = isEditing ? null : cellLook(p.typeName, columns[si]?.key ?? "", cell.text);
            const classes = look?.kind === "classes" && cell.classes ? look.on : null;
            const found = classes && foundLetters(classes, cell.label ?? "", p.search);
            return (
              <div
                key={si}
                style={{ ...sticky(ci), gridColumnStart: ci + 2 }}
                id={`${gridId}-cell-r${position}-c${ci}`}
                role="gridcell"
                aria-colindex={ci + 2}
                aria-selected={inBlock}
                aria-readonly={cell.editable && editable ? undefined : true}
                onMouseDown={(e) => h().onCellDown(e, position, ci)}
                onMouseEnter={(e) => h().onCellEnter(position, ci, e.buttons)}
                onContextMenu={isList ? (e) => h().onMenu(e, "cell", position, ci) : undefined}
                onDoubleClick={() => (h().editRow ?? h().startEdit)(position, ci)}
                className={cx(
                  "flex min-w-0 items-center border-r border-line/35 px-3",
                  ci === pinnedCount - 1 && "border-r border-line-strong/55",
                  isActive
                    ? "bg-[var(--grid-cell)]"
                    : ci < pinnedCount
                      ? inBlock
                        ? "bg-[color-mix(in_srgb,var(--color-gold)_15%,var(--row))]"
                        : "bg-[var(--row)]"
                      : inBlock && "bg-gold/15",
                  isActive && "shadow-[inset_0_0_0_1px_var(--color-gold)] group-focus:shadow-[inset_0_0_0_2px_var(--color-gold)]",
                  ["integer", "float", "numbers"].includes(cell.kind) && "font-mono tabular",
                  isList && p.right[si] && "justify-end",
                  cell.kind === "bool" && "justify-center",
                  cell.agrees !== undefined && "relative",
                  cell.kind === "utf8" || cell.kind === "codePage" ? "font-sans" : "font-mono",
                )}
                title={(cell.absent ? "not stored: the client reads the default" : cell.labelDetail ? `${cell.text}: ${cell.labelDetail}` : cell.text) + (cell.agrees === undefined ? "" : `\nThe database has ${cell.agrees ? (cell.server ?? "the same") : cell.server || "nothing"}`)}
              >
                {cell.agrees === false && <span role="img" aria-label={`The database has ${cell.server || "nothing"}`} className="pointer-events-none absolute top-0 right-0 border-t-[7px] border-l-[7px] border-t-err border-l-transparent" />}
                {cell.agrees && <span className="sr-only">The database has {cell.server ?? "the same"}</span>}
                {look?.kind === "bar" && (
                  <span aria-hidden className="mr-2 min-w-0 flex-1">
                    <span className={cx("block h-[5px] rounded-xs", inBlock ? "bg-gold" : "bg-text-2")} style={{ width: `${look.share * 100}%` }} />
                  </span>
                )}
                {isEditing ? (
                  <CellEditor
                    column={columns[si] as ColumnView}
                    initial={editing.text}
                    base={editing.base}
                    at={editing}
                    replaceWith={editing.replaceWith}
                    multiline={isLongText(editing.text)}
                    onCommit={(t, dr, dc, blur) => void h().commit(editing, t, dr, dc, blur)}
                    onCancel={(warn, typed) => h().cancelEdit(editing, warn, typed)}
                  />
                ) : drill ? (
                  <button
                    type="button"
                    className={cx(
                      "flex min-w-0 items-center gap-1 text-gold/90 hover:text-gold",
                      // A labelled drill cell (an item's record bytes hold its set id) leaves room for the name.
                      cell.label !== undefined && "max-w-[55%] shrink-0",
                    )}
                    onClick={(e) => {
                      e.stopPropagation();
                      const c = columns[si];
                      if (c) h().navigate(h().cellPath(r, c));
                    }}
                  >
                    <span className={cx("truncate", muted)}>
                      <Hl text={shown.text} words={p.search} />
                    </span>
                    <ChevronRight size={11} className="shrink-0" />
                  </button>
                ) : (
                  <span
                    className={cx(
                      "truncate",
                      cell.label !== undefined && cell.kind === "integer" && "shrink-0", // a long name never cuts the number
                      (look?.kind === "bar" || classes) && "max-w-full shrink-0", // nor does what is drawn beside it
                      look?.kind === "bar" && "min-w-[min(100%,4ch)] text-right", // so every bar is as long
                      cell.agrees !== undefined ? (cell.agrees ? "text-ok" : "text-err") : (muted ?? (cell.editable && editable ? "text-text-0" : "text-text-2")),
                      cell.text.startsWith("#") && (cell.kind === "codePage" || cell.kind === "utf8") && "font-mono text-warn/90",
                      cell.agrees === undefined && cell.kind === "bool" && cell.text.startsWith("true") && "text-ok",
                    )}
                  >
                    <Hl text={shown.text} words={p.search} />
                  </span>
                )}
                {classes ? (
                  <span title={cell.label} className="ml-3 flex min-w-0 gap-1 overflow-hidden">
                    <span className="sr-only">{cell.label}</span>
                    {classes.map((on, i) => (
                      <span key={i} aria-hidden className={cx(on ? "font-bold text-text-0" : found?.[i] ? "text-text-0" : "text-text-3", found?.[i] && "rounded-xs bg-gold/30")}>
                        {LETTERS[i]}
                      </span>
                    ))}
                  </span>
                ) : (
                  !isEditing && <CellLabel cell={cell} search={p.search} />
                )}
              </div>
            );
          })}
        </>
      ) : (
        <div role="gridcell" aria-colindex={1} aria-busy="true" className="col-span-full flex items-center px-3">
          <span className="h-2 w-48 rounded-xs bg-bg-3" />
        </div>
      )}
    </div>
  );
}

const onRow = (p: RowProps) => (p.editing?.row === p.position ? p.editing : null);
/** Every prop by identity, except `sel` (its `selKey` stands for it) and `editing` (only when it is on this row). */
function same(a: RowProps, b: RowProps): boolean {
  for (const k of Object.keys(a) as (keyof RowProps)[]) {
    if (k === "sel") continue;
    if (k === "editing" ? onRow(a) !== onRow(b) : a[k] !== b[k]) return false;
  }
  return true;
}

export const GridRow = memo(Row, same);
