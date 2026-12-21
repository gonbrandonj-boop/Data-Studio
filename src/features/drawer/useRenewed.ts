// What a drawer panel reads of a table: read when the panel opens, and again a moment after the table changed, never
// at every key and never while a change of the table runs (a read holds the table).
import { useEffect, useRef, useState } from "react";
import { errorMessage, type TableState } from "../../lib/api";
import { runningChange } from "../table/pending";

/** `value` is of the table as `of` says; `stale` while the table has moved on and the next read is on its way. */
export function useRenewed<T>(tableId: number, state: TableState | undefined, delay: number, read: () => Promise<T>) {
  const [got, setGot] = useState<{ value: T; of: TableState | undefined } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const first = useRef(true);
  const latest = useRef(read);
  latest.current = read;
  useEffect(() => {
    let live = true;
    let timer = 0;
    const go = () => {
      if (runningChange(tableId) !== null) return void (timer = window.setTimeout(go, delay));
      setError(null); // an error is of the read that failed, not of the one now asked
      latest.current().then(
        (value) => live && (setGot({ value, of: state }), setError(null)),
        (e: unknown) => live && setError(errorMessage(e)),
      );
    };
    timer = window.setTimeout(go, first.current ? 0 : delay);
    first.current = false;
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [tableId, state, delay]);
  return { value: got?.value ?? null, of: got?.of, stale: got !== null && got.of !== state, error };
}
