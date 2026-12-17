import { useCallback, useRef, useState, type SetStateAction } from "react";
import type { Selection } from "./selection";

/** The selection, plus a ref to the one chosen last, readable before React re-renders (run reads it, commit's move down included). */
export function useSel() {
  const [sel, setSelState] = useState<Selection | null>(null);
  const selRef = useRef<Selection | null>(null);
  const setSel = useCallback((v: SetStateAction<Selection | null>) => {
    selRef.current = typeof v === "function" ? v(selRef.current) : v;
    setSelState(selRef.current);
  }, []);
  return { sel, selRef, setSel };
}
