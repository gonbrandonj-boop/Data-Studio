// The question about NPC numbers (NpcNumbers.tsx, loaded when there is one): what asks it, and what it is about.
import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { isCommandError, type TableState } from "../../lib/api";
import { npcAskOf, type NpcAsk, type NpcPlan } from "../../lib/npcNumbers";

/** `done`: what is told once the answer is carried out. */
export const useNpcAsk = create<{ ask: NpcAsk | null; done?: () => void }>(() => ({ ask: null }));
export const askNpc = (ask: NpcAsk | null) => useNpcAsk.setState({ ask, done: undefined });

/** An edit refused for the NPC numbers that has an answer: asks it instead. Whether it did. */
export function askInstead(e: unknown, tableId: number): boolean {
  const ask = isCommandError(e) ? npcAskOf(tableId, e) : null;
  if (ask) askNpc(ask);
  return ask !== null;
}

/** A delete that would leave a gap in a type's numbers: asks instead. Any other error is thrown on. */
export function askAboutGap(e: unknown, tableId: number, rows: number[]): void {
  if (!isCommandError(e) || e.code !== "npc_gap") throw e;
  askNpc({ tableId, about: "delete", rows });
}

/** NPCs that an edit gave other numbers: asks whether what points at the old ones follows, when something does. */
export async function askWhatFollows(tableId: number, state: TableState): Promise<void> {
  const moves = state.npcMoved;
  if (!moves?.length) return;
  const plan = await invoke<NpcPlan>("npc_numbers_plan", { ask: { tableId, change: { op: "moved", moves } } });
  if (plan.places.length > 0) askNpc({ tableId, about: "moved", moves });
}
