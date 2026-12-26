// Whether this studio has seen its first edit (home/firstEdit.ts `isFirst`): one word in the window's own storage,
// beside the studio's other small choices (the rail's width, a form's own fields). Home's first card reads it, and
// the guided edit and Home set it. It says nothing of what was edited.
import { create } from "zustand";
import { useApp } from "../../stores/app";

const DONE_KEPT = "data-studio:first-edit";
const read = (): boolean => {
  try {
    return localStorage.getItem(DONE_KEPT) === "done";
  } catch {
    return true; // nowhere to keep it: the card would come back for ever
  }
};
export const useFirstEdit = create<{ done: boolean }>(() => ({ done: read() }));
export function firstEditDone(): void {
  if (useFirstEdit.getState().done) return;
  try {
    localStorage.setItem(DONE_KEPT, "done");
  } catch {
    // kept for this run only
  }
  useFirstEdit.setState({ done: true });
}

// An edit made anywhere counts, also one saved before Home is looked at again: a table that holds unsaved work ends
// the first state for good. Watched only until then.
if (!useFirstEdit.getState().done) {
  const stop = useApp.subscribe((s, was) => {
    if (s.tables === was.tables || !Object.values(s.tables).some((t) => t.state.dirty)) return;
    firstEditDone();
    stop();
  });
}
