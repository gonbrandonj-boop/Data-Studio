// Open a patch and Apply patches ("+patch"): Open shows a patch read only; Apply shows each
// patch chosen first, in number order, then puts every file of them into the client's change list, a Replace of the
// file the client has there or an Add, each copied into the studio's own folder. Nothing is written into the client
// until the list is saved; a refused patch changes nothing. Loads in its own chunk.
import { useEffect, useState } from "react";
import { FileArchive, Plus } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { patchApi, type PatchView } from "../../lib/legacy/patchApi";
import { formatBytes, formatCount } from "../../lib/format";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { OperationNote } from "./OperationUI";
import { applyWhy, inNumberOrder, replacesText } from "./patch";

/** One patch, read only: its files, each marked new or replacing the client's own. */
function PatchFacts({ view }: { view: PatchView }) {
  return (
    <section className="flex flex-col gap-2 rounded-sm border border-line bg-bg-1 p-3 text-xs">
      <p className="flex items-center gap-2 text-text-0">
        <FileArchive size={14} className="shrink-0 text-gold" />
        <span className="font-mono break-all" data-selectable>{view.path}</span>
      </p>
      <p className="text-text-2">
        {formatCount(view.files.length)} files, {formatBytes(view.bytes)}
        {view.deflated ? ", Deflate (an old tool’s)" : ", Stored"}
        {view.indexSha256 !== null && `: ${replacesText(view)}`}
      </p>
      <ul className="max-h-52 divide-y divide-line overflow-auto border-t border-line font-mono text-2xs text-text-1" data-selectable>
        {view.files.map((f) => (
          <li key={f.path} className="flex justify-between gap-3 py-1.5 hover:bg-bg-2">
            <span className="break-all">{f.path}</span>
            <span className="shrink-0 text-text-2">
              {formatBytes(f.size)}
              {f.replaces === true ? <span className="text-gold"> · replaces</span> : f.replaces === false ? " · new" : ""}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** `apply`: choose patches, see each, apply them in number order. Otherwise: the one patch `path` (or one chosen), read
 *  only; with no client (`archiveId` null, a double click), without what it replaces. */
export default function ApplyPatches({ archiveId, apply, path, onClose }: { archiveId: number | null; apply: boolean; path?: string; onClose: () => void }) {
  const [views, setViews] = useState<PatchView[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const read = async (paths: string[]) => {
    if (paths.length === 0) return;
    setProblem(null);
    setBusy(true);
    try {
      const read = await Promise.all(paths.map((p) => patchApi.open(p, archiveId)));
      setViews((now) => inNumberOrder([...now.filter((v) => !read.some((r) => r.path === v.path)), ...read]));
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const choose = async () => {
    if (apply) void read(await api.pickFiles("Apply patches…", ["patch"]));
    else {
      const picked = await api.pickFile("Open a patch…", ["patch"], "Patch");
      if (!picked) return;
      setViews([]);
      void read([picked]);
    }
  };
  useEffect(() => {
    if (path) void read([path]);
    // Read once, for the patch the dialog was opened with.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path]);

  const why = applyWhy(views);
  const seen = views[0]?.indexSha256 ?? null;
  const run = async () => {
    if (why || busy || seen === null || archiveId === null) return;
    setProblem(null);
    setBusy(true);
    try {
      keepChanges(await patchApi.apply(archiveId, seen, views.map((v) => ({ path: v.path, token: v.token }))));
      onClose();
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title={apply ? "Apply patches" : "Open a patch"}
      width={640}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>{apply ? "Cancel" : "Close"}</Button>
          <Button icon={Plus} disabled={busy} onClick={() => void choose()}>
            {apply ? "Choose patches…" : views.length ? "Open another…" : "Open a patch…"}
          </Button>
          {apply && (
            <Button tone="primary" disabled={!!why || busy} title={why ?? undefined} onClick={() => void run()}>
              Apply {views.length > 1 ? `${views.length} patches` : "the patch"}
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-3">
        {apply && (
          <OperationNote icon={FileArchive} title="Review in patch order">
            Patches add or replace files in the change list in number order. Save writes those changes to the client. Patches cannot delete files and leave Version.ini unchanged.
          </OperationNote>
        )}
        {views.length === 0 && !busy && !problem && <p className="rounded-sm border border-dashed border-line-strong bg-bg-1 p-5 text-center text-sm text-text-2">{apply ? "Choose patches to review their files." : "Choose a patch to inspect its contents."}</p>}
        {busy && views.length === 0 && <p className="text-xs text-text-3">Reading…</p>}
        {views.map((v) => (
          <PatchFacts key={v.path} view={v} />
        ))}
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
      </div>
    </Modal>
  );
}
