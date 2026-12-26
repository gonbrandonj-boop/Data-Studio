// What asks for the History of an open table (HistoryLayer): its named snapshots.
import { create } from "zustand";

export const useHistoryAsk = create<{ tableId: number | null }>(() => ({ tableId: null }));

export const askHistory = (tableId: number): void => useHistoryAsk.setState({ tableId });
