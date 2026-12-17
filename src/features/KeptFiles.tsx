// "Kept files…" of an extracted folder open in the client view: what its saves took out, each put back as a change that
// waits for Save.
import { useEffect, useState } from "react";
import { Undo2 } from "lucide-react";
import { errorMessage, type KeptFile } from "../lib/api";
import { keptAt } from "../lib/folderText";
import { baseName, formatBytes } from "../lib/format";
import { useApp } from "../stores/app";
import { Badge, Button, TextInput } from "../components/ui/primitives";
import { Modal } from "../components/Modal";
import { legacyApi } from "../lib/legacy/openApi";
import { keepChanges } from "../lib/legacy/editApi";

export default function KeptFiles({ onClose, archiveId }: { onClose: () => void; archiveId: number }) {
  const asking = useApp((s) => s.confirm !== null);
  // An extracted folder's view: read again after each of its saves, which pin it anew.
  const seen = useApp((s) => s.archives[archiveId]?.client?.indexSha256);
  const [list, setList] = useState<Awaited<ReturnType<typeof legacyApi.kept>> | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [find, setFind] = useState("");
  useEffect(() => {
    let live = true;
    const read = () => legacyApi.kept(archiveId, find).then((l) => live && setList(l), (e: unknown) => live && setProblem(errorMessage(e)));
    const timer = window.setTimeout(() => void read(), find ? 250 : 0);
    return () => ((live = false), window.clearTimeout(timer));
  }, [seen, find, archiveId]);

  const putBack = async (file: KeptFile) => {
    setBusy(true);
    setProblem(null);
    try {
      keepChanges(await legacyApi.putBack(archiveId, seen ?? "", file));
      useApp.getState().toast("ok", `${baseName(file.name)} is back in the change list: Save writes it into the folder.`);
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  if (asking) return null; // the question has the screen and the keys; the list comes back after it
  return (
    <Modal title="Kept files" width={820} onClose={onClose} footer={<Button tone="ghost" onClick={onClose}>Close</Button>}>
      <div className="flex flex-col gap-3">
        <p className="text-sm text-text-1">
          Files that were replaced in your folder or deleted from it, newest first. The studio never removes them from here.
          {" "}Put back adds the file to the change list; Save writes it into the folder.
          {list && <> They are in <span className="font-mono text-xs break-all" data-selectable>{list.project}</span>, under backup and deleted.</>}
        </p>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!list && !problem && <p role="status" className="text-sm text-text-1">Reading…</p>}
        <TextInput type="search" value={find} placeholder="Find a file by name" aria-label="Find a kept file by name" onChange={(e) => setFind(e.target.value)} />
        {list?.files.length === 0 && <p className="text-sm text-text-1">{find ? "No kept file has that in its name." : "Nothing was replaced or deleted yet."}</p>}
        {list && list.files.length > 0 && (
          <ul className="divide-y divide-line rounded-sm border border-line">
            {list.files.map((f) => {
              const at = keptAt(f.time);
              return (
                <li key={`${f.kind}\n${f.time}\n${f.name}`} className="flex items-center gap-3 px-3 py-2 text-sm">
                  <span className="w-20 shrink-0">{f.kind === "deleted" ? <Badge tone="err">Deleted</Badge> : <Badge tone="info">Replaced</Badge>}</span>
                  <span className="min-w-0 flex-1 font-mono text-xs break-all text-text-0" data-selectable>{f.name}</span>
                  <span className="shrink-0 text-xs text-text-1 tabular" title={f.time}>{at === null ? f.time : new Date(at).toLocaleString("en-GB", { dateStyle: "medium", timeStyle: "medium" })}</span>
                  <span className="w-20 shrink-0 text-right font-mono text-xs text-text-1">{formatBytes(f.size)}</span>
                  <Button icon={Undo2} disabled={busy} aria-label={`Put back ${f.name}`} onClick={() => void putBack(f)}>Put back</Button>
                </li>
              );
            })}
          </ul>
        )}
        {list && list.total > list.files.length && (
          <p className="text-xs text-text-1">The newest {list.files.length.toLocaleString("en-US")} of {list.total.toLocaleString("en-US")} are shown. Type a part of a name above to find the others.</p>
        )}
      </div>
    </Modal>
  );
}
