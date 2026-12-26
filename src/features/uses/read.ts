// Asking an open old client's index for an answer of its tables as they are now (lib/legacy/graph.ts).
import { useEffect, useState } from "react";
import { errorMessage } from "../../lib/api";
import { ensureIndexed, isCurrent, type Answer } from "../../lib/legacy/graph";

/** How often an answer is asked for again when a table changed while it was read. */
const TRIES = 3;

export const CHANGING = "The client's tables changed while they were read. Nothing is shown of them as they were: read again.";

/** Asks `ask` of a client whose index is as its tables are now; null when the tables keep changing. */
export async function current<T>(id: number, ask: () => Promise<Answer<T>>): Promise<T | null> {
  for (let i = 0; i < TRIES; i++) {
    await ensureIndexed([id]);
    const a = await ask();
    if (a.found && isCurrent(a.indexed)) return a.found;
  }
  return null;
}

type Read<T> = { of: string; found: T | null; problem: string | null };

/** Reads `ask` anew whenever `of` or `again` changes; an answer of an earlier ask is dropped. */
export function useRead<T>(of: string, ask: () => Promise<T | null>, again: number): Read<T> & { reading: boolean } {
  const [read, setRead] = useState<Read<T>>({ of: "", found: null, problem: null });
  const key = `${of}#${again}`;
  useEffect(() => {
    let live = true;
    ask().then(
      (found) => live && setRead({ of: key, found, problem: found ? null : CHANGING }),
      (e: unknown) => live && setRead({ of: key, found: null, problem: errorMessage(e) }),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `ask` is new each render: `key` says what it asks
  }, [key]);
  return read.of === key ? { ...read, reading: false } : { of: key, found: null, problem: null, reading: true };
}
