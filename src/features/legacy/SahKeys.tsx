// The key files an encrypted old client's data.sah opens with: some servers encrypt the whole index with AES and a key
// of their own. Kept on this PC for every client (preferences.json holds only the paths, and each key's stated
// layout). The sidebar's Keys opens it in a small dialog without a project; Settings shows it too.
import { useEffect, useState } from "react";
import { api, errorMessage, type SahKeyEntry, type SahLayout } from "../../lib/api";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { SahLayoutForm } from "./SahLayoutForm";
import { layoutWords } from "./sahLayout";
import { SahRecipes } from "./SahRecipes";
import { SahProfiles } from "./SahProfiles";
import { SpkKey } from "./SpkKey";

/** The list, with Add, Layout and Remove; each change is saved at once, and a file that is not a key, or a layout
 * that cannot be, is refused. */
export function SahKeys() {
  const [keys, setKeys] = useState<SahKeyEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    api.prefsGet().then(
      (p) => live && setKeys(p.sahKeys ?? []),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, []);
  const save = async (next: SahKeyEntry[]) => {
    setBusy(true);
    setError(null);
    try {
      setKeys((await api.prefsSetSahKeys(next)).sahKeys ?? []);
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const add = async () => {
    const path = await api.pickFile("Choose a server's data.sah key file");
    if (path && keys) await save([...keys, { path }]);
  };
  const setLayout = async (path: string, layout: SahLayout | null) => {
    if (!keys) return;
    if (await save(keys.map((k) => (k.path === path ? { path, layout } : k)))) setEditing(null);
  };
  return (
    <>
      <div className="mb-3 flex flex-col gap-2">
        <h3 className="text-base font-semibold tracking-tight">Key files</h3>
        <p className="text-sm text-text-1">
          Add the key for an encrypted <code>data.sah</code>. The studio keeps the file path and layout on this PC for all clients.
          Saving preserves the original encryption.
        </p>
        <details className="rounded-sm border border-line bg-bg-1 px-3 py-2 text-xs text-text-2">
          <summary className="cursor-pointer font-medium text-text-1">Supported formats and layouts</summary>
          <p className="mt-2 leading-relaxed">
            Use hex digits, 0x bytes or base64. A file can contain a 16, 24 or 32 byte AES key, followed by a 16 byte IV if the server uses a fixed one,
            or a secret used to derive the key. If automatic detection fails, choose Layout next to the file.
          </p>
        </details>
      </div>
      {keys?.length === 0 && <p className="text-xs text-text-2">No keys yet.</p>}
      {keys?.map((k) => (
        <div key={k.path} className="border-b border-line py-1">
          <div className="flex items-center gap-2">
            <span className="min-w-0 flex-1 truncate font-mono text-xs text-text-0" title={k.path} data-selectable>
              {k.path}
            </span>
            <Button tone="ghost" disabled={busy} onClick={() => setEditing(editing === k.path ? null : k.path)}>
              Layout…
            </Button>
            <Button tone="ghost" disabled={busy} onClick={() => void save(keys.filter((x) => x.path !== k.path))}>
              Remove
            </Button>
          </div>
          <p className="flex items-center gap-2 text-2xs text-text-3">
            <span className="min-w-0 flex-1 truncate" title={k.layout ? layoutWords(k.layout) : undefined}>
              {k.layout ? `Layout: ${layoutWords(k.layout)}` : "Layout: found by itself"}
            </span>
            {k.layout && (
              <button type="button" className="text-gold hover:underline" disabled={busy} onClick={() => void setLayout(k.path, null)}>
                Find it by itself
              </button>
            )}
          </p>
          {editing === k.path && (
            <SahLayoutForm initial={k.layout ?? null} busy={busy} onSave={(l) => void setLayout(k.path, l)} onCancel={() => setEditing(null)} />
          )}
        </div>
      ))}
      <div className="pt-2">
        <Button tone="primary" disabled={busy || keys === null} onClick={() => void add()}>
          Add a key file…
        </Button>
      </div>
      {error && (
        <p className="mt-2 text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
      <SpkKey />
    </>
  );
}

export default function SahKeysDialog({ onClose }: { onClose: () => void }) {
  return (
    <Modal title="Keys" width={680} onClose={onClose}>
      <SahKeys />
      <SahRecipes />
      <SahProfiles />
    </Modal>
  );
}
