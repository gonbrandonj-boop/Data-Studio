// Goes to the record a value of a row names (the drawer's References tab). Rust says what the value names, read from the
// row as it is now, and where that row is: this table first (a quest's NPC, an item's material), else the client's
// table of such records (lib/openRecord.ts). Nothing is written.
import { api, errorMessage, type Step } from "../../lib/api";
import { openRecord, showNamed, type Named } from "../../lib/openRecord";
import { TABLE_NAMED } from "../../lib/recordRules";
import { useApp } from "../../stores/app";
import type { RefOut } from "./rules";

/** `row`: the path of the row `ref` was read from. Says in a toast why nothing was shown. */
export async function followRef(tableId: number, row: Step[], ref: RefOut): Promise<void> {
  const { toast } = useApp.getState();
  const what = ref.label ? `${ref.value} (${ref.label})` : ref.value;
  try {
    const named = await api.tableRefTarget(tableId, row, ref.key);
    if (!named) return void toast("info", `${ref.name} is empty: it names no record`);
    await goNamed(tableId, named, ref.name, what);
  } catch (e) {
    toast("error", errorMessage(e));
  }
}

/** Shows the record `named`: its row in this table when the table has it, else in the client's table of such records.
 *  `name`: the value that names it, and `what`: the record in words, for the message when it is not shown. */
export async function goNamed(tableId: number, named: Named, name: string, what: string): Promise<void> {
  const { toast } = useApp.getState();
  if (await showNamed(tableId, named)) return;
  const label = TABLE_NAMED[named.target];
  const s = useApp.getState();
  const info = s.tables[tableId];
  if (!label) return void toast("info", `No table lists what ${name} names by this number`);
  if (!info || !s.archives[info.archiveId]?.client) return void toast("info", `${what} is in the ${label} table of this file's client. Open the client, then the table from there, to go to it from here`);
  await openRecord(info.archiveId, named, what);
}
