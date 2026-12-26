// What shows while a row of the record view's list is dragged (rowDrag.ts): the two places over the open row's
// model, the place over Properties, and the row's name following the pointer. Direction D v31 `studio10.jsx:37-44`
// and `studio10.css:176-182` (the two tiles), `studio12.jsx:21-25` and `studio12.css:62-68` (the one over Properties).
// All three appear as the drag starts, before the pointer is over any of them. Nothing here takes the pointer: the
// drop is found by what lies under it (TileView.tsx).

import { ArrowRight, ArrowRightLeft, Columns2 } from "lucide-react";
import { cx } from "../../components/ui/primitives";
import { RailMark } from "../../components/frame/RailMark";
import { IconSprite } from "./IconSprite";
import { useRowDrag, type DragRow, type RowDrag } from "./rowDrag.ts";
import { compareSays, dropSays, LINEUP_SAYS, VALUES_NOTE, VALUES_READ_ONLY, VALUES_TITLE } from "./rowDragRules.ts";

const TILE = "flex min-w-0 items-center justify-center gap-3 rounded-md border border-dashed border-line-strong bg-[color-mix(in_srgb,var(--chrome-low)_86%,transparent)] px-2.5 text-center text-base font-medium text-text-0 backdrop-blur-[6px] motion-safe:transition-colors motion-safe:duration-(--motion-fast)";
/** The tile the pointer is over: a row let go now goes there. */
const OVER = "border-solid border-gold bg-[color-mix(in_srgb,var(--color-bg-4)_74%,transparent)] shadow-[inset_0_0_0_1px_var(--color-gold)]";

/** The drag of this table without where the pointer is: the two rows and the place under it. The places are drawn
 *  again when the place changes, not with every move (the rows stay the same two objects through a drag). */
function useDragOf(tableId: number): Pick<RowDrag, "open" | "row" | "zone"> | null {
  const open = useRowDrag((s) => (s.drag?.tableId === tableId ? s.drag.open : null));
  const row = useRowDrag((s) => (s.drag?.tableId === tableId ? s.drag.row : null));
  const zone = useRowDrag((s) => (s.drag?.tableId === tableId ? s.drag.zone : null));
  return open && row ? { open, row, zone } : null;
}

/** Over the open row's model: "Compare A with B" has the area, "Add both to Lineup" the band at its foot. */
export function StageDrop({ tableId }: { tableId: number }) {
  const drag = useDragOf(tableId);
  if (!drag) return null;
  return (
    <div data-row-hint="stage" aria-hidden className="pointer-events-none absolute inset-2 z-20 grid grid-rows-[minmax(0,1fr)_73px] gap-[9px]">
      <div data-over={drag.zone === "compare" || undefined} className={cx(TILE, "flex-col text-lg", drag.zone === "compare" && OVER)}>
        <Columns2 size={32} className={drag.zone === "compare" ? "text-gold" : "text-text-1"} />
        <span className="max-w-full break-words">{compareSays(drag.open.name, drag.row.name)}</span>
      </div>
      <div data-over={drag.zone === "lineup" || undefined} className={cx(TILE, drag.zone === "lineup" && OVER)}>
        <span className={cx("flex h-6 w-6 shrink-0 items-center justify-center [&>svg]:h-6 [&>svg]:w-6", drag.zone === "lineup" ? "text-gold" : "text-text-1")}><RailMark page="lineup" /></span>
        <span className="truncate">{LINEUP_SAYS}</span>
      </div>
    </div>
  );
}

function Picture({ row }: { row: DragRow }) {
  return (
    <span className="flex h-[42px] w-[42px] shrink-0 items-center justify-center rounded-md bg-bg-2 shadow-[inset_0_0_0_1px_var(--color-line-strong)]">
      {row.icon ? <IconSprite cell={row.icon} size={32} label={row.name} quiet showInitial /> : <span className="text-base font-semibold text-text-2">{row.name.trim().match(/^./u)?.[0]}</span>}
    </span>
  );
}

/** Over Properties: the dragged row's values, to use in the open row. `editable` false: a table that cannot be
 *  changed shows the two rows' values and gives none, and the place says so. */
export function ValuesDrop({ tableId, editable }: { tableId: number; editable: boolean }) {
  const drag = useDragOf(tableId);
  if (!drag) return null;
  const over = drag.zone === "values";
  return (
    <div data-row-hint="values" data-over={over || undefined} aria-hidden
      className={cx("pointer-events-none absolute inset-[7px] z-30 flex flex-col items-center justify-center gap-3.5 rounded-md border border-dashed p-6 text-center backdrop-blur-[8px] motion-safe:transition-colors motion-safe:duration-(--motion-fast)",
        over ? "border-transparent bg-[color-mix(in_srgb,var(--color-bg-4)_93%,transparent)] shadow-[0_0_0_2px_var(--color-gold)]" : "border-gold bg-[color-mix(in_srgb,var(--chrome-low)_92%,transparent)]")}>
      <ArrowRightLeft size={27} className="text-gold" />
      <b className="text-xl font-semibold tracking-tight text-text-0">{VALUES_TITLE}</b>
      <div className="flex items-center justify-center gap-3.5">
        <Picture row={drag.row} />
        <ArrowRight size={16} className="text-gold" />
        <Picture row={drag.open} />
      </div>
      <span className="max-w-[260px] text-sm leading-normal break-words text-text-1">{editable ? "Use selected values from " : "See the values of "}<b className="font-semibold text-text-0">{drag.row.name}</b>{editable ? " in " : " beside those of "}<b className="font-semibold text-text-0">{drag.open.name}</b>.</span>
      <small className="text-xs text-text-2">{editable ? VALUES_NOTE : VALUES_READ_ONLY}</small>
    </div>
  );
}

/** The dragged row's name beside the pointer, and what letting go does, said once for each place. The line that
 *  says it stays in the page between drags, empty: one that came with its first words would often not be read. */
export function RowGhost({ tableId }: { tableId: number }) {
  const drag = useRowDrag((s) => (s.drag?.tableId === tableId ? s.drag : null));
  return (
    <>
      {drag && (
        <div data-row-ghost aria-hidden style={{ translate: `${drag.at[0] + 12}px ${drag.at[1] + 12}px` }} className="pointer-events-none fixed top-0 left-0 z-50 flex max-w-64 items-center gap-1.5 rounded-sm border border-gold bg-bg-1 px-2 py-1 text-xs text-text-0 float-shadow">
          <span className="truncate">{drag.row.name}</span>
        </div>
      )}
      <span role="status" data-row-said className="sr-only">{drag ? dropSays(drag.zone, drag.open.name, drag.row.name) : ""}</span>
    </>
  );
}
