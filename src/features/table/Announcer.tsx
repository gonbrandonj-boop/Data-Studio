// A polite live region for screen readers. `useAnnounce()` returns a function that sets its text; mount <Announcer />
// once (App). Same-tick messages are joined and repeats re-announce (see announceQueue.ts).

import { useSyncExternalStore } from "react";
import { createAnnouncer } from "./announceQueue";

let text = "";
const listeners = new Set<() => void>();
const announce = createAnnouncer(
  (t) => {
    text = t;
    listeners.forEach((l) => l());
  },
  (fn, ms) => void setTimeout(fn, ms),
);

export function useAnnounce(): (text: string) => void {
  return announce;
}

export function Announcer() {
  const message = useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => void listeners.delete(l);
    },
    () => text,
  );
  return (
    <div role="status" aria-live="polite" aria-atomic="true" data-testid="announcer" className="sr-only">
      {message}
    </div>
  );
}
