// "Save a changed copy" of an open data.spk (Rust `legacy/spk_copy.rs`). The data.spk itself is never written: the
// user chooses the folder that holds its files with their changes (an extraction they edited), the studio compares
// the two and shows what differs, and a save writes a new data.spk elsewhere with those files in it. Its own chunk.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { FolderOpen, Save, TriangleAlert } from "lucide-react";
import { api, errorMessage, type ArchiveView } from "../../lib/api";
import { formatBytes, formatCount } from "../../lib/format";
import { COPY_NAME, UNTRIED, blocked, fileWords, largeOf, largeWords, summary, type Comparing, type SpkFile, type SpkReview } from "../../lib/legacy/spkCopy";
import { samePath, useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Banner } from "../../components/ui/Banner";
import { Modal } from "../../components/Modal";

export default function SpkCopy({ archive, onClose }: { archive: ArchiveView; onClose: () => void }) {
  const [review, setReview] = useState<SpkReview | null>(null);
  const [comparing, setComparing] = useState<{ folder: string; done: number; total: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [addNew, setAddNew] = useState(false);
  const [wholeOk, setWholeOk] = useState(false);
  const [dest, setDest] = useState<string | null>(null);
  const [jobId, setJobId] = useState<number | null>(null);
  const job = useApp((s) => (jobId === null ? undefined : s.jobs[jobId]));
  const box = useRef<HTMLDivElement>(null);
  const id = archive.id;

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    box.current?.focus();
    return () => opener?.focus();
  }, []);
  // How far a comparison is; one that still runs when the dialog closes is stopped.
  useEffect(() => {
    const stop = listen<Comparing>("spk-compare-progress", (e) => {
      if (e.payload.archiveId === id) setComparing((c) => c && { ...c, done: e.payload.done, total: e.payload.total });
    });
    return () => {
      void stop.then((off) => off());
      void invoke("legacy_spk_compare_cancel", { id });
    };
  }, [id]);

  const compare = async (folder: string) => {
    setError(null);
    setReview(null);
    setJobId(null);
    setWholeOk(false);
    setComparing({ folder, done: 0, total: 0 });
    try {
      const found = await invoke<SpkReview | null>("legacy_spk_compare", { id, folder });
      if (found) setReview(found);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setComparing(null);
    }
  };
  const chooseFolder = async () => {
    const picked = await api.pickFolder("Choose the folder that holds the data.spk's files, with your changes");
    if (picked) await compare(picked);
  };
  const chooseDest = async () => {
    const picked = await api.saveFile("Save the changed copy as", COPY_NAME, ["spk"], "Client archive");
    if (!picked) return;
    if (samePath(picked, archive.path)) return setError("A data.spk is never changed in place. Choose another folder or another name for the copy.");
    setError(null);
    setDest(picked);
  };
  const running = !!job && !job.finished;
  const why = blocked(review, dest, addNew, wholeOk);
  const save = async () => {
    if (!review || !dest) return;
    setError(null);
    try {
      setJobId(await invoke<number>("legacy_spk_save_copy", { id, folder: review.folder, dest, addNew, wholeAbovePiece: wholeOk }));
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const large = review ? largeOf(review, addNew) : 0;
  const finished = job?.finished;
  const percent = job && job.total > 0 ? Math.floor((job.done / job.total) * 100) : 0;

  return (
    <Modal
      title="Save a changed copy of data.spk"
      onClose={onClose}
      width={Math.min(820, window.innerWidth - 48)}
      footer={
        <>
          <span className="mr-auto min-w-0 truncate text-xs text-text-2" title={why ?? undefined}>{running ? "" : (why ?? "")}</span>
          <Button onClick={onClose}>{finished?.ok ? "Close" : "Cancel"}</Button>
          {running ? (
            <Button tone="danger" onClick={() => jobId !== null && void api.jobCancel(jobId)}>Stop</Button>
          ) : (
            <Button tone="primary" icon={Save} disabled={!!why || !!comparing || !!finished?.ok} title={why ?? undefined} onClick={() => void save()}>Save the copy</Button>
          )}
        </>
      }
    >
      <div ref={box} tabIndex={-1} className="flex flex-col gap-3 outline-none">
        <p className="text-sm text-text-1">
          The studio never writes into a data.spk. To change one: extract its files, change them in the folder, then choose that folder here.
          The studio writes a new data.spk that holds your changed files and every other file exactly as it is.
        </p>
        <Banner tone="warn" title="Not tried in the game yet">{UNTRIED}</Banner>
        {error && <p role="alert" className="text-sm text-err">{error}</p>}

        <section className="flex flex-col gap-2 rounded-sm border border-line p-3">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-sm font-semibold text-text-0">1. The folder with your changes</h3>
            <Button className="ml-auto" icon={FolderOpen} disabled={running} onClick={() => void chooseFolder()}>{review || comparing ? "Choose another folder…" : "Choose the folder…"}</Button>
            {review && !comparing && <Button disabled={running} onClick={() => void compare(review.folder)}>Compare again</Button>}
          </div>
          {comparing && (
            <div className="flex items-center gap-3 text-xs text-text-1">
              <span role="status" className="min-w-0 flex-1 truncate tabular" title={comparing.folder}>
                Comparing {comparing.folder}{comparing.total > 0 ? `: ${formatCount(comparing.done)} of ${formatCount(comparing.total)} files` : "…"}
              </span>
              <Button onClick={() => void invoke("legacy_spk_compare_cancel", { id })}>Stop</Button>
            </div>
          )}
          {review && (
            <>
              <p className="truncate font-mono text-2xs text-text-2" data-selectable title={review.folder}>{review.folder}</p>
              <p className="text-sm text-text-0">{summary(review)}</p>
              <Files title="Changed" total={review.changed} bytes={review.changedBytes} files={review.changedShown} />
              {review.added > 0 && (
                <>
                  <label className="flex items-center gap-2 text-sm text-text-0">
                    <input type="checkbox" className="size-4 accent-gold" checked={addNew} disabled={running} onChange={(e) => setAddNew(e.target.checked)} />
                    Also add the {formatCount(review.added)} {review.added === 1 ? "file" : "files"} the data.spk does not have
                  </label>
                  <Files title="Not in the data.spk" total={review.added} bytes={review.addedBytes} files={review.addedShown} />
                </>
              )}
              {large > 0 && (
                <div className="flex flex-col gap-2 rounded-sm border border-warn/40 bg-warn/5 p-2.5">
                  <p className="flex gap-2 text-xs text-text-0"><TriangleAlert size={14} className="mt-px shrink-0 text-warn" aria-hidden />{largeWords(large, review.pieceSize)}</p>
                  <label className="flex items-center gap-2 text-sm text-text-0">
                    <input type="checkbox" className="size-4 accent-gold" checked={wholeOk} disabled={running} onChange={(e) => setWholeOk(e.target.checked)} />
                    Keep such files in one piece
                  </label>
                </div>
              )}
            </>
          )}
        </section>

        <section className="flex flex-col gap-2 rounded-sm border border-line p-3">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-sm font-semibold text-text-0">2. Where the copy is saved</h3>
            <Button className="ml-auto" disabled={running} onClick={() => void chooseDest()}>{dest ? "Choose another place…" : "Choose where…"}</Button>
          </div>
          {dest ? <p className="truncate font-mono text-2xs text-text-1" data-selectable title={dest}>{dest}</p> : <p className="text-xs text-text-2">A new file, in another folder than the data.spk it is made from. It needs as much room as the data.spk and a little more.</p>}
        </section>

        {job && (
          <section aria-label="The save" className="flex flex-col gap-1.5">
            {!finished && (
              <>
                <p role="status" className="text-xs text-text-1 tabular">{job.label}: {percent}%</p>
                <div className="h-1.5 overflow-hidden rounded-full bg-bg-3"><div className="h-full bg-gold" style={{ width: `${percent}%` }} /></div>
              </>
            )}
            {finished && <Banner tone={finished.ok ? "ok" : finished.cancelled ? "info" : "err"} title={finished.ok ? "The copy is saved" : finished.cancelled ? "Stopped" : "No copy was saved"}>{finished.message}</Banner>}
          </section>
        )}
      </div>
    </Modal>
  );
}

/** The first files of a kind, each with its size and what it was. */
function Files({ title, total, bytes, files }: { title: string; total: number; bytes: number; files: SpkFile[] }) {
  if (total === 0) return null;
  return (
    <details className="rounded-sm border border-line" open={total <= 12}>
      <summary className="cursor-pointer px-2 py-1.5 text-xs text-text-1 hover:text-text-0">
        {title}: {formatCount(total)} {total === 1 ? "file" : "files"}, {formatBytes(bytes)}
      </summary>
      <ul role="list" tabIndex={0} aria-label={`${title} files`} className="max-h-48 overflow-auto border-t border-line outline-none focus-visible:border-gold">
        {files.map((f) => (
          <li key={f.name} className="flex gap-3 border-b border-line px-2 py-1 text-xs last:border-b-0">
            <span className="min-w-0 flex-1 truncate font-mono text-text-0" data-selectable title={f.name}>{f.name}</span>
            <span className="shrink-0 text-text-2 tabular">{fileWords(f)}</span>
          </li>
        ))}
        {total > files.length && <li className="px-2 py-1 text-xs text-text-2">and {formatCount(total - files.length)} more</li>}
      </ul>
    </details>
  );
}
