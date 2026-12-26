// A view a table is asked to open in, once. The rail's Items and Monsters open their table as Direction D v31 draws
// them, in the record view; a table opened as a table (the Tables page, Files, Quick Edit) opens as the grid. The
// ask is taken by the table's first list once its view is applied (useViews); a table already open keeps the view it
// was left in, since nothing asks then.

import { create } from "zustand";
import type { ViewLayout } from "./views";

export const useModeAsk = create<Record<number, ViewLayout["mode"] | undefined>>(() => ({}));

export function askMode(tableId: number, mode: ViewLayout["mode"]): void {
  useModeAsk.setState({ [tableId]: mode });
}
