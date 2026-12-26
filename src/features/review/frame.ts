// How Review changes is shown: as a pane beside the table, which stays in sight and takes edits meanwhile, or as a
// window over it. The choice is the person's and is kept between runs.
import { create } from "zustand";

export type ReviewAs = "pane" | "window";

const KEY = "studio.review";

/** What was kept, or the pane: a kept text that is neither is not taken on its word. */
export const reviewAsOf = (kept: string | null): ReviewAs => (kept === "window" ? "window" : "pane");

function kept(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null; // storage switched off: the pane
  }
}

/** Whether Review of a table is on screen: beside the tab it was asked from, or beside a tab of its own table.
 *  Behind any other tab it waits, whole (its choices, its plan, a save that runs), and is back with its tab: a pane
 *  that stayed beside a map or another table would read as that document's. With neither tab left, it shows. */
export function reviewOnScreen(onScreen: readonly (string | null)[], open: readonly string[], askedAt: string | undefined, tableTabs: readonly string[]): boolean {
  const its = [...tableTabs, ...(askedAt !== undefined && open.includes(askedAt) ? [askedAt] : [])];
  return its.length === 0 || onScreen.some((key) => key !== null && its.includes(key));
}

export const useReviewFrame = create<{ as: ReviewAs }>(() => ({ as: reviewAsOf(kept()) }));

export function setReviewAs(as: ReviewAs): void {
  useReviewFrame.setState({ as });
  try {
    localStorage.setItem(KEY, as);
  } catch {
    // not kept: the choice holds until the studio closes
  }
}
