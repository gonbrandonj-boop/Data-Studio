// The question before an edited effect is saved: everything that plays it, which the save changes too.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "../../components/ui/primitives";
import { errorMessage } from "../../lib/api";
import { FooterNote, Modal } from "../../components/Modal";

/** `EffectUsers`, checks/effect_users.rs. */
interface Users {
  tables: { title: string; rows: string[]; found: number }[];
  notes: string[];
}

/** `onSave`: gives why it was not saved, or null. */
export function SaveEffect({ archiveId, entry, title, onSave, onClose }: { archiveId: number; entry: number; title: string; onSave: () => Promise<string | null>; onClose: () => void }) {
  const [users, setUsers] = useState<Users | null>(null);
  const [unread, setUnread] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    invoke<Users>("effect_users", { archiveId, entry }).then(
      (u) => live && setUsers(u),
      (e: unknown) => live && setUnread(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, entry]);
  // A value changed while it is saved would be lost with the draft.
  const close = () => void (busy || onClose());
  const save = async () => {
    setBusy(true);
    setProblem(null);
    const why = await onSave();
    setBusy(false);
    if (why === null) onClose();
    else setProblem(why);
  };
  const found = users?.tables.reduce((n, t) => n + t.found, 0) ?? 0;
  return (
    <Modal
      title="Save the effect"
      width={640}
      onClose={close}
      footer={
        <>
          {problem && (
            <FooterNote alert tone="text-err">
              {problem}
            </FooterNote>
          )}
          <Button tone="ghost" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button tone="primary" autoFocus disabled={busy} onClick={() => void save()}>
            Change it everywhere
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm text-text-1">
        <p>
          <span className="font-mono text-xs break-all text-text-0">{title}</span> is one file: everything that plays it shows the change.
        </p>
        <h3 className="text-xs font-semibold text-text-0">Used by{users ? ` (${found})` : ""}</h3>
        {!users && !unread && <p role="status">Looking for what plays it. You can save without waiting.</p>}
        {unread && (
          <p role="alert" className="text-err">
            What uses it could not be looked up: {unread}
          </p>
        )}
        {users && !found && <p>Nothing that was looked at names it.</p>}
        {users?.tables.map((t) => (
          <section key={t.title}>
            <h4 className="font-mono text-xs break-all text-text-0">{t.title}</h4>
            <ul className="ml-3 text-xs text-text-1" data-selectable>
              {t.rows.map((r, i) => (
                <li key={i}>{r}</li>
              ))}
              {t.found > t.rows.length && <li className="text-text-2">and {t.found - t.rows.length} more</li>}
            </ul>
          </section>
        ))}
        {users?.notes.map((n, i) => (
          <p key={i} className="text-xs text-text-2">
            {n}
          </p>
        ))}
      </div>
    </Modal>
  );
}
