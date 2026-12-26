// Review all: the window over every open document with unsaved work (ReviewAllLayer), and the documents it hands to
// Save all when the user saves only the ticked ones.
import { create } from "zustand";

export const useReviewAllAsk = create<{ open: boolean; only: string[] | null }>(() => ({ open: false, only: null }));

export const askReviewAll = (): void => useReviewAllAsk.setState({ open: true });

/** The documents the next Save all is of, taken once; null: all of them. */
export function takeOnly(): string[] | null {
  const { only } = useReviewAllAsk.getState();
  if (only) useReviewAllAsk.setState({ only: null });
  return only;
}
