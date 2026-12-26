// The tab that was in front before Home, this run: what "Continue working" goes back to.
import { useApp } from "../../stores/app";

let last: string | null = null;
useApp.subscribe((s) => {
  if (s.activeTab !== "dashboard") last = s.activeTab;
});

/** Its key; null before any document was in front. A closed tab's key names nothing any more: the caller looks it up. */
export const lastDocument = (): string | null => last;
