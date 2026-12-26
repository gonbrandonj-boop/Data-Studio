// What asks for the repair of an open old client's references (RepairLayer): the records that are named and are not
// there, or one record whose references are to name another.
import { create } from "zustand";
import type { Seen } from "../../lib/legacy/graph";

export interface RepairAsk {
  archiveId: number;
  /** The record to move; absent: the records that are not there are listed to choose from. */
  from?: Seen;
}

export const useRepairAsk = create<{ asked: RepairAsk | null }>(() => ({ asked: null }));

export const askRepair = (asked: RepairAsk): void => useRepairAsk.setState({ asked });
