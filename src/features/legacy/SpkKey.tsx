// The key file a private server's data.spk opens with. An official client's data.spk opens with the keys built into
// the studio; another server's keys are never bundled: the user chooses the file, and preferences.json keeps only its
// path. Shown under the data.sah key files, in the Keys dialog.
import { useEffect, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { Button } from "../../components/ui/primitives";

/** The private server's data.spk key file, with Choose and Remove; a file that is not one is refused, nothing saved. */
export function SpkKey() {
  const [path, setPath] = useState<string | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    api.prefsGet().then(
      (p) => live && setPath(p.spkKey ?? null),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, []);
  const save = async (next: string | null) => {
    setBusy(true);
    setError(null);
    try {
      setPath((await api.prefsSetSpkKey(next)).spkKey ?? null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const choose = async () => {
    const picked = await api.pickFile("Choose the key file of a data.spk");
    if (picked) await save(picked);
  };
  return (
    <div className="mt-4 flex flex-col gap-2 border-t border-line pt-3">
      <h3 className="text-base font-semibold tracking-tight">data.spk key file</h3>
      <p className="text-sm text-text-1">
        An official client's <code>data.spk</code> opens with the keys built into the studio. A private server's, made with other keys,
        opens with its key file: the studio tries it first, then the built-in keys. The file holds four keys, 80 bytes (header 16, index 16,
        content 16, path 32), as hex digits or as raw bytes. Name it with <code>.key</code> at the end, so the studio never copies it into
        a client or a patch. The studio keeps its path on this PC, never the keys.
      </p>
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate font-mono text-xs text-text-0" title={path ?? undefined} data-selectable>
          {path === undefined ? "" : (path ?? "None: the built-in keys only.")}
        </span>
        <Button tone={path ? "ghost" : "primary"} disabled={busy || path === undefined} onClick={() => void choose()}>
          {path ? "Change…" : "Choose a key file…"}
        </Button>
        {path && (
          <Button tone="ghost" disabled={busy} onClick={() => void save(null)}>
            Remove
          </Button>
        )}
      </div>
      {error && (
        <p className="text-2xs text-warn" data-selectable>
          {error}
        </p>
      )}
    </div>
  );
}
