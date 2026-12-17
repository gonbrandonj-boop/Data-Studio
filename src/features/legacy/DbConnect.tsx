// Add… and Connect… of a client's Databases root: engine, host, port, database and sign-in,
// the password asked each time; or a SQLite file on this PC, chosen as a file is opened, with no sign-in. Connecting is a job with progress and Cancel; the studio reads only the database's
// catalog, refuses one that is not the old server's and keeps a connection read only. The
// password is cleared from the form once sent and never comes back. A database elsewhere is encrypted and its certificate
// checked by Windows; when that refuses it, the form offers trusting the server's own certificate or no encryption, for
// the next Connect only. Loads in its own chunk.
import { useEffect, useState, type FormEvent } from "react";
import { Database, FolderOpen } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { readAgain } from "../../lib/legacy/dbChoice";
import { setupApi, useSetups, type Connection, type Security } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, Field, TextInput, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW, OperationProgress, OperationNote } from "./OperationUI";
import { connectionText, DATABASES_NOTE, ENGINE_LABEL } from "./setup";
import { asksPassword, choicesFor, connectionOf, connectWhy, DATABASE_HINT, draftOf, FILE_HINT, HOST_HINT, NEW_DRAFT, SQLITE_EXTENSIONS, withEngine, type Draft } from "./db";

type Choice = Exclude<Security, "checked">;
const CHOICE: Record<Choice, string> = {
  trustCertificate: "Trust this server's own certificate: still encrypted, but Windows does not check which server answers",
  unencrypted: "Connect without encryption: the password could be read by anyone between the two PCs, and so could all that is read",
};

