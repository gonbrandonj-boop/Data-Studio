// Make patch: ps and four digits, a Stored ZIP of update.sah and
// update.saf in EP4's form, made from the client's changes saved since its last patch, an earlier patch with them, or a
// folder; into a folder the user picks, never over a file and never into a client's folder. Says what a patch cannot
// hold (deletions, unsaved changes); then "Show in Explorer". Loads in its own chunk.
import { useEffect, useState } from "react";
import { FileArchive, FolderOpen } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { patchApi, type MakingPatch, type PatchFrom, type PatchPlan, type PatchView } from "../../lib/legacy/patchApi";
import { formatBytes, formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Button, PathRow, TextInput, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW, OperationProgress } from "./OperationUI";
import { buildProgressText, endWords } from "./build";
import { localStamp } from "./extract";
import { SOURCES, makeWhy, numberFrom, patchName, type PatchSource } from "./patch";

const TONE = { ok: "text-ok", warn: "text-warn", err: "text-err" } as const;
const SHOWN = 8;

/** The first names of a list and how many more there are. */
function Names({ names, count }: { names: string[]; count: number }) {
  return (
    <ul className="max-h-28 divide-y divide-line overflow-auto rounded-sm border border-line bg-bg-1 px-3 font-mono text-2xs text-text-1 [&>li]:py-1.5" data-selectable>
      {names.slice(0, SHOWN).map((n) => (
        <li key={n} className="break-all">{n}</li>
      ))}
      {count > SHOWN && <li className="text-text-3">and {formatCount(count - SHOWN)} more</li>}
    </ul>
  );
}

/** What the saved changes would put in the patch, and what they cannot. */
function PlanFacts({ plan, extracted }: { plan: PatchPlan; extracted: boolean }) {
  // An extracted folder counts from the listing kept as it was extracted or first opened.
  if (plan.since === null && extracted) return <p className="text-xs text-warn">Nothing to count the changes from: no patch was made of this folder here, and no listing of its files was kept as it was extracted or first opened.</p>;
  if (plan.since === null) return <p className="text-xs text-warn">Nothing to count the changes from: no patch was made of this client here, and no index from before its first save is kept beside it.</p>;
  return (
    <div className="flex flex-col gap-2 text-xs">
      <p className="text-text-1">
        {formatCount(plan.count)} {plan.count === 1 ? "file" : "files"} ({formatBytes(plan.bytes)}) changed since {plan.since}.
      </p>
      {plan.count > 0 && <Names names={plan.files} count={plan.count} />}
      {plan.deletedCount > 0 && (
        <>
          <p className="text-warn">A patch cannot delete: these {formatCount(plan.deletedCount)} files, deleted or renamed since, stay on players’ clients.</p>
          <Names names={plan.deleted} count={plan.deletedCount} />
        </>
      )}
      {plan.unsaved > 0 && <p className="text-warn">{formatCount(plan.unsaved)} changes in the change list are not saved: the patch holds none of them. Save first to put them in.</p>}
    </div>
  );
}

