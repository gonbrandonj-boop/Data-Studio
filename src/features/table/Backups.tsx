// "Backups…" of a table opened from a file: what each save kept of the file, each to put back. What the file holds
// now is kept first, and the table is opened again from the file.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Undo2 } from "lucide-react";
import { api, errorMessage, isCommandError, type TableInfo } from "../../lib/api";
import { choicesKey, heldChoices } from "../../lib/drafts";
import { baseName, formatBytes } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { runningChange } from "./pending";

/** table_backups.rs `Backup`. */
interface Backup {
  path: string;
  of: string;
  time: number | null;
  size: number;
  same: boolean;
}

export default function Backups({ info, onClose }: { info: TableInfo; onClose: () => void }) {
  const { tableId } = info;
  const asking = useApp((s) => s.confirm !== null);
  const [list, setList] = useState<Backup[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    invoke<Backup[]>("table_backups", { tableId }).then((l) => live && setList(l), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId]);

  const askEdits = (b: Backup) =>
    useApp.getState().askConfirm({
      title: "Drop the edits that are not saved?",
      text: `${info.title} has edits that are not saved. Putting ${baseName(b.path)} back drops them. To keep them, save the table or a copy of it first.`,
      yes: "Drop them and put back",
      onYes: () => void putBack(b, true),
    });

  const putBack = async (b: Backup, discard = false) => {
    setBusy(true);
    setProblem(null);
    try {
      await runningChange(tableId)?.catch(() => undefined);
      const s = useApp.getState();
      // A map's portal choices that wait are known here only.
      if (!discard && heldChoices([tableId], s.pending).length) return askEdits(b);
      const done = await invoke<{ file: string; kept: string; pageNotKept: string | null }>("table_put_back", { tableId, backup: b.path, discard });
      const open = useApp.getState().tables[tableId];
      if (open) s.setTableState(tableId, { ...open.state, dirty: false });
      s.setPending(choicesKey(tableId), null);
      s.closeTab(`table:${tableId}`, true); // this window goes with it: what comes after is a toast
      s.toast(done.pageNotKept ? "warn" : "ok", `${b.of} is put back. What it held is kept in ${done.kept}${done.pageNotKept ? `. ${done.pageNotKept}` : ""}`);
      void s.openTable(0, 0, undefined, done.file, undefined, undefined, `${b.of} is put back, but did not open: `);
    } catch (e) {
      if (isCommandError(e) && e.code === "unsaved") return askEdits(b);
      setProblem(errorMessage(e));
      // It may have edits to save now (table_backups.rs `close`).
      void api.tableInfo(tableId).then((t) => useApp.getState().setTableState(tableId, t.state), () => undefined);
    } finally {
      setBusy(false);
    }
  };

  if (asking) return null; // the question has the screen and the keys; the list comes back after it
  const files = new Set(list?.map((b) => b.of)).size;
  return (
    <Modal title="Backups" width={820} onClose={onClose} footer={<Button tone="ghost" onClick={onClose}>Close</Button>}>
      <div className="flex flex-col gap-3">
        <p className="text-sm text-text-1">
          What {info.title} held before the studio saved over it, newest first. Put back keeps what the file holds now first, then opens it again.
          {files > 1 && " This table is two files, and each is put back by itself."}
        </p>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!list && !problem && <p role="status" className="text-sm text-text-1">Reading…</p>}
        {list?.length === 0 && <p className="text-sm text-text-1">There are none yet: the first save makes one.</p>}
        {list && list.length > 0 && (
          <ul className="divide-y divide-line rounded-sm border border-line">
            {list.map((b) => (
              <li key={b.path} className="flex items-center gap-3 px-3 py-2 text-sm">
                <span className="min-w-0 flex-1 font-mono text-xs break-all text-text-0" data-selectable>{b.path}</span>
                <span className="shrink-0 text-xs text-text-1 tabular">{b.time !== null && new Date(b.time).toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "medium" })}</span>
                <span className="w-20 shrink-0 text-right font-mono text-xs text-text-1">{formatBytes(b.size)}</span>
                {b.same ? <span className="w-28 shrink-0 text-right text-xs text-text-2">As the file is now</span> : <Button icon={Undo2} disabled={busy} className="w-28 shrink-0" aria-label={`Put back ${b.path}`} onClick={() => void putBack(b)}>Put back</Button>}
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}
