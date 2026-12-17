// Rebuild, Build a client from a folder and New empty client: a new data.sah and
// data.saf in a folder the user picks, never over a client and never inside the folder built from, with progress and
// Cancel. The new pair is read back before it is kept; then the dialog asks "Open it?". Loads in its own chunk.
import { useState } from "react";
import { FolderOpen, Hammer } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { buildApi, type Building, type Episode } from "../../lib/legacy/buildApi";
import { useApp } from "../../stores/app";
import { Button, PathRow, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW, OperationProgress } from "./OperationUI";
import { openClient } from "./actions";
import { BUILD_TITLE, EPISODES, buildProgressText, endWords, startWhy, type BuildKind } from "./build";

const TONE = { ok: "text-ok", warn: "text-warn", err: "text-err" } as const;

export default function BuildDialog({ kind: asked, archiveId, onClose }: { kind: BuildKind; archiveId: number; onClose: () => void }) {
  const client = useApp((s) => s.archives[archiveId]?.path ?? "");
  // An extracted folder has no pair to rebuild; its Rebuild builds a new pair from the folder.
  const folder = useApp((s) => s.archives[archiveId]?.client?.folder === true);
  const kind: BuildKind = asked === "rebuild" && folder ? "folder" : asked;
  const [from, setFrom] = useState<string | null>(kind !== asked ? client : null);
  const [into, setInto] = useState<string | null>(null);
  const [episode, setEpisode] = useState<Episode | null>(null);
  const [started, setStarted] = useState<Building | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const job = useApp((s) => (started ? s.jobs[started.jobId] : undefined));
  const finished = job?.finished;
  const why = startWhy(kind, from, into, episode);

  const pick = async (title: string, set: (path: string) => void) => {
    const folder = await api.pickFolder(title);
    if (folder) set(folder);
  };
  const start = async () => {
    if (why || !into || starting) return;
    setProblem(null);
    setStarting(true);
    try {
      setStarted(
        await (kind === "rebuild"
          ? buildApi.rebuild(archiveId, into)
          : kind === "folder"
            ? buildApi.build(from!, episode!, into)
            : buildApi.newClient(episode!, into)),
      );
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setStarting(false);
    }
  };
  const open = () => {
    if (started) void openClient(started.sah);
    onClose();
  };
  const done = finished?.ok && !finished.cancelled;
  const end = finished && endWords(finished);

  return (
    <Modal
      title={BUILD_TITLE[kind]}
      width={600}
      onClose={onClose}
      footer={
        !started ? (
          <>
            <Button tone="ghost" onClick={onClose}>Cancel</Button>
            <Button tone="primary" icon={Hammer} disabled={!!why || starting} title={why ?? undefined} onClick={() => void start()}>
              {kind === "rebuild" ? "Rebuild" : kind === "folder" ? "Build" : "Make it"}
            </Button>
          </>
        ) : done ? (
          <>
            <Button tone="ghost" onClick={onClose}>Not now</Button>
            <Button tone="primary" onClick={open}>Open it</Button>
          </>
        ) : finished ? (
          <Button onClick={onClose}>Close</Button>
        ) : (
          <>
            <Button tone="ghost" onClick={onClose} title="The build goes on under Jobs">Close</Button>
            <Button tone="danger" onClick={() => void api.jobCancel(started.jobId)}>Cancel the build</Button>
          </>
        )
      }
    >
      {!started ? (
        <div className="flex flex-col gap-4">
          {kind === "rebuild" && (
            <div>
              <p className="mb-1 text-sm font-semibold">Source client</p>
              <p className="font-mono text-xs break-all text-text-0" data-selectable>{client}</p>
              <p className="mt-0.5 text-2xs text-text-3">Studio reads the original client and packs a new copy without gaps. File names, sizes and timestamps stay intact.</p>
            </div>
          )}
          {kind === "folder" && (
            <PathRow
              label="Data folder"
              value={from}
              onPick={() => void pick("Build a client from…", setFrom)}
              hint="Choose the extracted Data folder. Studio preserves its files and paths. Key files, data.sah and data.saf are not allowed."
            />
          )}
          {kind !== "rebuild" && (
            <fieldset className="flex flex-col gap-1.5">
              <legend className="mb-2 text-sm font-semibold">Client episode</legend>
              <div className="grid grid-cols-4 gap-2">
                {EPISODES.map((e) => (
                  <label key={e.episode} className={CHOICE_ROW}>
                    <input type="radio" name="build-episode" className="accent-gold" checked={episode === e.episode} onChange={() => setEpisode(e.episode)} />
                    {e.label}
                  </label>
                ))}
              </div>
              <p className="text-2xs text-text-3">
                EP4–6 use version 0 with an unnamed root. EP4 and EP5 have a 4 GiB limit. EP8 uses version 1 with a data root and a plain index. Support for plain indexes in the EP8 game is unverified.
              </p>
            </fieldset>
          )}
          <PathRow
            label="Destination"
            value={into}
            onPick={() => void pick("Put the new client into…", setInto)}
            hint="Choose a folder outside the client and source folders, with no data.sah or data.saf. Studio keeps the new pair only after reading both files back successfully."
          />
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <p className="flex items-start gap-2 text-sm text-text-1">
            <FolderOpen size={15} className="mt-0.5 shrink-0 text-gold" />
            <span className="min-w-0 font-mono text-xs break-all text-text-0" data-selectable>{started.sah}</span>
          </p>
          <OperationProgress label={BUILD_TITLE[kind]} job={job}>
            {finished ? finished.message : buildProgressText(job)}
          </OperationProgress>
          {end && <p className={cx("text-sm", TONE[end.tone])}>{end.text}</p>}
        </div>
      )}
    </Modal>
  );
}
