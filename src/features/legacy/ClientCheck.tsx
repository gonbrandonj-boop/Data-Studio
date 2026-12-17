// Check client: every file of the open client asked of the reader that opens it, the
// damaged and odd ones flagged with why, the ones no reader here judges listed as not checked. Read only, as a job with
// progress and Cancel. Loads in its own chunk.
import { useEffect, useRef, useState } from "react";
import { ShieldCheck } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { checkApi, type ClientCheck as Check, type Group } from "../../lib/legacy/checkApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { OperationProgress, OperationNote } from "./OperationUI";
import { LISTED, checkProgressText, checkSums, moreText } from "./check";

export default function ClientCheck({ archiveId, onClose }: { archiveId: number; onClose: () => void }) {
  const name = useApp((s) => s.archives[archiveId]?.client?.name ?? "");
  const [jobId, setJobId] = useState<number | null>(null);
  const [checks, setChecks] = useState<Record<number, Check>>({});
  const [problem, setProblem] = useState<string | null>(null);
  const job = useApp((s) => (jobId === null ? undefined : s.jobs[jobId]));
  const finished = job?.finished;
  const check = jobId === null ? undefined : checks[jobId];

  // Heard before the job starts, so a quick check is never missed; kept by its job's id.
  useEffect(() => {
    const off = checkApi.onChecked(({ jobId: id, check }) => setChecks((c) => ({ ...c, [id]: check })));
    return () => void off.then((f) => f());
  }, []);

  // A double click on Check starts one check, not two.
  const starting = useRef(false);
  const start = async () => {
    if (starting.current) return;
    starting.current = true;
    setProblem(null);
    try {
      setJobId(await checkApi.start(archiveId));
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      starting.current = false;
    }
  };

  return (
    <Modal
      title={`Check client ${name}`}
      width={720}
      onClose={onClose}
      footer={
        jobId === null ? (
          <>
            <Button tone="ghost" onClick={onClose}>Cancel</Button>
            <Button tone="primary" icon={ShieldCheck} onClick={() => void start()}>Check</Button>
          </>
        ) : finished ? (
          <Button onClick={onClose}>Close</Button>
        ) : (
          <>
            <Button tone="ghost" onClick={onClose} title="The check goes on under Jobs">Close</Button>
            <Button tone="danger" onClick={() => void api.jobCancel(jobId)}>Cancel the check</Button>
          </>
        )
      }
    >
      <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
        <OperationNote icon={ShieldCheck} title="Check the saved files">
          This check reads data.saf without unsaved changes and nothing is written to the client. Each reader flags damaged or unusual files with a reason. Unsupported files count as unchecked, never as fine.
        </OperationNote>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {jobId !== null && !check && (
          <>
            <OperationProgress label="Check client" job={job}>
              {finished ? finished.message : checkProgressText(job)}
            </OperationProgress>
          </>
        )}
        {check && (
          <>
            <p className="text-sm font-medium text-text-0 tabular" aria-live="polite">{checkSums(check)}</p>
            {check.flagged.length === 0 && <p className="text-xs text-ok">No file is flagged.</p>}
            {check.flagged.map((g) => <Listed key={g.title} group={g} tone="text-warn" />)}
            {check.notChecked.map((g) => <Listed key={g.title} group={g} tone="text-text-2" note="Not checked: " />)}
          </>
        )}
      </div>
    </Modal>
  );
}

/** A group: its title and count, its words, then its files (the first [`LISTED`]), each with its own why. */
function Listed({ group, tone, note = "" }: { group: Group; tone: string; note?: string }) {
  const more = moreText(group);
  return (
    <details className="rounded-sm border border-line bg-bg-1 px-3 py-2.5 open:bg-[var(--raised)]">
      <summary className={`cursor-pointer text-sm ${tone}`}>
        {note}
        {group.title} ({group.files.length})
      </summary>
      {group.why && <p className="mt-1 text-xs text-text-2">{group.why}</p>}
      <ul className="mt-2 flex flex-col divide-y divide-line">
        {group.files.slice(0, LISTED).map((f) => (
          <li key={f.entry} className="py-2 text-xs">
            <span className="font-mono break-all text-text-0" data-selectable>{f.path}</span>
            {f.why && <span className="block text-text-2" data-selectable>{f.why}</span>}
          </li>
        ))}
      </ul>
      {more && <p className="mt-1 text-2xs text-text-3">{more}</p>}
    </details>
  );
}
