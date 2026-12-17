// An old client's names come from that client's own tables (`map_names.rs`), which take seconds to read: a page shows
// without them at once (`GridView.namesLate`), they are read behind it, and every table then reads its rows again.
import { api, isCommandError } from "../../lib/api";
import { useApp } from "../../stores/app";

const reading = new Map<number, Promise<boolean>>();
const readAgain = () => useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));

/** What each open table said of names that could not be read. */
const told = new Map<number, string | undefined>();

/** Says once for the table `tableId` why names beside its ids could not be read (`GridView.namesFailed`). */
export function tellNames(tableId: number, why: string | undefined): void {
  if (told.get(tableId) === why) return;
  told.set(tableId, why);
  if (why) useApp.getState().toast("warn", why, true);
}

/** Whether `e` refuses an act on rows found by names that changed since (`GridView.names`): every table then reads its
 *  rows again, for the user to look at them. */
export function namesChanged(e: unknown): boolean {
  const is = isCommandError(e) && e.code === "names_changed";
  if (is) readAgain();
  return is;
}

/** Reads the names the table `tableId` showed without, then has every open table ask for its rows again; false when the
 *  table is gone. Asked again meanwhile, it is the same reading. */
export function readNames(tableId: number): Promise<boolean> {
  const now = reading.get(tableId);
  if (now) return now;
  const read = api.tableReadNames(tableId).then(
    () => {
      reading.delete(tableId); // before the pages are asked again: they may be late once more
      readAgain();
      return true;
    },
    () => (reading.delete(tableId), false), // the table was closed: nothing to name
  );
  reading.set(tableId, read);
  return read;
}
