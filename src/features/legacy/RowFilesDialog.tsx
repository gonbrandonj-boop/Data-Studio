// A row of an old client's .MLT, .ITM or .MON gets its meshes, textures and clips renamed with it: the
// files and the list's names as one change of the client's change list, which one Undo takes back. A file another row or set
// still names is renamed only after the dialog says which and the user says yes.

import { useEffect, useState, type FormEvent } from "react";
import { api, errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { mlxApi, type RowFiles } from "../../lib/legacy/mlxApi";
import type { Run } from "../table/useChange";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { seenOf } from "./OwnFormat";
import { NOT_LOOKED_AT } from "./mlxRules";
import { renameOf, rowFileLines } from "./rowFiles";

export default function RowFilesDialog({ tableId, archiveId, row, run, onClose }: { tableId: number; archiveId: number; row: number; run: Run; onClose: () => void }) {
  const [files, setFiles] = useState<RowFiles | null>(null);
  const [names, setNames] = useState<string[]>([]);
  const [asked, setAsked] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const toast = useApp((s) => s.toast);

  useEffect(() => {
    mlxApi.rowFiles(tableId, row).then(
      (f) => (setFiles(f), setNames(f.files.map((x) => x.named.name))),
      (e: unknown) => setError(errorMessage(e)),
    );
  }, [tableId, row]);

  const rename = async (confirm: boolean) => {
    const seen = seenOf(archiveId);
    if (!files || seen === null) return;
    let question: string | null = null;
    let refused: string | null = null;
    const done = await run(async () => {
      const r = await mlxApi.renameRowFiles(tableId, row, seen, renameOf(files, names), confirm).catch((e: unknown) => void (refused = errorMessage(e)));
      if (!r) return;
      if (r.asked) return void (question = r.asked);
      // The other tabs on the list are told, as for any Replace; the table (no asset tab) shows the new names already.
      if (r.changes) keepChanges(r.changes);
      return (await api.tableInfo(tableId)).state;
    });
    setError(refused); // beside the buttons, not as a message behind the window
    if (refused) setAsked(null);
    else if (question) setAsked(question);
    else if (done) (toast("ok", "Renamed in the client's change list, with the list's names. One Undo in this table takes it all back; once the table is closed, one Undo in the change list does."), onClose());
  };
  const submit = (e: FormEvent) => (e.preventDefault(), void rename(false));

  const footer = (
    <>
      {error ? (
        <FooterNote alert tone="text-err">{error}</FooterNote>
      ) : asked ? (
        <FooterNote alert tone="text-text-0">{asked}</FooterNote>
      ) : null}
      <Button onClick={onClose}>Cancel</Button>
      {asked ? (
        <Button tone="primary" onClick={() => void rename(true)}>
          Rename anyway
        </Button>
      ) : (
        <Button tone="primary" type="submit" form="row-files" disabled={!files || renameOf(files, names).length === 0}>
          Rename
        </Button>
      )}
    </>
  );
  return (
    <Modal title={`Rename row ${row}'s files`} onClose={onClose} footer={footer}>
      <form id="row-files" className="text-sm text-text-1" onSubmit={submit}>
        {files?.files.length === 0 && <p className="text-xs text-text-2">The row names no file.</p>}
        {files?.files.map((f, i) => (
          <div key={f.named.path} className="mb-3">
            <label className="flex items-center gap-2">
              <span className="w-28 shrink-0 text-xs text-text-2">{f.named.what}</span>
              <TextInput aria-label={f.named.what} value={names[i] ?? ""} disabled={!f.held} onChange={(e) => (setAsked(null), setError(null), setNames(names.map((n, at) => (at === i ? e.target.value : n))))} />
            </label>
            <ul className="mt-1 pl-[7.5rem] text-xs text-text-2">
              {rowFileLines(f).map((l) => (
                <li key={l}>{l}</li>
              ))}
            </ul>
          </div>
        ))}
        {files && files.files.length > 0 && <p className="mb-3 text-xs text-text-2">{NOT_LOOKED_AT}</p>}
      </form>
    </Modal>
  );
}
