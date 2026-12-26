// The pinned game stats, one per open table, and the strip that answers "pin" for a table (the command "Pin or
// unpin the selected item's game stats" and Alt+R go through it) and "try a value" (the command of that name). Kept for the run only: a pin is a way of reading,
// not a part of the table.
import { create } from "zustand";
import type { Pinned } from "./stripRules.ts";

export const usePins = create<Record<number, Pinned>>(() => ({}));

export const setPin = (pin: Pinned): void => usePins.setState({ [pin.tableId]: pin });
export const dropPin = (tableId: number): void => usePins.setState((s) => Object.fromEntries(Object.entries(s).filter(([id]) => Number(id) !== tableId)), true);

/** The strip of each table that shows one: what it does when asked to pin. */
const strips = new Map<number, () => void>();
export function standStrip(tableId: number, toggle: () => void): () => void {
  strips.set(tableId, toggle);
  return () => void (strips.get(tableId) === toggle && strips.delete(tableId));
}
/** The strip of each table that can try a value on its row: what opens or closes the trial. */
const trials = new Map<number, () => void>();
export function standTrial(tableId: number, toggle: () => void): () => void {
  trials.set(tableId, toggle);
  return () => void (trials.get(tableId) === toggle && trials.delete(tableId));
}
/** The Properties panel of each table that shows one: what opens its field search (the command "Find a property"). */
const finds = new Map<number, () => void>();
export function standFind(tableId: number, open: () => void): () => void {
  finds.set(tableId, open);
  return () => void (finds.get(tableId) === open && finds.delete(tableId));
}
/** The record view of each table that shows a row: what opens its Quick tools (the command of that name). */
const toolsOf = new Map<number, () => void>();
export function standTools(tableId: number, open: () => void): () => void {
  toolsOf.set(tableId, open);
  return () => void (toolsOf.get(tableId) === open && toolsOf.delete(tableId));
}
/** Asks the table's record view for the row's Quick tools; false where none stands. */
export function askTools(tableId: number): boolean {
  const open = toolsOf.get(tableId);
  open?.();
  return !!open;
}
/** The Properties panel of each table that shows one: what brings one of its fields into view, by its label. */
const fieldsOf = new Map<number, (label: string) => void>();
export function standField(tableId: number, show: (label: string) => void): () => void {
  fieldsOf.set(tableId, show);
  return () => void (fieldsOf.get(tableId) === show && fieldsOf.delete(tableId));
}
/** Asks the table's Properties panel to show a field and put the keyboard in it; false where none stands. */
export function askField(tableId: number, label: string): boolean {
  const show = fieldsOf.get(tableId);
  show?.(label);
  return !!show;
}
/** Asks the table's Properties panel for its field search; false where none stands. */
export function askFind(tableId: number): boolean {
  const open = finds.get(tableId);
  open?.();
  return !!open;
}
/** The strip of each table whose rows have numbers to balance: what opens "Balance by level" (BalanceAdjust.tsx). */
const adjusts = new Map<number, () => void>();
export function standAdjust(tableId: number, open: () => void): () => void {
  adjusts.set(tableId, open);
  return () => void (adjusts.get(tableId) === open && adjusts.delete(tableId));
}
/** Asks the table's strip for "Balance by level"; false where none stands. */
export function askAdjust(tableId: number): boolean {
  const open = adjusts.get(tableId);
  open?.();
  return !!open;
}
/** Whether the table's Properties stand on a row a value can be tried on (the guided first edit waits for it). */
export const canAskTrial = (tableId: number): boolean => trials.has(tableId);
/** Asks the table's strip to open or close its trial; false where none stands. */
export function askTrial(tableId: number): boolean {
  const toggle = trials.get(tableId);
  toggle?.();
  return !!toggle;
}
/** Asks the table's strip to pin or unpin; false where no strip of it stands (no item's record is shown). */
export function askPin(tableId: number): boolean {
  const toggle = strips.get(tableId);
  toggle?.();
  return !!toggle;
}
