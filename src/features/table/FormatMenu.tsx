// The open table's Format menu, as shStudio's Tools > Format. Its formats are the
// backend's (`table_format_menu`): the table's own ticked, one it cannot take greyed with the reason, one of other files
// made by Save a copy, which opens on it. A format chosen here changes the table in memory, nothing written: what it
// cannot hold is asked about first (Cancel changes nothing), and one Undo changes it back.
import { useState } from "react";
import { api, type TableInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import FormatControl from "../../components/FormatControl";
import { valueBeingEdited } from "./autoSave";
import { forget, formatApi, type FormatSwitched } from "./formatApi";
import { clientWarned, keptEnvelope, switchedText, TABLE_WORDS } from "./formatWords";
import { runningChange } from "./pending";
import SaveCopyDialog from "./SaveCopyDialog";
import type { Run } from "./useChange";


/** `button`: the selector of the button it hangs from. */
export default function FormatMenu({ info, button, run, onClose }: { info: TableInfo; button: string; run: Run; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  // The format Save a copy is open on.
  const [copy, setCopy] = useState<string | null>(null);

  const load = async () => {
    const menu = await formatApi.menu(info.tableId);
    return { items: menu.items, note: keptEnvelope(menu.sealed) };
  };

  const change = async (id: string, accept: FormatSwitched | null, label: string): Promise<FormatSwitched | null> => {
    if (!accept) {
      // The value typed just before the click is in the table that changes.
      await runningChange(info.tableId)?.catch(() => undefined);
      return formatApi.switchTo(info.tableId, id, true, null);
    }
    forget(info.tableId);
    let said: FormatSwitched | null = null;
    const ok = await run(async () => {
      // Taken only while it is the table the list was read from.
      said = await formatApi.switchTo(info.tableId, id, false, accept.revision);
      return said.state ?? undefined;
    });
    const done = said as FormatSwitched | null;
    if (!ok || !done) return null;
    toast("ok", switchedText(label, done.lost.length, done.filled.length));
    if (done.warning) toast("warn", clientWarned(done.warning));
    // The format the header shows is the table's new one.
    void api.tableInfo(info.tableId).then(useApp.getState().setTableInfo, () => undefined);
    return done;
  };

  const saveCopy = (id: string) => {
    // A refused value is back in its cell by now: the Escape that closes the dialog over it would drop it.
    if (valueBeingEdited(useApp.getState().pending)) return toast("warn", "A value is being edited: Enter keeps it, Escape drops it; then save the copy");
    setCopy(id);
  };

  if (copy) return <SaveCopyDialog info={info} start={copy} onClose={onClose} />;
  return <FormatControl key={info.tableId} button={button} words={TABLE_WORDS} load={load} change={change} copy={saveCopy} onClose={onClose} />;
}
