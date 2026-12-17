// The SData tool: one .SData file encrypted or decrypted into a new file beside it,
// `<name>.encrypted.SData` or `<name>.decrypted.SData`. The file itself is never changed, no file is written over, and
// nothing goes into an old client's folder. No project is needed. Loads in its own chunk.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileCheck, Lock, LockOpen } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { Button, PathRow } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { useApp } from "../../stores/app";

type Way = "encrypt" | "decrypt";
/** The new file, and what encrypting it again would not give back of the file it came from (`legacy_sdata`). */
interface Written {
  path: string;
  note: string | null;
}

export default function SDataTool({ onClose }: { onClose: () => void }) {
  const [file, setFile] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<Written | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  // Row 94: closed while it ran, the dialog's words go to a toast; the result is never dropped.
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => void (open.current = false);
  }, []);

  const pick = async () => {
    const picked = await api.pickFile("Choose an SData file to encrypt or decrypt", ["SData"], "SData table");
    if (!picked) return;
    setFile(picked);
    setDone(null);
    setProblem(null);
  };
  const run = async (way: Way) => {
    if (!file || busy) return;
    setBusy(true);
    setDone(null);
    setProblem(null);
    try {
      const written = await invoke<Written>("legacy_sdata", { path: file, way });
      if (open.current) setDone(written);
      else useApp.getState().toast(written.note ? "warn" : "ok", [`Written: ${written.path}`, written.note].filter(Boolean).join(". "), true);
    } catch (e) {
      if (open.current) setProblem(errorMessage(e));
      else useApp.getState().toast("error", errorMessage(e), true);
    } finally {
      setBusy(false);
    }
  };
  const why = file ? undefined : "Choose the file first";

  return (
    <Modal
      title="Encrypt or decrypt an SData"
      width={600}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>
            Close
          </Button>
          <Button icon={LockOpen} disabled={!file || busy} title={why} onClick={() => void run("decrypt")}>
            Decrypt
          </Button>
          <Button icon={Lock} disabled={!file || busy} title={why} onClick={() => void run("encrypt")}>
            Encrypt
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <PathRow
          label="File"
          value={file}
          onPick={() => void pick()}
          hint={<>Any .SData. The result is a new file beside it, “&lt;name&gt;.decrypted.SData” or “&lt;name&gt;.encrypted.SData”: the file itself is never changed, no file is written over, and nothing is written into an old client’s folder.</>}
        />
        {busy && (
          <p className="text-xs text-text-2" aria-live="polite">
            Working…
          </p>
        )}
        {done && (
          <div className="flex flex-col gap-1" aria-live="polite">
            <p className="flex items-start gap-2 text-sm text-ok">
              <FileCheck size={15} className="mt-0.5 shrink-0" />
              <span className="min-w-0 font-mono text-xs break-all text-text-0" data-selectable>
                {done.path}
              </span>
            </p>
            {done.note && <p className="text-xs break-words text-warn">{done.note}</p>}
          </div>
        )}
        {problem && (
          <p role="alert" className="text-sm break-words text-err">
            {problem}
          </p>
        )}
      </div>
    </Modal>
  );
}
