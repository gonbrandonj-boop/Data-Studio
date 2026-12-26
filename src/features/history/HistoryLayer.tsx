// The History of the table in front: its snapshots, each a name the user gave it. "Keep a snapshot" keeps the table
// as it is now, unsaved changes and all, in the studio's own folder on this PC: it is there after the studio was
// closed. "Put back" first shows what of the table would change, and then makes it one change of the table that
// one Undo takes back; nothing is saved by it, and the table as it was is kept as a snapshot first.
import { useCallback, useEffect, useState } from "react";
import { History, Trash2, Undo2 } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { formatBytes, formatDate } from "../../lib/format";
import { tableTitle, useApp } from "../../stores/app";
import { Badge, Button } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { askReview } from "../review/ask";
import { historyApi, type Kept, type Look } from "./api";
import { useHistoryAsk } from "./ask";
import { diffSaid, grouped, keptSaid, lookSaid, NAME_MOST, nameProblem } from "./rules";

function Window({ tableId, close }: { tableId: number; close: () => void }) {
  const info = useApp((s) => s.tables[tableId]);
  const [all, setAll] = useState<Kept[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [look, setLook] = useState<Look | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [said, setSaid] = useState<{ text: string; undo: boolean } | null>(null);

  const read = useCallback(
    () =>
      historyApi.list(tableId).then(
        (list) => setAll(list),
        (e: unknown) => setProblem(errorMessage(e)),
      ),
    [tableId],
  );
  useEffect(() => void read(), [read]);

  /** One call at a time; what it refuses is shown, and the list is read again either way. */
  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setProblem(null);
    setSaid(null); // what an earlier call did is not said above what this one does
    try {
      await work();
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      await read();
      setBusy(false);
    }
  };
  const took = (state: Parameters<ReturnType<typeof useApp.getState>["setTableState"]>[1]) => {
    useApp.getState().setTableState(tableId, state);
    useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 })); // the table's rows are read again
  };
  const keep = () =>
    run(async () => {
      const kept = await historyApi.keep(tableId, name);
      setName("");
      setSaid({ text: `“${kept.name}” is kept. It stays on this PC until you remove it.`, undo: false });
    });
  const show = (k: Kept) => run(async () => setLook(await historyApi.look(tableId, k.file)));
  const restore = () =>
    run(async () => {
      if (!look) return;
      const done = await historyApi.restore(tableId, look.kept.file, look.revision).catch((e: unknown) => {
        setLook(null); // what it showed would change is of the table as it was: "Put back…" looks again
        throw e;
      });
      took(done.state);
      setLook(null);
      setSaid(done.changed ? { text: `“${look.kept.name}” is put back as one change. Nothing is saved yet. The table as it was is kept as “${done.before?.name ?? "a snapshot"}”.`, undo: true } : { text: "The table held all of it already: nothing was changed.", undo: false });
    });
  const undo = () =>
    run(async () => {
      const { stepGroup } = await import("../table/showGroup");
      const state = await stepGroup("Undo", tableId);
      // What was looked at before is of the table as it was then: it is looked at again.
      if (state) (took(state), setLook(null), setSaid({ text: "Taken back: the table is as it was before the snapshot was put back.", undo: false }));
    });
  const remove = (file: string) =>
    run(async () => {
      await historyApi.remove(tableId, file);
      setRemoving(null);
      if (look?.kept.file === file) setLook(null);
    });
  if (!info) return null; // the table was closed meanwhile

  const bad = nameProblem(name);
  const { own, auto } = grouped(all ?? []);
  const line = (k: Kept) => (
    <li key={k.file} className="flex flex-col gap-1 py-2">
      <div className="flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-sm font-medium text-text-0" title={k.name}>{k.name}</span>
        {k.auto && <Badge tone="neutral" title="Kept by the studio itself, before another snapshot was put back">kept by the studio</Badge>}
        {k.problem && <Badge tone="err">does not read</Badge>}
        {!k.problem && <Button disabled={busy} onClick={() => void show(k)}>Put back…</Button>}
        {removing === k.file ? (
          <>
            <Button tone="danger" disabled={busy} onClick={() => void remove(k.file)}>Remove it for good</Button>
            <Button tone="ghost" autoFocus onClick={() => setRemoving(null)}>Keep it</Button>
          </>
        ) : (
          <Button tone="ghost" icon={Trash2} disabled={busy} aria-label={`Remove the snapshot ${k.name}`} onClick={() => setRemoving(k.file)}>Remove</Button>
        )}
      </div>
      <p className="text-xs break-words text-text-2">{keptSaid(k, formatDate, formatBytes)}</p>
      {look?.kept.file === k.file && (
        <div className="mt-1 flex flex-col gap-1.5 rounded-sm border border-line bg-bg-1 p-2.5">
          <p className="text-xs text-text-0">{lookSaid(look.differs)}</p>
          {look.differs.length > 0 && <ul className="flex flex-col gap-0.5 font-mono text-xs text-text-1">{look.differs.map((d) => <li key={d.field}>{diffSaid(d)}</li>)}</ul>}
          <p className="flex gap-2">
            <Button tone="primary" icon={History} disabled={busy || look.differs.length === 0 || !info.editable} title={info.editable ? undefined : (info.readOnlyReason ?? "This table is read-only")} onClick={() => void restore()}>Put it back</Button>
            <Button tone="ghost" onClick={() => setLook(null)}>Not now</Button>
          </p>
        </div>
      )}
    </li>
  );
  return (
    <Modal
      title={`History of ${tableTitle(info)}`}
      width={720}
      onClose={close}
      footer={
        <>
          <FooterNote tone="text-text-2">Snapshots are kept on this PC, outside the client. They are not a save: the client's files change only when you save.</FooterNote>
          {info.state.dirty && !info.file && <Button tone="ghost" onClick={() => (close(), askReview(tableId))}>Review changes…</Button>}
          <Button tone="primary" onClick={close}>Close</Button>
        </>
      }
    >
      <div className="flex min-h-[260px] flex-col gap-3">
        <form className="flex flex-wrap items-end gap-2" onSubmit={(e) => (e.preventDefault(), !bad && !busy && void keep())}>
          <label className="flex min-w-0 flex-1 flex-col gap-1 text-xs text-text-1">
            Keep the table as it is now, under a name
            <input type="text" value={name} maxLength={NAME_MOST * 2} onChange={(e) => setName(e.target.value)} placeholder="Before the summer event" autoComplete="off" spellCheck={false} className="h-8 rounded-sm border border-line-strong bg-bg-0 px-2 text-sm text-text-0 outline-none focus:border-gold" />
          </label>
          <Button tone="primary" type="submit" disabled={busy || !!bad} title={bad ?? undefined}>Keep a snapshot</Button>
        </form>
        {name.trim() !== "" && bad && <p className="text-xs text-warn">{bad}</p>}
        {said && (
          <p className="flex flex-wrap items-center gap-2 rounded-sm border border-line bg-bg-1 px-2.5 py-1.5 text-xs text-text-1" role="status">
            {said.text}
            {said.undo && <Button tone="ghost" icon={Undo2} disabled={busy} onClick={() => void undo()}>Undo</Button>}
          </p>
        )}
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {all === null && !problem && <p className="text-sm text-text-2" role="status">Reading the snapshots…</p>}
        {all !== null && all.length === 0 && <p className="text-sm text-text-2">No snapshot of this table is kept yet.</p>}
        {own.length > 0 && <ul className="flex flex-col divide-y divide-line" aria-label="Your snapshots">{own.map(line)}</ul>}
        {auto.length > 0 && (
          <section className="flex flex-col gap-1">
            <h3 className="text-xs font-semibold text-text-1">Kept by the studio before a snapshot was put back (the last few)</h3>
            <ul className="flex flex-col divide-y divide-line" aria-label="Kept by the studio">{auto.map(line)}</ul>
          </section>
        )}
      </div>
    </Modal>
  );
}

/** The window, when the History of a table was asked for (the command, the Changes panel). */
export default function HistoryLayer() {
  const tableId = useHistoryAsk((s) => s.tableId);
  if (tableId === null) return null;
  return <Window key={tableId} tableId={tableId} close={() => useHistoryAsk.setState({ tableId: null })} />;
}
