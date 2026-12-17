// An open client table beside the old server's database: its values are marked as the same there, or not, once both are
// read in the background (marks.rs), and this says how many differ; a press opens the Database window. Loads in its own
// chunk, after the table is on the screen.
import { useEffect, useRef, useState } from "react";
import { Check, TriangleAlert } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { dbApi, type Marks } from "../../lib/legacy/dbApi";
import { useDbChoice } from "../../lib/legacy/dbChoice";
import { setupApi, useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { cx } from "../../components/ui/primitives";
import { chosenConnection, databaseName, marksText } from "./dbPairs";
import { connectionText } from "./setup";

/** The tables warned of, with their connection: once each, not at every read. */
const warned = new Set<string>();
/** Wait this long after an edit before the differences are counted again (ms). */
const SETTLE = 400;

/** `revision`: of the table's edits. */
export default function DbMarks({ tableId, archiveId, revision, onOpen }: { tableId: number; archiveId: number; revision: number; onOpen: () => void }) {
  const setup = useSetups((s) => s[archiveId]);
  const pick = useDbChoice((s) => s.pick[archiveId]);
  const stamp = useDbChoice((s) => s.saved);
  const [marks, setMarks] = useState<Marks | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const on = chosenConnection(setup, pick);
  const index = on?.index ?? null;
  const of = on ? connectionText(on.connection) : "";
  const counted = useRef({ revision, call: 0 });

  useEffect(() => {
    // The client's view reads its setup; a table opened without it asks here.
    if (!setup) setupApi.get(archiveId).then((s) => useSetups.setState({ [archiveId]: s }), () => undefined);
  }, [archiveId, setup]);

  const read = () => {
    const call = ++counted.current.call;
    counted.current.revision = revision;
    return dbApi.marks(tableId, index, stamp).then(
      (m) => call === counted.current.call && (setMarks(m), setProblem(null), m),
      (e: unknown) => {
        if (call === counted.current.call) (setMarks(null), setProblem(errorMessage(e)));
        return null;
      },
    );
  };
  const ready = !!setup;
  useEffect(() => {
    if (!ready) return;
    let live = true;
    setMarks(null);
    setProblem(null);
    void read().then((m) => {
      if (!live || m === false) return;
      // The shown rows are read again, with the marks, and an open form's row.
      useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));
      useDbChoice.setState((s) => ({ marked: s.marked + 1 }));
      const key = `${tableId} ${of}`;
      if (!m?.differ || warned.has(key)) return;
      warned.add(key);
      useApp.getState().toast("warn", `${marksText(m).text}: red values here are not what the database has`);
    });
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per table, connection and save
  }, [ready, tableId, index, of, stamp]);
  useEffect(() => {
    if ((!marks && !problem) || counted.current.revision === revision) return;
    const timer = setTimeout(() => void read(), SETTLE);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the count after an edit; the cells have theirs already
  }, [revision, marks, problem]);

  if (!on) return null;
  const said = marks && marksText(marks);
  const where = databaseName(on.connection.database);
  return (
    <span role="status" className="flex min-w-0 items-center">
      {said || problem ? (
        <button
          type="button" onClick={onOpen}
          title={problem ?? "Green values are the same in the database, red ones are not. Opens this table beside the database"}
          className={cx("flex min-w-0 items-center gap-1 rounded-sm px-1.5 text-xs hover:bg-bg-3", said?.ok ? "text-ok" : "text-err")}
        >
          {said?.ok ? <Check size={12} aria-hidden className="shrink-0" /> : <TriangleAlert size={12} aria-hidden className="shrink-0" />}
          <span className="truncate">{said ? said.text : `Not compared with ${where}`}</span>
        </button>
      ) : (
        <span className="truncate px-1.5 text-xs text-text-2">Comparing with {where}…</span>
      )}
    </span>
  );
}
