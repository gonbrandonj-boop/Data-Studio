// What asks for the Checkpoints page (CheckpointsLayer): the open tables kept under one name, and put back.
import { create } from "zustand";
import { useReviewAllAsk } from "../reviewAll/ask.ts";

/** `working`: a call of the page runs (keeping, putting back, taking back, removing). Kept here and not in the page:
 *  it outlives a page that was closed meanwhile, so one opened again starts no second call beside it. */
export const useCheckpointsAsk = create<{ open: boolean; working: boolean }>(() => ({ open: false, working: false }));

// The two pages stand in one place, and each gives way to the other: the change centre, however it was asked for
// (its command, the Changes panel), closes this one.
useReviewAllAsk.subscribe((s, was) => void (s.open && !was.open && useCheckpointsAsk.setState({ open: false })));

/** Opens the page. It stands where the change centre stands, which gives way to it. */
export const askCheckpoints = (): void => {
  useReviewAllAsk.setState({ open: false });
  useCheckpointsAsk.setState({ open: true });
};
