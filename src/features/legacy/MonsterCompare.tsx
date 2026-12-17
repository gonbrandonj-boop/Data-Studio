// An old server's monsters (monsterEx.SData) beside the client's open monster list or the old server's database:
// the values that differ in the monsters both have, a tick each. The ticked go one way as one Undo step; nothing is
// saved, and a database is only read. Loads in its own chunk.
import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "../../lib/api";
import { databasesOf, goToMonster, monsterExApi, readSetups, type Compared, type With } from "../../lib/legacy/monsterExApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { tableTitle, useApp } from "../../stores/app";
import { Button, cx, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { connectionText } from "./setup";
import { comparedWords, differsKey, onlyWords } from "./monsterWords";

const SELECT = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";

export default function MonsterCompare({ tableId, onClose }: { tableId: number; onClose: () => void }) {
  const { toast, setTableState } = useApp.getState();
  const tables = useApp((s) => s.tables);
  const setups = useSetups();
  const own = tables[tableId];
  const others = useMemo<{ key: string; label: string; other: With }[]>(() => {
    const lists = Object.values(tables).filter((t) => t.schemaId === "MONS").sort((a, b) => Number(b.archiveId === own?.archiveId) - Number(a.archiveId === own?.archiveId));
    return [
      ...lists.map((t) => ({ key: `t${t.tableId}`, label: `${tableTitle(t)}, the client's list`, other: { kind: "table", tableId: t.tableId } as const })),
      ...databasesOf(setups, own?.archiveId ?? 0).map((d) => ({ key: `d${d.clientId}/${d.index}`, label: `${connectionText(d.connection)}, the server's database`, other: { kind: "database", clientId: d.clientId, index: d.index } as const })),
    ];
  }, [tables, setups, own?.archiveId]);
  const [chosen, setChosen] = useState<string | null>(null);
  const at = others.find((o) => o.key === chosen) ?? others[0];
  const [compared, setCompared] = useState<Compared | null>(null);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => void readSetups().catch((e: unknown) => setProblem(errorMessage(e))), []);

  const compare = async (other: With) => {
    setBusy("Reading both…");
    setProblem(null);
    setCompared(null);
    setPicked(new Set());
    try {
      setCompared(await monsterExApi.compare(tableId, other));
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };
  useEffect(() => {
    if (at) void compare(at.other);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once for each thing compared with
  }, [at?.key]);

  const list = at?.other.kind === "table" ? tables[at.other.tableId] : undefined;
  const lines = compared?.differences ?? [];
  const ticked = lines.filter((d) => picked.has(differsKey(d)));
  const here = ticked.filter((d) => !d.none).length === ticked.length;
  const take = async (into: "here" | "there") => {
    if (!at) return;
    setBusy("Taking the values over…");
    setProblem(null);
    try {
      const state = await monsterExApi.take(tableId, at.other, into, ticked.map(({ row, id, column, here, there }) => ({ row, id, column, here, there })));
      setTableState(into === "here" ? tableId : list!.tableId, state);
      toast("ok", `${ticked.length} value${ticked.length === 1 ? "" : "s"} taken over, as one Undo step; nothing is saved yet`);
      await compare(at.other);
    } catch (e) {
      setProblem(errorMessage(e));
      setBusy(null);
    }
  };
  const tick = (key: string, on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });
  const go = (row: number) => {
    onClose();
    goToMonster(tableId, row).catch((e: unknown) => toast("error", errorMessage(e)));
  };
  const none = busy ?? (ticked.length ? null : "Tick values first");
  const hereWhy = none ?? (own?.editable ? (here ? null : "A ticked value is NULL in the database: there is nothing to take") : "This table is read only");
  const thereWhy = none ?? (list?.editable ? null : "The client's list is read only");

  return (
    <Modal
      title="This table beside the client and the database"
      width={920}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Close</Button>
          {list && (
            <WithReason reason={thereWhy}>
              <Button disabled={thereWhy !== null} onClick={() => void take("there")}>Put into {tableTitle(list)} ({ticked.length})</Button>
            </WithReason>
          )}
          <WithReason reason={hereWhy}>
            <Button tone="primary" disabled={hereWhy !== null} onClick={() => void take("here")}>Take into this table ({ticked.length})</Button>
          </WithReason>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs text-text-1">
        {at ? (
          <div className="flex items-center gap-2">
            <select aria-label="Compare with" className={SELECT} value={at.key} disabled={!!busy} onChange={(e) => setChosen(e.target.value)}>
              {others.map((o) => <option key={o.key} value={o.key}>{o.label}</option>)}
            </select>
            <Button disabled={!!busy} onClick={() => void compare(at.other)}>Compare again</Button>
          </div>
        ) : (
          <p className="text-sm">Open the client's monster list (Monster.SData), or connect the old server's database under Databases of a client, then open this window again.</p>
        )}
        {busy && <p role="status">{busy}</p>}
        {problem && <p role="alert" className="break-words text-err">{problem}</p>}
        {compared && (
          <>
            <p role="status" className="text-sm font-medium text-text-0">{comparedWords(compared)}</p>
            <p className="text-text-2">Compared: {compared.columns.join(", ")}.</p>
            {compared.problems.slice(0, 5).map((p) => <p key={p} className="text-warn">{p}</p>)}
            {compared.onlyHereCount > 0 && (
              <p className="max-h-20 overflow-y-auto">
                Only in this table ({compared.onlyHereCount.toLocaleString("en-US")}):{" "}
                {compared.onlyHere.map(([row, name]) => <button key={row} type="button" className="mr-2 underline hover:text-text-0" onClick={() => go(row)}>{name}</button>)}
                {compared.onlyHereCount > compared.onlyHere.length && `and ${(compared.onlyHereCount - compared.onlyHere.length).toLocaleString("en-US")} more`}
              </p>
            )}
            {compared.onlyThereCount > 0 && <p className="max-h-20 overflow-y-auto">{onlyWords(compared.onlyThere, compared.onlyThereCount, compared.with)}</p>}
            {lines.length > 0 && (
              <>
                <div className="flex gap-2">
                  <Button tone="ghost" disabled={!!busy} onClick={() => setPicked(new Set(lines.filter((d) => !d.none && !d.noRoom).map(differsKey)))}>Tick all</Button>
                  <Button tone="ghost" disabled={!!busy} onClick={() => setPicked(new Set())}>Tick none</Button>
                </div>
                <div className="max-h-[45vh] overflow-auto rounded-sm border border-line">
                  <table className="w-full border-collapse font-mono text-2xs">
                    <thead className="sticky top-0 z-10 bg-bg-1 text-left font-sans text-xs text-text-1">
                      <tr>{["", "Monster", "Name", "Value", "This table", list ? "Client" : "Database"].map((h) => <th key={h} className="px-2 py-2 font-medium">{h}</th>)}</tr>
                    </thead>
                    <tbody>
                      {lines.map((d) => {
                        const key = differsKey(d);
                        return (
                          <tr key={key} className={cx("border-t border-line text-text-0", picked.has(key) ? "bg-[var(--tint)]" : "hover:bg-bg-3")}>
                            <td className="px-2 py-2"><input type="checkbox" aria-label={`${d.id} ${d.name}, ${d.column}`} checked={picked.has(key)} disabled={!!busy} onChange={(e) => tick(key, e.target.checked)} /></td>
                            <td className="px-2"><button type="button" className="underline hover:text-gold" onClick={() => go(d.row)}>{d.id}</button></td>
                            <td className="max-w-[200px] truncate px-2" title={d.name}>{d.name}</td>
                            <td className="px-2" title={d.other}>{d.column}</td>
                            <td className="max-w-[160px] truncate border-l border-line px-2" title={d.here}>{d.here}</td>
                            <td className="max-w-[160px] truncate border-l border-line px-2 text-gold" title={d.there}>{d.there}</td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
