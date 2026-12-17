// "Extract…" of an old client: all of it, or the selected files and folders with all
// they hold, into a new `<chosen>\Extracted at <date time>\Data`, with progress and Cancel. "Decrypt SData" is off by
// default. Never into the client's folder, never over a file. Loads in its own chunk.
import { useState } from "react";
import { Download, FolderOpen } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { legacyApi, type Extracting } from "../../lib/legacy/openApi";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Button, PathRow, Switch, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW, OperationProgress } from "./OperationUI";
import { openExtractedFolder } from "./actions";
import { firstChoice, leftOutText, localStamp, progressText, scopeText, type Chosen } from "./extract";

export default function ExtractDialog({ archiveId, chosen, onClose }: { archiveId: number; chosen: Chosen; onClose: () => void }) {
  const files = useApp((s) => s.archives[archiveId]?.client?.files ?? 0);
  const [choice, setChoice] = useState(() => firstChoice(chosen));
  const [dest, setDest] = useState<string | null>(null);
  const [started, setStarted] = useState<Extracting | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const job = useApp((s) => (started ? s.jobs[started.jobId] : undefined));
  const finished = job?.finished;
  const selected = chosen.files.length + chosen.folders.length > 0;

  const pick = async () => {
    const folder = await api.pickFolder("Extract into…");
    if (folder) setDest(folder);
  };
  const start = async () => {
    if (!dest || starting) return;
    setProblem(null);
    setStarting(true);
    const all = choice.scope === "all";
    try {
      setStarted(await legacyApi.extract(archiveId, all ? [] : chosen.files, all ? [] : chosen.folders, dest, choice.decrypt, localStamp(new Date())));
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setStarting(false);
    }
  };
  const cancel = () => started && void api.jobCancel(started.jobId);
  const leftOut = started && leftOutText(started.leftOut);
  const radio = (scope: "all" | "selected", label: string, disabled = false) => (
    <label className={CHOICE_ROW}>
      <input type="radio" name="extract-scope" className="accent-gold" checked={choice.scope === scope} disabled={disabled} onChange={() => setChoice({ ...choice, scope })} />
      {label}
    </label>
  );

  return (
    <Modal
      title="Extract"
      width={600}
      onClose={onClose}
      footer={
        !started ? (
          <>
            <Button tone="ghost" onClick={onClose}>Cancel</Button>
            <Button tone="primary" icon={Download} disabled={!dest || starting} title={dest ? undefined : "Choose the folder to extract into first"} onClick={() => void start()}>
              Extract
            </Button>
          </>
        ) : finished ? (
          <>
            {/* The new folder opens in the same view as the client. */}
            {finished.ok && !finished.cancelled && (
              <Button icon={FolderOpen} title="Open the extracted folder in the client view" onClick={() => (onClose(), void openExtractedFolder(started.folder))}>
                Open it
              </Button>
            )}
            <Button onClick={onClose}>Close</Button>
          </>
        ) : (
          <>
            <Button tone="ghost" onClick={onClose} title="The extraction goes on under Jobs">Close</Button>
            <Button tone="danger" onClick={cancel}>Cancel extraction</Button>
          </>
        )
      }
    >
      {!started ? (
        <div className="flex flex-col gap-4">
          <fieldset className="grid min-w-0 grid-cols-2 gap-2">
            <legend className="mb-2 text-sm font-semibold text-text-0">Files to extract</legend>
            {radio("all", `All ${formatCount(files)} files`)}
            {radio("selected", selected ? `Selected · ${scopeText(chosen)}` : "No selection", !selected)}
          </fieldset>
          <PathRow
            label="Destination"
            value={dest}
            onPick={() => void pick()}
            hint={<>Choose a folder outside the client. Studio creates <code>Extracted at &lt;date and time&gt;\Data</code> inside it and leaves existing files untouched.</>}
          />
          <div className="flex flex-col gap-1 rounded-sm border border-line bg-bg-1 p-2.5">
            <Switch on={choice.decrypt} onChange={(decrypt) => setChoice({ ...choice, decrypt })} title="An encrypted .SData is written decrypted; a plain one as it is. The client keeps its own.">
              Decrypt SData
            </Switch>
            <p className="pl-1.5 text-xs text-text-2">{choice.decrypt ? "Only extracted copies of encrypted SData files are decrypted." : "Files keep their original encryption."}</p>
          </div>
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <p className="flex items-start gap-2 text-sm text-text-1">
            <FolderOpen size={15} className="mt-0.5 shrink-0 text-gold" />
            <span className="min-w-0 font-mono text-xs break-all text-text-0" data-selectable>{started.folder}</span>
          </p>
          <OperationProgress label="Extract files" job={job}>
            {finished ? finished.message : progressText(job)}
          </OperationProgress>
          {finished && <p className={cx("text-sm", !finished.ok ? "text-err" : finished.cancelled ? "text-warn" : "text-ok")}>{!finished.ok ? "Some files could not be written. See the details above." : finished.cancelled ? "Cancelled. Completed files are intact." : "Done."}</p>}
          {leftOut && <p className="text-xs break-words text-text-2">{leftOut}</p>}
        </div>
      )}
    </Modal>
  );
}
