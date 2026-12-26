// Grid, tiles or the record view, as the list's view has it (useViews). Tiles show only in a list of the full editor;
// the record view (Direction D v31's document: the list as a column, the row's model on a stage, its fields beside it)
// only in a list whose rows have models (`staged`). A view kept as "record" for a list without models is the grid.
import { useId, useState } from "react";
import { COLUMN_ROW } from "./tiles";
import type { useViews } from "./useViews";

export type TileMode = ReturnType<typeof useTileMode>;

export function useTileMode({ mode, setMode }: Pick<ReturnType<typeof useViews>, "mode" | "setMode">, isList: boolean, staged: boolean) {
  const [perRow, onPerRow] = useState(1);
  const gridId = useId();
  const available = isList;
  const column = available && staged && mode === "record";
  return {
    mode: mode === "record" && !column ? "grid" as const : mode,
    setMode,
    available,
    /** The record view can be chosen: the list's rows have models. */
    staged: available && staged,
    /** The record view is shown: the list is one column of name rows. */
    column,
    gridId,
    perRow,
    onPerRow,
    /** Tiles per row while tiles or the column are shown, else null. */
    tiles: column ? 1 : available && mode === "tiles" ? perRow : null,
    /** The height one row of tiles takes, its gap included: what a page step is counted in. */
    step: column ? COLUMN_ROW : null,
  };
}
