// The table whose Review changes is open (ReviewChanges.tsx), asked for by Quick edit, the table's header and the drawer.
import { create } from "zustand";

/** `back`: what was open before it, opened again when it closes (Quick edit, at its record). */
/** `saving`: the table whose review is saving now. Its Review stays until the save has answered, so the answer is
 *  shown where it was asked for and no second save of it is started beside the first. */
/** `at`: the tab that was in front when it was asked for. Review is on screen beside that tab and beside its own
 *  table's; behind any other it waits, whole (frame.ts `reviewOnScreen`). */
export const useReviewAsk = create<{ tableId: number | null; back?: () => void; at?: string; saving: number | null; refused: number }>(() => ({ tableId: null, saving: null, refused: 0 }));
/** False: another table's review is saving, and stays (`refused` counts it, for whoever says so). */
export function askReview(tableId: number, back?: () => void, at?: string): boolean {
  const { saving, refused } = useReviewAsk.getState();
  if (saving !== null && saving !== tableId) {
    useReviewAsk.setState({ refused: refused + 1 });
    return false;
  }
  useReviewAsk.setState({ tableId, back, at });
  return true;
}
/** `on`: closed to go on elsewhere, so what was open before it stays closed. */
export function closeReview(on = false): void {
  const { back } = useReviewAsk.getState();
  useReviewAsk.setState({ tableId: null, back: undefined, at: undefined });
  if (!on) back?.();
}
