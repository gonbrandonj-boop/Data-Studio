// Save in another format: an open table, its unsaved edits included, in another episode's format, as a new file or as one
// change of its own client. What the format would not hold, and what it fills in, is shown before anything is written. The
// table itself never changes. Episode 8's BinarySData is written over its own files: from a folder the user chooses
// first, as new files, or from a client's table over that client's own files, as one change; a weapon list's IT2 over
// Episode 8's file of its name, as a new file or into its client. A server map is saved as a copy of itself only.
import { FieldsFared } from "./FieldsFared";
import type { FieldFared } from "./faredWords";
import { useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { FolderOpen } from "lucide-react";
import { api, errorMessage, type FormatTarget, type TableInfo, type WrittenFile } from "../../lib/api";
import { isServerMap } from "../../lib/tableNames";
import { useApp } from "../../stores/app";
import { Banner } from "../../components/ui/Banner";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { copyToOpen, envelopeChoice } from "./copyFormats";
import { formatOutcome } from "./formatWords";
import { runningChange } from "./pending";

type Found = { lost: string[]; filled: string[]; fields?: FieldFared[]; same: boolean };
const NOTHING: Found = { lost: [], filled: [], same: false };

const name = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** `start`: the episode's format it opens on (the Format menu's); null, its first. */
export default function SaveCopyDialog({ info, start = null, onClose }: { info: TableInfo; start?: string | null; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const map = isServerMap(info.schemaId);
  const [episodes, setEpisodes] = useState<{ targets: FormatTarget[]; client: string | null }>({ targets: [], client: null });
  // Whether the formats are read: a client's table takes a moment, and shows and checks nothing before.
  const [listed, setListed] = useState(map);
  const [choice, setChoice] = useState<FormatTarget | null>(null);
  const [client, setClient] = useState(false);
  const [found, setFound] = useState<Found | null>(map ? NOTHING : null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [done, setDone] = useState<WrittenFile[] | null>(null);
  const [base, setBase] = useState<string | null>(null);
  // Closed while a save waits for its folder, the dialog would let the table change after its losses were read.
  const close = () => void (busy || onClose());
  const over = !!choice?.base.length;
  /** A weapon list over Episode 8's of its name: its places come from that file, and it goes into a client too. */
  const overOne = over && info.schemaId === "ITM_";
  const baseWords = choice ? `${choice.base[0]}${overOne ? "" : choice.base.length > 1 ? " and its six text files" : ", which has no text files"}` : "";
  /** Episode 8's files of several a client's table goes into its client over, the client's own; null for others. */
  const setOver = choice?.replaces ?? null;
  const into = client && episodes.client !== null && !!choice && (!over || overOne || setOver !== null);
  /** A folder of Episode 8's files is asked for: not when they go into the client over its own. */
  const asks = over && !(into && setOver !== null);
  // Over Episode 8's weapon list, the folder chosen goes with the change into the client too.
  const intoClient = () => (overOne && base !== null ? { kind: "clientOver" as const, base } : { kind: "client" as const });
  const newFile = (dir: string | null) => ({ kind: "newFile" as const, dir, base: over ? base : null });
  // An .SData file that can be either: Encrypted or Not encrypted, kept per format; unchosen, as before (null is sent).
  const [sealedBy, setSealedBy] = useState<Record<string, boolean>>({});
  const envelope = choice && envelopeChoice(choice, into);
  const sealed = envelope ? (sealedBy[envelope.key] ?? null) : null;

  useEffect(() => {
    if (map) return;
    let current = true;
    api.tableFormatTargets(info.tableId).then(
      (t) => {
        if (!current) return;
        setEpisodes(t);
        setListed(true);
        // The Format menu's choice first.
        setChoice(t.targets.find((target) => target.id === start) ?? t.targets[0] ?? null);
      },
      () => void (current && setListed(true)), // a table of no episode has no other format
    );
    return () => {
      current = false;
    };
  }, [info.tableId, map, start]);

  useEffect(() => {
    if (map) return;
    let current = true;
    setFound(null);
    setError(null);
    if (!choice || (asks && base === null)) return;
    void (async () => {
      // The value typed just before the click is in the copy.
      await runningChange(info.tableId)?.catch(() => undefined);
      try {
        const r = await api.tableChangeFormat(info.tableId, choice.id, into ? intoClient() : newFile(null), true, sealed);
        if (current) setFound(r);
      } catch (e) {
        if (current) setError(errorMessage(e));
      }
    })();
    return () => {
      current = false;
    };
    // `info.state` is new after every change: the list is of the table as it is now.
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `newFile` is new each render; `over` and `base` are its inputs
  }, [info.tableId, info.state, map, choice, into, over, asks, base, sealed]);

  const opened = (written: string[]) => {
    // Closed first: no tab comes to the front while a dialog is open (`inUse`).
    flushSync(onClose);
    const { file, why } = copyToOpen(written);
    if (why) toast("warn", why, "message");
    if (file) void useApp.getState().openTableFile(file, `${file} was saved, but did not open: `);
  };

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      if (!choice) {
        const folder = await api.pickFolder("Choose the folder for the copy");
        if (!folder) return;
        const written = await api.tableSaveCopy(info.tableId, folder);
        toast("ok", `Saved ${written}`);
        if (open) opened([written]);
        else flushSync(onClose);
        return;
      }
      const label = choice.label;
      if (into) {
        const made = await api.tableChangeFormat(info.tableId, choice.id, intoClient(), false);
        const said = formatOutcome(made, label, name(episodes.client!));
        toast(said.tone, said.text, "message");
        flushSync(onClose);
        return;
      }
      const folder = await api.pickFolder("Choose the folder for the new file");
      if (!folder) return;
      const made = await api.tableChangeFormat(info.tableId, choice.id, newFile(folder), false, sealed);
      const { written } = made;
      const said = formatOutcome(made, label, null);
      toast(said.tone, said.text);
      if (open) opened(written.map((w) => w.path));
      else setDone(written);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const undo = async () => {
    setBusy(true);
    try {
      const removed = await api.tableFormatUndo(done!);
      toast("ok", `Removed ${removed.map(name).join(", ")}`);
      flushSync(onClose);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const lost = found?.lost ?? [];
  const blocked = busy || (!map && !choice) || !found || error !== null || (asks && base === null);
  const button = into ? (lost.length ? "Add without these values" : "Add as one change") : lost.length ? "Save without these values" : "Choose folder and save";
  const option = (t: FormatTarget) => (
    <label key={t.id} className="flex items-baseline gap-2">
      <input type="radio" name="copy-format" checked={choice?.id === t.id} onChange={() => setChoice(t)} />
      <span className="shrink-0 text-text-0">{t.label}</span>
      {t.note && <span className="text-xs text-text-2">{t.note}</span>}
    </label>
  );

  if (done)
    return (
      <Modal
        title="Saved in another format"
        onClose={close}
        footer={
          <>
            <Button tone="ghost" disabled={busy} onClick={() => void undo()}>
              Undo
            </Button>
            <Button tone="primary" disabled={busy} onClick={close}>
              Close
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-2 text-sm">
          {error !== null && (
            <Banner tone="err" title="Not undone">
              {error}
            </Banner>
          )}
          <p className="text-text-1">Written: {done.map((w) => w.path).join(", ")}.</p>
          <p className="text-xs text-text-2">Undo removes these files while they are as written and no tab has them open. This table stays open, with its edits.</p>
        </div>
      </Modal>
    );

  return (
    <Modal
      title={map ? `Save a copy of ${name(info.title)}` : `Save ${name(info.title)} in another format`}
      onClose={close}
      footer={
        <>
          <Button tone="ghost" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button tone="primary" icon={into ? undefined : FolderOpen} disabled={blocked} onClick={() => void save()}>
            {busy ? "Saving…" : button}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm">
        {!map && <fieldset className="flex flex-col gap-2" disabled={busy}>
          <legend className="mb-2 text-text-2">Format</legend>
          {!listed && <span className="text-text-2">Reading this table's formats…</span>}
          {episodes.targets.map(option)}
          {listed && episodes.targets.length === 0 && <span className="text-text-2">This table has no other format.</span>}
        </fieldset>}
        {asks && (
          <div className="flex items-baseline gap-2">
            <span className="text-text-2">{overOne ? "Where each body holds each weapon" : "Written over"}</span>
            <span className="min-w-0 truncate text-text-0" title={base ?? undefined}>
              {base ?? `Episode 8's ${choice?.base.join(", ")}`}
            </span>
            <Button
              tone="ghost"
              disabled={busy}
              onClick={() => void api.pickFolder(`Choose the folder of Episode 8's ${baseWords}`).then((f) => f && setBase(f))}
            >
              {base ? "Change" : "Choose folder"}
            </Button>
          </div>
        )}
        {episodes.client !== null && choice && (!over || overOne || setOver !== null) && (
          <fieldset className="flex flex-col gap-1" disabled={busy}>
            <legend className="mb-1 text-text-2">Where</legend>
            <label className="flex items-baseline gap-2">
              <input type="radio" name="format-into" checked={!client} onChange={() => setClient(false)} />
              <span className="text-text-0">A new file</span>
            </label>
            <label className="flex items-baseline gap-2">
              <input type="radio" name="format-into" checked={client} onChange={() => setClient(true)} />
              <span className="text-text-0">Into this client, as one change</span>
              <span className="text-xs text-text-2">replaces {setOver ?? episodes.client}; Undo in Changes</span>
            </label>
          </fieldset>
        )}
        {envelope && (
          <fieldset className="flex flex-col gap-1" disabled={busy}>
            <legend className="mb-1 text-text-2">The .SData file</legend>
            {[true, false].map((on) => (
              <label key={String(on)} className="flex items-baseline gap-2">
                <input type="radio" name="format-envelope" checked={(sealed ?? envelope.sealed) === on} onChange={() => setSealedBy((by) => ({ ...by, [envelope.key]: on }))} />
                <span className="text-text-0">{on ? "Encrypted" : "Not encrypted"}</span>
                {on === envelope.sealed && <span className="text-xs text-text-2">as this format's client has it</span>}
              </label>
            ))}
          </fieldset>
        )}
        {error !== null && (
          <Banner tone="err" title={map ? "Not saved" : "Cannot be made"}>
            {error}
          </Banner>
        )}
        {asks && base === null && (
          <p className="text-text-2">
            {overOne
              ? `Choose the folder of Episode 8's ${baseWords} first: each row takes where each body holds its weapon from that file's row of the same place, and the file stays as it is.`
              : "Choose the folder of Episode 8's files first: those files stay as they are, and the new ones are written elsewhere."}
          </p>
        )}
        {choice && !found && error === null && !(asks && base === null) && <p className="text-text-2">Checking what this format can hold…</p>}
        {lost.length > 0 && (
          <Banner tone="warn" title="Read this before you save: not kept">
            <ul className="list-disc pl-4">
              {lost.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
          </Banner>
        )}
        {found && found.filled.length > 0 && (
          <Banner tone="info" title="Filled in">
            <ul className="list-disc pl-4">
              {found.filled.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
          </Banner>
        )}
        {choice && found && lost.length === 0 && (
          <p className="text-text-1">This format holds every value.{found.same ? " It is this file's own format: only the envelope may change." : ""}</p>
        )}
        {found && !found.same && <FieldsFared fields={found.fields ?? []} />}
        {!into && (
          <label className="flex items-baseline gap-2">
            <input type="checkbox" checked={open} disabled={busy} onChange={(e) => setOpen(e.target.checked)} />
            <span className="text-text-0">Open the copy</span>
            <span className="text-xs text-text-2">This table stays open, with its edits</span>
          </label>
        )}
        <p className="text-xs text-text-2">Your unsaved edits are in the copy. Nothing is written over an existing file.</p>
      </div>
    </Modal>
  );
}
