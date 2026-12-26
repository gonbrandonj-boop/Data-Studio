// A model looked at in Properties' picker (FormModel.tsx): the stage beside the panel draws it as a draft of the row,
// which changes nothing in the table, until the picker lets it go. One at a time: the picker's row and table say whose.

import { create } from "zustand";
import type { FieldEdit } from "../../lib/api";

export interface Look { tableId: number; row: number; edits: FieldEdit[] }

export const useModelLook = create<{ look: Look | null }>(() => ({ look: null }));

export const lookAt = (look: Look | null): void => useModelLook.setState({ look });

/** Lets go of the look, if it is this row's (a picker that closes does not take another row's away). */
export const lookEnd = (tableId: number, row: number): void => {
  const now = useModelLook.getState().look;
  if (now && now.tableId === tableId && now.row === row) lookAt(null);
};

/** What the stage of row `row` of table `tableId` draws for the look: its writes, or null when the look is not its own. */
export const lookOf = (look: Look | null, tableId: number, row: number | undefined): FieldEdit[] | null =>
  look && look.tableId === tableId && look.row === row ? look.edits : null;
