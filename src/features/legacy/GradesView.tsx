// Drop grades as bags of the client's items: every grade some item has, its items; give
// picked items a grade (a bag's, or a new bag's: the smallest grade no item holds), or empty a bag. Each
// is one Undo step in the client's table; the grades that then differ are picked for one save into the database, shown
// and asked as any save. A new bag is a grade no client item, no database item and no drop holds; the plan and the save
// check it again. Who drops a grade is read from the database, with the rates. Loads in its own chunk, inside the table's Database window.
import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { dbApi, type Droppers, type Grades } from "../../lib/legacy/dbApi";
import { useApp } from "../../stores/app";
import { Button, TextInput, WithReason } from "../../components/ui/primitives";
import { GradeMarkFields, GradeName } from "../table/GradeName";
import { heldBy, markOf } from "../table/gradeBags";
import { useGradeNames } from "../table/gradeMarks";
import { droppersText } from "./dbEdits";
import { refreshSetup } from "./useDbWindow";

export default function GradesView({ tableId, index, ask, closed, onMarked, onSet }: { tableId: number; index: number; /** The grade it opens at. */ ask?: number; closed: boolean; /** How many items are ticked or typed. */ onMarked: (items: number) => void; onSet: (keys: string[], newBag: number | null) => void }) {
  const archiveId = useApp((s) => s.tables[tableId]?.archiveId);
  const names = useGradeNames(archiveId);
  const [naming, setNaming] = useState<number | null>(null);
  const [grades, setGrades] = useState<Grades | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [more, setMore] = useState("");
  const [grade, setGrade] = useState(ask === undefined ? "" : String(ask));
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [dropped, setDropped] = useState<(Droppers & { grade: number }) | null>(null);

  const open = useRef("");
  open.current = `${tableId}:${index}`;
  /** Whether the bags were read, for the table and database still open. */
  const load = async (): Promise<boolean> => {
    const asked = open.current;
    try {
      const g = await dbApi.grades(tableId, index);
      if (asked !== open.current) return false;
      setGrades(g);
      setProblem(null);
      return true;
    } catch (e) {
      if (asked !== open.current) return false;
      setProblem(errorMessage(e));
      if (archiveId !== undefined) void refreshSetup(archiveId); // the connection may be gone
      return false;
    }
  };
  useEffect(() => (setGrades(null), setProblem(null), setDropped(null), void load().then((read) => (read && ask !== undefined ? who(ask) : undefined))), [tableId, index]); // eslint-disable-line react-hooks/exhaustive-deps -- once per table and connection
  const keys = [...new Set([...picked, ...more.split(/[\s,]+/).filter(Boolean)])];
  const held = heldBy(grades);
  useEffect(() => onMarked(keys.length), [keys.length, onMarked]);
  useEffect(() => () => onMarked(0), [onMarked]);
  const was = useRef(closed);
  useEffect(() => {
    if (was.current && !closed) void load().then((read) => (read && ask !== undefined && !dropped ? who(ask) : undefined)); // connected again
    was.current = closed;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once as the connection comes back
  }, [closed]);
  const apply = async (to: string, which: string[]) => {
    setBusy(true);
    try {
      useApp.getState().setTableState(tableId, await dbApi.setGrade(tableId, which.map((key) => [key, held.get(key) ?? 0]), to));
      setPicked(new Set());
      setMore("");
      onSet(which, grades && Number(to) === grades.free ? grades.free : null);
    } catch (e) {
      await load(); // the grades may be others by now
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const who = async (of: number) => {
    const asked = open.current;
    setBusy(true);
    try {
      const found = await dbApi.droppers(tableId, index, of);
      if (asked !== open.current) return; // another table or database is open now
      setDropped({ grade: of, ...found });
      setProblem(null);
    } catch (e) {
      if (asked !== open.current) return;
      setDropped(null);
      setProblem(errorMessage(e));
      if (archiveId !== undefined) void refreshSetup(archiveId);
    } finally {
      setBusy(false);
    }
  };
  if (!grades) return problem ? <p role="alert" className="text-err">{problem}</p> : <p aria-busy="true" className="text-text-2">Reading the grades…</p>;
  const bagged = new Set(grades.bags.map((b) => b.grade));
  const orphans = grades.dropped.filter((g) => !bagged.has(g));
  const noGrade = busy ? "Working…" : !/^\d+$/.test(grade.trim()) ? "Type the grade first" : null;
  const why = !busy && !keys.length ? "Pick items, or type their ItemIDs, first" : noGrade;
  return (
    <div className="flex flex-col gap-2">
      <p className="text-text-1">
        {grades.bags.length} grade{grades.bags.length === 1 ? "" : "s"} hold this table's items; monsters drop {grades.dropped.length}
        {orphans.length > 0 && `, and ${orphans.length} of those no item here has (${orphans.slice(0, 12).join(", ")}${orphans.length > 12 ? ", …" : ""})`}.
      </p>
      {problem && <p role="alert" className="break-words text-err">{problem}</p>}
      <div className="flex flex-wrap items-center gap-2">
        <TextInput aria-label="More items by ItemID" className="w-56" placeholder="More items: ItemIDs" value={more} onChange={(e) => setMore(e.target.value)} />
        <TextInput aria-label="Grade" className="w-20" placeholder="Grade" value={grade} onChange={(e) => setGrade(e.target.value)} />
        <Button tone="ghost" onClick={() => setGrade(String(grades.free))}>New bag ({grades.free})</Button>
        <WithReason reason={why}>
          <Button tone="primary" disabled={!!why} onClick={() => void apply(grade.trim(), keys)}>Set grade for {keys.length} item{keys.length === 1 ? "" : "s"}</Button>
        </WithReason>
        <WithReason reason={noGrade}>
          <Button tone="ghost" disabled={!!noGrade} onClick={() => void who(Number(grade.trim()))}>Who drops it</Button>
        </WithReason>
      </div>
      {dropped && (
        <section aria-label={`Who drops grade ${dropped.grade}`} className="rounded-sm border border-line p-2">
          <header className="flex items-center gap-2 text-text-1">
            <span role="status" className="flex-1">{droppersText(dropped.grade, dropped)} <GradeName mark={markOf(names, dropped.grade)} /></span>
            <Button tone="ghost" onClick={() => setDropped(null)}>Close the list</Button>
          </header>
          {dropped.places.length > 0 && (
            <div className="max-h-[25vh] overflow-auto">
              <table className="w-full border-collapse font-mono text-2xs" data-selectable>
                <thead className="sticky top-0 bg-bg-2 text-left text-text-2">
                  <tr>{["MobID", "Monster", "Drop place", "Rate"].map((h) => <th key={h} className="px-2 py-1 font-normal">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {dropped.places.map((d) => (
                    <tr key={`${d.mob}:${d.place}`} className="border-t border-line text-text-0">
                      <td className="px-2 py-0.5">{d.mob}</td>
                      <td className="px-2 font-sans">{d.name ?? <span className="text-text-3">{dropped.named ? "not in Mobs" : "no name"}</span>}</td>
                      <td className="px-2">{d.place}</td>
                      <td className="px-2">{d.rate}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      )}
      <div className="grid max-h-[45vh] grid-cols-2 gap-2 overflow-auto">
        {grades.bags.map((b) => (
          <section key={b.grade} aria-label={`Grade ${b.grade}`} className="rounded-sm border border-line p-2">
            <header className="mb-1 flex items-center gap-2 text-text-1">
              <span className="min-w-0 flex-1">Grade {b.grade} <GradeName mark={markOf(names, b.grade)} /> · {b.items.length} item{b.items.length === 1 ? "" : "s"}</span>
              <Button tone="ghost" aria-expanded={naming === b.grade} onClick={() => setNaming((n) => (n === b.grade ? null : b.grade))}>Name</Button>
              <Button tone="ghost" disabled={busy} onClick={() => setGrade(String(b.grade))}>Into this bag</Button>
              <Button tone="ghost" disabled={busy} onClick={() => void who(b.grade)}>Monsters</Button>
              <Button tone="ghost" disabled={busy} onClick={() => void apply("0", b.items.map((i) => i.key))}>Empty</Button>
            </header>
            {naming === b.grade && archiveId !== undefined && <GradeMarkFields archiveId={archiveId} grade={b.grade} saved={markOf(names, b.grade)} readOnly={names.readOnly} />}
            {b.items.map((i) => (
              <label key={i.key} className="flex items-center gap-1.5 font-mono text-2xs text-text-0">
                <input
                  type="checkbox"
                  className="accent-gold"
                  checked={picked.has(i.key)}
                  onChange={(e) => setPicked((p) => { const next = new Set(p); if (e.target.checked) next.add(i.key); else next.delete(i.key); return next; })}
                />
                {i.key} <span className="truncate font-sans">{i.name}</span>
              </label>
            ))}
          </section>
        ))}
      </div>
    </div>
  );
}
