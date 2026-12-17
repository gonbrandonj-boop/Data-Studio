// "Monsters that drop it…" of an old client's item and "Drops…" of its monster: the row's grade in the Database window's
// Grades, or the monster's nine drop places. Without a database it says so and connects one. Loads in its own chunk.
import { lazy, Suspense, useEffect, useState } from "react";
import { Database } from "lucide-react";
import { api, errorMessage, type Step } from "../../lib/api";
import { dbApi } from "../../lib/legacy/dbApi";
import { setupApi, useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { openConnections } from "./dbPairs";
import { dropsOf, type DropsOf } from "./dropRules";
import { DbConnect } from "./route";

const DbSync = lazy(() => import("./DbSync"));
const MobEditor = lazy(() => import("./MobEditor"));

const LOADING = <div role="dialog" aria-busy="true" aria-label="Loading the drops" />;

export default function RowDrops({ tableId, archiveId, list, row, onClose }: { tableId: number; archiveId: number; list: Step[]; row: number; onClose: () => void }) {
  const schemaId = useApp((s) => s.tables[tableId]?.schemaId ?? "");
  const setup = useSetups((s) => s[archiveId]);
  const [of, setOf] = useState<{ name: string; asks: DropsOf | null } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  // The connection the window opened on: one that closes under it must not take the window, or move it to another.
  const [on, setOn] = useState<number | null>(null);
  const [mob, setMob] = useState<number | null>(null);
  const [connecting, setConnecting] = useState(false);
  useEffect(() => {
    let live = true;
    // Read here, not handed over: an editor left with "Apply and go on" has just changed the row.
    Promise.all([api.tableView(tableId, list, row, 1, "", []), setupApi.get(archiveId)]).then(
      ([view, now]) => {
        if (!live) return;
        const r = view.rows[0];
        useSetups.setState({ [archiveId]: now });
        setOf({ name: r?.name || `Row ${row}`, asks: r ? dropsOf(schemaId, view.columns, r.cells) : null });
      },
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, archiveId, list, row, schemaId]);

  const asks = of?.asks;
  useEffect(() => {
    if (asks !== "monster" || on === null) return;
    let live = true;
    dbApi.mobOf(tableId, on, row).then((n) => live && setMob(n), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, row, asks, on]);

  if (!of && !problem) return LOADING;
  const open = openConnections(setup);
  const none = asks && asks !== "monster" && asks.grade === 0;
  if (on === null && asks && !none && open[0]) setOn(open[0].index);
  if (asks && on !== null && !problem)
    return (
      <Suspense fallback={LOADING}>
        {asks !== "monster" ? <DbSync tableId={tableId} archiveId={archiveId} grade={asks.grade} onClose={onClose} /> : mob === null ? LOADING : <MobEditor archiveId={archiveId} index={on} mob={mob} drops onClose={onClose} />}
      </Suspense>
    );
  if (connecting)
    return (
      <Suspense fallback={LOADING}>
        <DbConnect archiveId={archiveId} saved={!!setup?.connections.length} onClose={() => setConnecting(false)} />
      </Suspense>
    );
  const waits = !!asks && !none && !problem;
  return (
    <Modal
      title={schemaId === "ITEM" ? "Monsters that drop it" : "Drops"}
      width={480}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Close</Button>
          {waits && <Button tone="primary" icon={Database} onClick={() => setConnecting(true)}>Connect…</Button>}
        </>
      }
    >
      <p role={problem ? "alert" : "status"} className={problem ? "text-sm text-err" : "text-sm text-text-1"}>
        {problem ??
          (none
            ? `${of!.name} has drop grade 0, so it is in no monster's drops. Monsters drop grades, not items: give it a grade to put it in a drop.`
            : waits
              ? `Connect this client's database first: which monster drops what, and how often, is kept there (MobItems), not in the client's files.`
              : `${of!.name} has no drop grade, so its drops cannot be looked up.`)}
      </p>
    </Modal>
  );
}
