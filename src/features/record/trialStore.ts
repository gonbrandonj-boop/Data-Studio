// "Try edit" (Direction D v31's trial; TryEdit.tsx) is in two places at once: its three steps stand over Properties,
// and the game's tooltip with the tried value is drawn under the model. This is what the two share, one per open
// table, for the run only: a trial is a way of reading, never a part of the table.
import { create } from "zustand";

export interface Trying {
  /** The row it is of (recordForm.ts `rowKeyOf`); null until Properties has taken it. Another row ends it. */
  at: string | null;
  /** A value the field takes that the row does not hold: what the strip draws beside the row as it is. */
  tried: { field: string; value: string } | null;
  /** The guided first edit from Home (home/firstEdit.ts): the trial names its steps and starts on the item's level,
   *  with `seed` the level chosen on Home's card, where one was. Absent for a trial opened on the row itself. */
  guided?: { seed: number | null };
}

export const useTrials = create<Record<number, Trying>>(() => ({}));

/** What had the keyboard when a table's trial opened: it has it again when the trial closes. */
const origins = new Map<number, HTMLElement | null>();

export function openTrial(tableId: number, guided?: Trying["guided"]): void {
  const el = document.activeElement;
  origins.set(tableId, el instanceof HTMLElement && el !== document.body ? el : null);
  useTrials.setState({ [tableId]: { at: null, tried: null, ...(guided && { guided }) } });
}

/** Ends a table's trial. Returns what had the keyboard when it opened, for the caller to give it back. */
export function endTrial(tableId: number): HTMLElement | null {
  const back = origins.get(tableId) ?? null;
  origins.delete(tableId);
  if (useTrials.getState()[tableId]) useTrials.setState((s) => Object.fromEntries(Object.entries(s).filter(([id]) => Number(id) !== tableId)), true);
  return back;
}

/** Properties takes the trial for the row it shows. */
export const bindTrial = (tableId: number, at: string): void => useTrials.setState((s) => (s[tableId] && s[tableId]!.at === null ? { [tableId]: { ...s[tableId]!, at } } : s));

/** The value tried now, or null: none, one the field does not take, or the one the row holds. */
export function setTried(tableId: number, tried: Trying["tried"]): void {
  useTrials.setState((s) => {
    const was = s[tableId];
    if (!was || (was.tried?.field === tried?.field && was.tried?.value === tried?.value)) return s;
    return { [tableId]: { ...was, tried } };
  });
}