export default function DbConnect({ archiveId, of, saved, onClose }: { archiveId: number; /** The connection a window waits for. */ of?: Connection; saved: boolean; onClose: () => void }) {
  const connections = useSetups((s) => s[archiveId]?.connections) ?? [];
  // Connect… starts from the first connection kept that is not open; Add… from a new one.
  const first = of ?? (saved ? (connections.find((c) => c.state === "offline") ?? connections[0]) : undefined);
  const [draft, setDraft] = useState<Draft>(() => (first ? draftOf(first) : NEW_DRAFT));
  const [password, setPassword] = useState("");
  const [jobId, setJobId] = useState<number | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  // What a refused Connect offers, for the connection it was refused for, and the box ticked: both go with the next
  // Connect only and are never kept.
  const [offer, setOffer] = useState<{ for: string; choices: Choice[] } | null>(null);
  const [ticked, setTicked] = useState<Choice | null>(null);
  const job = useApp((s) => (jobId !== null ? s.jobs[jobId] : undefined));
  const finished = job?.finished;
  // No password is asked: Windows sign-in, or a SQLite file.
  const windows = !asksPassword(draft);
  const why = connectWhy(draft, windows ? "" : password);
  const set = (change: Partial<Draft>) => setDraft((d) => ({ ...d, ...change }));
  const offered = offer?.for === JSON.stringify(connectionOf(draft)) ? offer.choices : [];
  const security = offer && ticked && offered.includes(ticked) ? ticked : "checked";

  const start = async (e?: FormEvent) => {
    e?.preventDefault();
    if (why || starting) return;
    setProblem(null);
    setStarting(true);
    const sent = windows ? null : password;
    setPassword("");
    setTicked(null);
    setOffer(null);
    try {
      setJobId((await setupApi.connect(archiveId, connectionOf(draft), sent, security)).jobId);
    } catch (err) {
      setProblem(errorMessage(err));
    } finally {
      setStarting(false);
    }
  };
  const connected = !!finished?.ok && !finished.cancelled;
  const choices = finished && !finished.ok ? choicesFor(finished.message) : [];
  // Once connected, the root shows the connection kept and Read only.
  useEffect(() => {
    if (connected) setupApi.get(archiveId).then((s) => (useSetups.setState({ [archiveId]: s }), readAgain()), () => undefined);
  }, [archiveId, connected]);
  // A connection still being made when the dialog closes is cancelled: none opens unseen.
  const close = () => {
    if (jobId !== null && !finished) void api.jobCancel(jobId);
    onClose();
  };
  const again = () => {
    setOffer(choices.length ? { for: JSON.stringify(connectionOf(draft)), choices } : null);
    setJobId(null);
    setProblem(null);
  };
  const chooseFile = async () => {
    const path = await api.pickFile("Choose a SQLite file", SQLITE_EXTENSIONS, "SQLite database").catch((err: unknown) => {
      setProblem(errorMessage(err));
      return null;
    });
    if (path) set({ file: path });
  };
  const radio = (checked: boolean, label: string, onChange: () => void, name: string) => (
    <label className={CHOICE_ROW}>
      <input type="radio" name={name} className="accent-gold" checked={checked} onChange={onChange} />
      {label}
    </label>
  );

  return (
    <Modal
      title={saved ? "Connect to a database" : "Add a database connection"}
      width={620}
      onClose={close}
      footer={
        jobId === null ? (
          <>
            <Button tone="ghost" onClick={onClose}>Cancel</Button>
            <WithReason reason={why}>
              <Button tone="primary" icon={Database} type="submit" form="db-connect" disabled={!!why || starting}>
                Connect
              </Button>
            </WithReason>
          </>
        ) : !finished ? (
          <Button tone="danger" onClick={() => void api.jobCancel(jobId)}>Cancel connecting</Button>
        ) : connected ? (
          <Button tone="primary" onClick={onClose}>Close</Button>
        ) : (
          <>
            <Button tone="ghost" onClick={onClose}>Close</Button>
            <Button onClick={again}>Change and try again</Button>
          </>
        )
      }
    >
      {jobId === null ? (
        <form id="db-connect" className="flex flex-col gap-3" onSubmit={(e) => void start(e)}>
          {connections.length > 0 && (
            <Field label="Kept with this client">
              <select
                className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0"
                value={connections.findIndex((c) => JSON.stringify(connectionOf(draftOf(c))) === JSON.stringify(connectionOf(draft)))}
                onChange={(e) => {
                  const c = connections[Number(e.target.value)];
                  setDraft(c ? draftOf(c) : NEW_DRAFT);
                }}
              >
                <option value={-1}>A new connection</option>
                {connections.map((c, i) => (
                  <option key={i} value={i}>
                    {connectionText(c)}
                  </option>
                ))}
              </select>
            </Field>
          )}
          <fieldset className="grid min-w-0 grid-cols-3 gap-2">
            <legend className="mb-1.5 text-sm font-medium text-text-0">Database engine</legend>
            {(["sqlServer", "postgres", "sqlite"] as const).map((engine) => (
              <span key={engine}>{radio(draft.engine === engine, ENGINE_LABEL[engine], () => setDraft((d) => withEngine(d, engine)), "db-engine")}</span>
            ))}
          </fieldset>
          {draft.engine === "sqlite" ? (
            <Field label="File" hint={FILE_HINT}>
              <div className="flex gap-2">
                <TextInput value={draft.file} spellCheck={false} className="min-w-0 flex-1" aria-label="SQLite file" onChange={(e) => set({ file: e.target.value })} />
                <Button icon={FolderOpen} onClick={() => void chooseFile()}>Choose…</Button>
              </div>
            </Field>
          ) : (
            <>
              <div className="flex gap-2">
                <div className="min-w-0 flex-1">
                  <Field label="Host" hint={HOST_HINT[draft.engine]}>
                    <TextInput value={draft.host} spellCheck={false} onChange={(e) => set({ host: e.target.value })} />
                  </Field>
                </div>
                <div className="w-24">
                  <Field label="Port">
                    <TextInput value={draft.port} inputMode="numeric" className="w-full tabular" onChange={(e) => set({ port: e.target.value })} />
                  </Field>
                </div>
              </div>
              <Field label="Database" hint={draft.engine === "postgres" ? `${DATABASE_HINT} Its schema is found by the old server's tables, in any letter case.` : DATABASE_HINT}>
                <TextInput value={draft.database} spellCheck={false} onChange={(e) => set({ database: e.target.value })} />
              </Field>
              {draft.engine === "sqlServer" && (
                <fieldset className="grid min-w-0 grid-cols-2 gap-2">
                  <legend className="mb-1.5 text-sm font-medium text-text-0">Sign in</legend>
                  {radio(draft.windows, "Windows sign-in", () => { set({ windows: true }); setPassword(""); }, "db-sign-in")}
                  {radio(!draft.windows, "SQL Server user", () => set({ windows: false }), "db-sign-in")}
                </fieldset>
              )}
            </>
          )}
          {!windows && (
            <div className="flex gap-2">
              <div className="min-w-0 flex-1">
                <Field label="User">
                  <TextInput value={draft.user} spellCheck={false} autoComplete="off" onChange={(e) => set({ user: e.target.value })} />
                </Field>
              </div>
              <div className="min-w-0 flex-1">
                <Field label="Password" hint="Asked each time, never kept">
                  <TextInput type="password" value={password} autoComplete="off" onChange={(e) => setPassword(e.target.value)} />
                </Field>
              </div>
            </div>
          )}
          {offered.length > 0 && (
            <fieldset className="flex flex-col gap-2 rounded-sm border border-warn/50 bg-warn/5 p-3">
              <legend className="px-1 text-xs font-medium text-warn">Applies to this connection attempt only</legend>
              {offered.map((choice) => (
                <label key={choice} className="flex items-start gap-2 text-sm text-text-0">
                  <input type="checkbox" className="mt-0.5 accent-gold" checked={ticked === choice} onChange={(e) => setTicked(e.target.checked ? choice : null)} />
                  {CHOICE[choice]}
                </label>
              ))}
            </fieldset>
          )}
          <OperationNote icon={Database} title="Read-only by default">
            {DATABASES_NOTE}.
          </OperationNote>
          {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        </form>
      ) : (
        <div className="flex flex-col gap-3">
          <p className="font-mono text-xs break-all text-text-0" data-selectable>{connectionText({ ...connectionOf(draft), state: "offline" })}</p>
          <OperationProgress label="Connect to database" job={job}>
            {finished ? finished.message : draft.engine === "sqlite" ? "Opening the file and reading its catalog…" : "Signing in and reading the database's catalog…"}
          </OperationProgress>
          {choices.length > 0 && <p className="text-xs text-text-2">Change and try again to choose, for one Connect, how to connect to this server.</p>}
        </div>
      )}
    </Modal>
  );
}
