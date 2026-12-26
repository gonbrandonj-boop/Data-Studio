// Where "My fields" (myFields.ts) is kept on this PC, and one count every open Properties panel reads it by: a list
// chosen in one pane is the list in the other at once, so neither writes an older one over it.

import { useMemo } from "react";
import { create } from "zustand";
import { keptAt, parseKept } from "./myFields.ts";

const useRev = create<{ rev: number }>(() => ({ rev: 0 }));

/** The list kept for a kind of row; null when none is, or storage is switched off (the first set is shown then). */
export function useKeptFields(typeName: string): string[] | null {
  const rev = useRev((s) => s.rev);
  return useMemo(() => {
    try {
      return parseKept(localStorage.getItem(keptAt(typeName)));
    } catch {
      return null;
    }
  }, [typeName, rev]); // eslint-disable-line react-hooks/exhaustive-deps -- read again when one is kept
}

/** Keeps `list` for a kind of row. Storage switched off: nothing is kept, and the set shown stays the first one. */
export function keepFields(typeName: string, list: readonly string[]): void {
  try {
    localStorage.setItem(keptAt(typeName), JSON.stringify(list));
  } catch {
    // nothing is kept
  }
  useRev.setState((s) => ({ rev: s.rev + 1 }));
}
