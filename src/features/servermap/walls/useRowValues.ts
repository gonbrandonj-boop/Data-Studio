// The values a server map's rows take from other tables (wallsApi `values`), read again when the map changes.
import { useEffect, useState } from "react";
import { errorMessage } from "../../../lib/api";
import { wallsApi, type RowValues } from "./wallsApi.ts";

/** `revision`: the table's; null values until they are read, and `problem` when they cannot be. */
export function useRowValues(tableId: number, archiveId: number | null, revision: number) {
  const [values, setValues] = useState<RowValues | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let live = true; // the latest answer wins
    wallsApi.values(tableId, archiveId).then(
      (v) => live && (setValues(v), setProblem(null)),
      (x: unknown) => live && setProblem(errorMessage(x)),
    );
    return () => void (live = false);
  }, [tableId, archiveId, revision]);
  return { values, problem };
}
