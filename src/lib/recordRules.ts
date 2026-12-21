// Where a record of a kind is, and how a table is asked to show it. Pure: openRecord.ts opens it.
import type { GridView, LabelTarget, RowView, Step } from "./api.ts";
import { keyOf } from "./rowKey.ts";

/** Quick edit's table (lib/legacy/quick.ts, by its label there) whose rows each kind of record is. A kind not here is
 *  not gone to: its rows are a table's own files and actions, or no table lists them by that number. */
export const TABLE_NAMED: Partial<Record<LabelTarget, string>> = {
  item: "Items", monster: "Monsters", playerSkill: "Skills", npcSkill: "NPC skills", set: "Item sets", npc: "NPCs and quests", quest: "NPCs and quests",
};

/** The request that shows `row` of the table's list `list`, from the table's own read of it (`head`): by the row's key
 *  where the list has a key column, else by its place. Null when the key cannot be asked for as a filter.
 *  (`TableFocus` of stores/app.ts, which is not pure.) */
export function focusOn(list: string, head: GridView, row: RowView): { path: Step[]; key: number | string; row: number } | null {
  const id = head.identity;
  if (!id || !("field" in id)) return { path: [list], key: row.index, row: row.index };
  const key = keyOf(head, row);
  return key && { path: [list], key: key.key, row: row.index };
}
