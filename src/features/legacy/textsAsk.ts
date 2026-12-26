// A table's texts, asked for from outside a client's Tables page (the Records list's "Languages"). The page opens
// them, as the button on the table's own line does, once it has read the client's tables.

import { create } from "zustand";

/** `label`: the table by the name Quick edit lists it under (lib/legacy/quick.ts). */
export const useTextsAsk = create<{ asked: { id: number; label: string } | null }>(() => ({ asked: null }));

export function askTexts(id: number, label: string): void {
  useTextsAsk.setState({ asked: { id, label } });
}
