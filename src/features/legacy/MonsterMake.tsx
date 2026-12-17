// "Make monsterEx.SData from the server's database…" of an old client's monster list: Mobs and MobItems of an open
// connection, read only, with the client's models. Into the client's change list or a file. Loads in its own chunk.
import { lazy, Suspense, useEffect, useState } from "react";
import { Database, Download } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { monsterExApi, readSetups, type MakeTo, type Unfit } from "../../lib/legacy/monsterExApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { openConnections } from "./dbPairs";
import { twoBytesText, unfitText } from "./monsterWords";
import { connectionText } from "./setup";

const DbConnect = lazy(() => import("./DbConnect"));

export default function MonsterMake({ tableId, archiveId, onClose }: { tableId: number; archiveId: number; onClose: () => void }) {
  const { askConfirm } = useApp.getState();
  const asking = useApp((s) => s.confirm !== null);
  const setup = useSetups((s) => s[archiveId]);
  const open = openConnections(setup);
  const [chosen, setChosen] = useState(-1);
  const index = open.some((c) => c.index === chosen) ? chosen : (open[0]?.index ?? -1);
  const [connecting, setConnecting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [made, setMade] = useState<{ text: string; notes: string[] } | null>(null);
  const [unfit, setUnfit] = useState<{ to: MakeTo; list: Unfit[] } | null>(null);
  const twoBytes = unfit && twoBytesText(unfit.list);
  useEffect(() => void readSetups().catch((e: unknown) => setProblem(errorMessage(e))), []);

  const make = async (to: MakeTo, agreed: Unfit[] | null = null) => {
    setBusy(true);
    setProblem(null);
    try {
      const m = await monsterExApi.make(tableId, index, to, agreed);
      if (m.exists) return askConfirm({ title: "Replace the file?", text: `The client has ${m.file} already. Replace it with the one from the database? It waits in the change list until you save the client.`, yes: "Replace", onYes: () => void make({ kind: "client", replace: true }, agreed) });
      if (m.unfit.length) return setUnfit({ to, list: m.unfit });
      if (m.changes) keepChanges(m.changes);
      setMade({ text: `${m.monsters.toLocaleString("en-US")} monsters are in ${m.file}${to.kind === "client" ? ", in the client's change list. Nothing is written into the client until you save it" : ""}.`, notes: m.notes });
    } catch (e) {
      // The database may have changed: the list is asked for again.
      setUnfit(null);
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const toFile = async () => {
    const path = await api.saveFile("Save the server's monster file", "monsterEx.SData", ["SData"], "SData files");
    if (path) await make({ kind: "file", path });
  };

  if (connecting)
    return (
      <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the connection" />}>
        <DbConnect archiveId={archiveId} saved={!!setup?.connections.length} onClose={() => setConnecting(false)} />
      </Suspense>
    );
  return (
    <div className={asking ? "hidden" : "contents"}>
      <Modal
        title="Make monsterEx.SData"
        width={560}
        onClose={onClose}
        footer={
          <>
            <Button tone="ghost" onClick={onClose}>Close</Button>
            {!made && index < 0 && <Button tone="primary" icon={Database} onClick={() => setConnecting(true)}>Connect…</Button>}
            {!made && unfit && <Button tone="primary" disabled={busy} onClick={() => void make(unfit.to, unfit.list)}>Make it with the largest number the file can hold</Button>}
            {!made && !unfit && index >= 0 && (
              <>
                <Button icon={Download} disabled={busy} onClick={() => void toFile()}>Save as a file…</Button>
                <Button tone="primary" disabled={busy} onClick={() => void make({ kind: "client", replace: false })}>Put into the client</Button>
              </>
            )}
          </>
        }
      >
        <div className="flex flex-col gap-3 text-sm text-text-1">
          {made ? (
            <div role="status" className="flex flex-col gap-1.5">
              <p className="font-medium text-text-0">{made.text}</p>
              {made.notes.map((n) => <p key={n} className="text-xs text-warn">{n}</p>)}
            </div>
          ) : unfit ? (
            <div role="status">
              <p className="text-text-0">{unfitText(unfit.list)}</p>
              {twoBytes && <p>{twoBytes}</p>}
              <p>Nothing was made yet. The file keeps these numbers in less room than the database. You can make it with the nearest number it can hold; the database stays as it is.</p>
            </div>
          ) : (
            <>
              <p>The server's monsters and their drops (Mobs and MobItems) as one file, with the models of this client's list. The database is only read.</p>
              {index < 0 ? (
                <p>Connect this client's database first.</p>
              ) : (
                <select aria-label="Connection" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0" value={index} disabled={busy} onChange={(e) => setChosen(Number(e.target.value))}>
                  {open.map((c) => <option key={c.index} value={c.index}>{connectionText(c.connection)}</option>)}
                </select>
              )}
              {busy && <p role="status">Reading the database…</p>}
            </>
          )}
          {unfit && (
            <div className="max-h-[40vh] overflow-auto rounded-sm border border-line">
              <table className="w-full border-collapse font-mono text-2xs" aria-label="Values the file has no room for">
                <thead className="sticky top-0 bg-bg-2 text-left text-text-2">
                  <tr>{["Monster", "Name", "Value", "Database", "In the file"].map((h) => <th key={h} className="px-2 py-1 font-normal">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {unfit.list.map((u) => (
                    <tr key={`${u.id} ${u.column}`} className="border-t border-line text-text-0">
                      {[u.id, u.name, u.column, u.server, u.file].map((v, n) => <td key={n} className="max-w-[200px] truncate px-2 py-0.5" title={String(v)}>{v}</td>)}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {busy && unfit && <p role="status">Reading the database…</p>}
          {problem && <p role="alert" className="break-words text-err">{problem}</p>}
        </div>
      </Modal>
    </div>
  );
}
