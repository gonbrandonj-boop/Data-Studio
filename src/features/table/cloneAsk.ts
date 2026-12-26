// What asks a table to open its Clone window on a row from elsewhere than its own row menu: the record form's Clone
// button, once the form has closed. The table's row menu hook takes the ask (useRowTemplate.tsx); nothing is made here.
import { create } from "zustand";

/** `row`: the row's document index in the table's list of records. */
export const useCloneAsk = create<{ asked: { tableId: number; row: number } | null }>(() => ({ asked: null }));

export const askClone = (tableId: number, row: number): void => useCloneAsk.setState({ asked: { tableId, row } });
