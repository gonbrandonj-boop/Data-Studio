// The table whose Review changes is open (ReviewChanges.tsx), asked for by Quick edit, the table's header and the drawer.
import { create } from "zustand";

/** `back`: what was open before it, opened again when it closes (Quick edit, at its record). */
export const useReviewAsk = create<{ tableId: number | null; back?: () => void }>(() => ({ tableId: null }));
export const askReview = (tableId: number, back?: () => void): void => useReviewAsk.setState({ tableId, back });
/** `on`: closed to go on elsewhere, so what was open before it stays closed. */
export function closeReview(on = false): void {
  const { back } = useReviewAsk.getState();
  useReviewAsk.setState({ tableId: null, back: undefined });
  if (!on) back?.();
}
