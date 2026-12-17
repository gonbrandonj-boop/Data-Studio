// Grid or tiles, as the list's view has it (useViews). Tiles show only in a list of the full editor.
import { useId, useState } from "react";
import type { useViews } from "./useViews";

export type TileMode = ReturnType<typeof useTileMode>;

export function useTileMode({ mode, setMode }: Pick<ReturnType<typeof useViews>, "mode" | "setMode">, isList: boolean) {
  const [perRow, onPerRow] = useState(1);
  const gridId = useId();
  const available = isList;
  return { mode, setMode, available, gridId, perRow, onPerRow, /** Tiles per row while tiles are shown, else null. */ tiles: available && mode === "tiles" ? perRow : null };
}