export default function MakePatch({ archiveId, onClose }: { archiveId: number; onClose: () => void }) {
  const [plan, setPlan] = useState<PatchPlan | null>(null);
  const [source, setSource] = useState<PatchSource>("client");
  const [earlier, setEarlier] = useState<PatchView | null>(null);
  const [folder, setFolder] = useState<string | null>(null);
  const [into, setInto] = useState<string | null>(null);
  const [numberText, setNumberText] = useState("");
  const [started, setStarted] = useState<MakingPatch | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const job = useApp((s) => (started ? s.jobs[started.jobId] : undefined));
  const extracted = useApp((s) => s.archives[archiveId]?.client?.folder === true);
  // The window says whose changes it packs: with several clients open, "Make patch" alone names none.
  const client = useApp((s) => s.archives[archiveId]?.client?.name ?? "");
  const finished = job?.finished;
  const number = numberFrom(numberText);
  const why = makeWhy(source, plan, earlier, folder, into, number);

  useEffect(() => {
    let live = true;
    patchApi.plan(archiveId).then(
      (p) => live && (setPlan(p), setNumberText((t) => t || String(p.number))),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId]);

  const pickFolder = async (title: string, set: (path: string) => void) => {
    const picked = await api.pickFolder(title);
    if (picked) set(picked);
  };
  const pickEarlier = async () => {
    const path = await api.pickFile("Open the earlier patch…", ["patch"], "Patch");
    if (!path) return;
    setProblem(null);
    try {
      setEarlier(await patchApi.open(path, archiveId));
    } catch (e) {
      setEarlier(null);
      setProblem(errorMessage(e));
    }
  };
  const start = async () => {
    if (why || !into || number === null || starting) return;
    const seen = plan?.indexSha256 ?? "";
    const from: PatchFrom =
      source === "folder"
        ? { kind: "folder", folder: folder! }
        : source === "patch"
          ? { kind: "patch", id: archiveId, seen, patch: earlier!.path, token: earlier!.token }
          : { kind: "client", id: archiveId, seen };
    setProblem(null);
    setStarting(true);
    try {
      setStarted(await patchApi.make(from, into, number, localStamp(new Date())));
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setStarting(false);
    }
  };
  const show = async () => {
    try {
      if (started) await patchApi.show(started.patch);
    } catch (e) {
      setProblem(errorMessage(e));
    }
  };
  const done = finished?.ok && !finished.cancelled;
  const end = finished && endWords(finished);

  return (
    <Modal
      title={client ? `Make patch of ${client}` : "Make patch"}
      width={620}
      onClose={onClose}
      footer={
        !started ? (
          <>
            <Button tone="ghost" onClick={onClose}>Cancel</Button>
            <Button tone="primary" icon={FileArchive} disabled={!!why || starting} title={why ?? undefined} onClick={() => void start()}>
              Make {number !== null ? patchName(number) : "the patch"}
            </Button>
          </>
        ) : done ? (
          <>
            <Button tone="ghost" onClick={() => void show()}>Show in Explorer</Button>
            <Button tone="primary" onClick={onClose}>Done</Button>
          </>
        ) : finished ? (
          <Button onClick={onClose}>Close</Button>
        ) : (
          <>
            <Button tone="ghost" onClick={onClose} title="The patch goes on under Jobs">Close</Button>
            <Button tone="danger" onClick={() => void api.jobCancel(started.jobId)}>Cancel the patch</Button>
          </>
        )
      }
    >
      {!started ? (
        <div className="flex flex-col gap-4">
          <fieldset className="flex flex-col gap-1.5">
            <legend className="mb-2 text-sm font-semibold">Patch contents</legend>
            {SOURCES.map((s) => (
              <label key={s.source} className={CHOICE_ROW} title={s.hint}>
                <input type="radio" name="patch-source" className="accent-gold" checked={source === s.source} onChange={() => setSource(s.source)} />
                {s.label}
              </label>
            ))}
          </fieldset>
          {source !== "folder" && (plan ? <PlanFacts plan={plan} extracted={extracted} /> : !problem && <p className="text-xs text-text-3">Reading the client’s saved changes…</p>)}
          {source === "patch" && (
            <PathRow
              label="Earlier patch"
              value={earlier ? `${earlier.path} (${formatCount(earlier.files.length)} files${earlier.deflated ? ", Deflate" : ""})` : null}
              onPick={() => void pickEarlier()}
              hint="The earlier patch stays intact. A more recent saved change replaces its matching file in the new patch."
            />
          )}
          {source === "folder" && (
            <PathRow
              label="Folder"
              value={folder}
              onPick={() => void pickFolder("Make a patch of…", setFolder)}
              hint="Each file below it goes in by its path below it. A folder holding a key file or a client’s own data.sah or data.saf is refused."
            />
          )}
          <label className="flex items-center gap-3 text-sm font-medium text-text-1">
            Patch number
            <TextInput aria-label="Patch number" inputMode="numeric" value={numberText} onChange={(e) => setNumberText(e.target.value)} className="w-24 font-mono" />
            <span className="font-mono text-gold">{number !== null ? patchName(number) : "—"}</span>
          </label>
          {plan?.versionIni != null && <p className="-mt-3 text-2xs text-text-3">The client’s Version.ini says CurrentVersion={plan.versionIni}: players’ updaters ask next for {patchName(plan.versionIni + 1)}.</p>}
          <PathRow
            label="Destination"
            value={into}
            onPick={() => void pickFolder("Put the patch into…", setInto)}
            hint="Choose a folder outside any client. Studio keeps the new patch only after verification. Existing files, including Version.ini and UpdateVersion.ini, stay unchanged."
          />
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <p className="flex items-start gap-2 text-sm text-text-1">
            <FolderOpen size={15} className="mt-0.5 shrink-0 text-gold" />
            <span className="min-w-0 font-mono text-xs break-all text-text-0" data-selectable>{started.patch}</span>
          </p>
          <OperationProgress label="Make patch" job={job}>
            {finished ? finished.message : buildProgressText(job)}
          </OperationProgress>
          {end && !done && <p className={cx("text-sm", TONE[end.tone])}>{end.text}</p>}
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        </div>
      )}
    </Modal>
  );
}
