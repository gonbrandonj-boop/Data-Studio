// An old client's table beside its table in the old server's database: what
// differs, value by value. "Use the database's values" brings the picked values into the table as ordinary edits, one
// Undo step, and saves nothing. "Show the save…" lists every statement a save would send, and its script in either
// dialect; with Writing on for the connection, Save asks once and runs them as one transaction, read back: any
// difference rolls it all back and the typed values stay. Loads in its own chunk.
import { lazy, Suspense, useEffect, useState } from "react";
import { Database, Download, Save } from "lucide-react";
import { api } from "../../lib/api";
import { dbApi, type Compared, type Plan } from "../../lib/legacy/dbApi";
import { pickConnection, useDbChoice } from "../../lib/legacy/dbChoice";
import { useSetups, type Engine } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, WithReason, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { connectionText, STATE_LABEL } from "./setup";
import { refreshSetup, useDbWindow } from "./useDbWindow";
import { chosenConnection, comparedText, confirmText, databaseWhy, DIALECT_LABEL, DIALECTS, onlyClientText, openConnections, pickable, pickKey, picksFor, saveWhy, scriptName } from "./dbPairs";
import { gradedText, gradePicks } from "./dbEdits";

const GradesView = lazy(() => import("./GradesView"));

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";

export default function DbSync({ tableId, archiveId, grade, onClose }: { tableId: number; archiveId: number; grade?: number; onClose: () => void }) {
  const setup = useSetups((s) => s[archiveId]);
  const open = openConnections(setup);
  const schemaId = useApp((s) => s.tables[tableId]?.schemaId ?? "");
  const waits = databaseWhy(schemaId, setup);
  const [grades, setGrades] = useState(grade !== undefined);
  const [newBag, setNewBag] = useState<number | null>(null);
  const [index, setIndex] = useState(() => chosenConnection(setup, useDbChoice.getState().pick[archiveId])?.index ?? -1);
  const [compared, setCompared] = useState<Compared | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [names, setNames] = useState(false);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [dialect, setDialect] = useState<Engine>(open.find((c) => c.index === index)?.connection.engine ?? "sqlServer");
  const toast = useApp((s) => s.toast);
  const differences = compared?.differences ?? [];
  const [marked, setMarked] = useState(0); // the items ticked or typed in Grades
  const own = setup?.connections[index];
  const unsaved = [picked.size ? `${picked.size} picked value${picked.size === 1 ? " is" : "s are"} not saved.` : "", marked ? `${marked} item${marked === 1 ? " is" : "s are"} marked in Grades and not set.` : ""].filter(Boolean).join(" ") || null;
  const win = useDbWindow({ archiveId, index, connection: own, unsaved, again: () => void reread(), onClose });
  const { step, busy, problem, closed } = win;

  /** The table's marks follow the connection chosen here. */
  const choose = (to: number) => {
    const c = setup?.connections[to];
    if (c) pickConnection(archiveId, c);
    setIndex(to);
  };
  const compare = async (keep: string[] = []) => {
    const c = await step("Reading both tables…", () => dbApi.compare(tableId, index, keep));
    if (c) (setCompared(c), setPicked(new Set()));
    return c;
  };
  /** The connection is back: what the database holds now, with the picks that still differ. */
  const reread = async () => {
    setPlan(null);
    if (!compared) return; // opened at Grades: compared once the differences are asked for
    const of = differences.filter((d) => picked.has(pickKey(d))).map((d) => d.key);
    const c = await step("Reading both tables…", () => dbApi.compare(tableId, index, of), { keep: true });
    if (!c) return;
    const still = new Set(c.differences.map(pickKey));
    setCompared(c);
    setPicked((p) => new Set([...p].filter((k) => still.has(k))));
  };
  // After a Set Grade: the grades that now differ are picked, for one save shown as any.
  // Every difference of those items is shown, however far down; a new bag is checked again at the plan.
  const graded = async (keys: string[], bag: number | null) => {
    setGrades(false);
    setNewBag(bag);
    const c = await compare(keys);
    const p = c ? gradePicks(c, keys) : new Set<string>();
    setPicked(p);
    toast("ok", gradedText(keys.length, p.size));
  };
  useEffect(() => {
    // Opened at Grades: the two tables are read only once their differences are asked for.
    setCompared(null); // another database's differences and picks are not this one's
    setPicked(new Set());
    if (!grades && index >= 0) void compare();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per connection
  }, [index]);
  // The table as the backend has it now: its edits, saved state and staged mark; and the connections, which a failed
  // save may have closed.
  const refresh = async () => {
    const s = useApp.getState();
    s.setTableInfo(await api.tableInfo(tableId));
    s.archiveChanged(archiveId);
    await refreshSetup(archiveId);
  };

  const use = async () => {
    const picks = picksFor(differences, picked, "import");
    const state = await step("Bringing the values in…", () => dbApi.import(tableId, index, picks));
    if (!state) return;
    useApp.getState().setTableState(tableId, state);
    toast("ok", `${picks.length} database value${picks.length === 1 ? "" : "s"} now in the table, as one Undo step; nothing is saved yet`);
    await compare();
  };
  const show = async (to: Engine = dialect) => {
    const p = await step("Making the save's statements…", () => dbApi.plan(tableId, index, picksFor(differences, picked, "save"), to, newBag));
    if (p) setPlan(p);
  };
  const exportScript = async () => {
    if (!plan || !compared) return;
    const path = await api.saveFile("Save the script", scriptName(compared.table, dialect), ["sql"], "SQL script");
    if (!path) return;
    const done = await step("Writing the script…", () => dbApi.planScript(tableId, index, picksFor(differences, picked, "save"), dialect, path).then(() => true));
    if (done) toast("ok", `The script is in ${path}: nothing was sent to the database`);
  };
  const save = async () => {
    // The page of statements, with its words, is the one ask: this button is its yes.
    if (!plan || closed || saveWhy(plan, win.state)) return;
    const saved = await step("Saving: the client's file into its change list, then one transaction…", () => dbApi.save(tableId, index, picksFor(differences, picked, "save"), plan.token, newBag), { save: true });
    await refresh().catch(() => undefined);
    if (!saved) return;
    const kept = saved.script ? `The script is in ${saved.script}` : `Its script was not kept: ${saved.scriptProblem}`;
    toast("ok", `${saved.rows} row${saved.rows === 1 ? "" : "s"} saved and read back${saved.staged ? "; the client's file is staged" : ""}. ${kept}`);
    setPlan(null);
    await compare();
  };

  const offered = own && closed ? [...open, { index, connection: own }] : open;
  const pickAll = (use: "import" | "save") => setPicked(new Set(pickable(differences, use, names).map(pickKey)));
  const forImport = picksFor(differences, picked, "import").length;
  const forSave = picksFor(differences, picked, "save").length;
  return win.frame(
    <Modal
      title={plan ? "The save, statement by statement" : "This table beside the database"}
      width={920}
      onClose={win.close}
      footer={
        plan ? (
          <>
            <Button tone="ghost" onClick={() => setPlan(null)} disabled={!!busy}>Back</Button>
            <select aria-label="Script dialect" className={SELECT} value={dialect} onChange={(e) => { const d = e.target.value as Engine; setDialect(d); void show(d); }}>
              {DIALECTS.map((d) => <option key={d} value={d}>{DIALECT_LABEL[d]}</option>)}
            </select>
            <Button icon={Download} onClick={() => void exportScript()} disabled={!!busy}>Export script…</Button>
            <WithReason reason={busy ?? closed ?? saveWhy(plan, win.state)}>
              <Button tone="primary" icon={Save} onClick={() => void save()} disabled={!!busy || !!closed || !!saveWhy(plan, win.state)}>Save into {plan.database}</Button>
            </WithReason>
          </>
        ) : (
          <>
            <Button tone="ghost" onClick={win.close}>Close</Button>
            {schemaId === "ITEM" && <Button onClick={() => (grades && !compared && void compare(), setGrades(!grades))} disabled={!!busy}>{grades ? "Back to the differences" : "Grades…"}</Button>}
            <WithReason reason={busy ?? closed ?? (forImport ? null : "Pick values the table can take first")}>
              <Button onClick={() => void use()} disabled={!!busy || !!closed || !forImport}>Use the database's values ({forImport})</Button>
            </WithReason>
            <WithReason reason={busy ?? closed ?? (forSave ? null : "Pick values the database can take first")}>
              <Button tone="primary" icon={Database} onClick={() => void show()} disabled={!!busy || !!closed || !forSave}>Show the save… ({forSave})</Button>
            </WithReason>
          </>
        )
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        <div className="flex flex-wrap items-center gap-2">
          <select aria-label="Connection" className={cx(SELECT, "min-w-0 flex-1")} value={index} disabled={!!busy || !!plan} onChange={(e) => choose(Number(e.target.value))}>
            {offered.map((c) => <option key={c.index} value={c.index}>{connectionText(c.connection)} · {STATE_LABEL[c.connection.state]}</option>)}
          </select>
          {win.writing}
          {!plan && (
            <WithReason reason={closed}>
              <Button onClick={() => void compare()} disabled={!!busy || !!closed}>Compare again</Button>
            </WithReason>
          )}
        </div>
        {win.note}
        {busy && <p aria-live="polite" className="text-text-1">{busy}</p>}
        {problem && <p role="alert" className="break-words whitespace-pre-wrap text-err">{problem}</p>}
        {plan ? (
          <>
            <p className="text-text-1">
              {plan.statements.length} statement{plan.statements.length === 1 ? "" : "s"}, in {DIALECT_LABEL[dialect]}'s words; each value goes as a parameter, never in the statement's text.
              {own && dialect !== own.engine && ` The save itself runs in ${DIALECT_LABEL[own.engine]}'s.`}
            </p>
            <pre className="max-h-[40vh] overflow-auto rounded-sm border border-line bg-bg-1 p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap text-text-0" data-selectable>
              {plan.statements.join("\n")}
            </pre>
            <p className="rounded-sm border border-warn/40 bg-warn/5 px-3 py-2 text-sm leading-relaxed text-text-1">{saveWhy(plan, win.state) ?? confirmText(plan)}</p>
          </>
        ) : grades ? (
          <Suspense fallback={<p aria-busy="true" className="text-text-2">Loading the grades…</p>}>
            <GradesView tableId={tableId} index={index} ask={grade} closed={!!closed} onMarked={setMarked} onSet={(keys, bag) => void graded(keys, bag)} />
          </Suspense>
        ) : (
          compared && (
            <>
              <p className="text-sm font-medium text-text-0">{comparedText(compared)}</p>
              {onlyClientText(compared) && <p className="text-text-2">{onlyClientText(compared)}</p>}
              {compared.notCompared.length > 0 && <p className="text-text-3">Not compared, the database has no column for them: {compared.notCompared.join(", ")}.</p>}
              {compared.problems.slice(0, 5).map((p) => <p key={p} className="text-warn">{p}</p>)}
              <div className="flex flex-wrap items-center gap-2">
                <label className="flex items-center gap-1.5 text-text-0">
                  <input type="checkbox" className="accent-gold" checked={names} onChange={(e) => setNames(e.target.checked)} />
                  Names too
                </label>
                <Button tone="ghost" onClick={() => pickAll("import")}>Pick all to use</Button>
                <Button tone="ghost" onClick={() => pickAll("save")}>Pick all to save</Button>
                <Button tone="ghost" onClick={() => setPicked(new Set())}>Pick none</Button>
              </div>
              {differences.length > 0 && (
                <div className="max-h-[45vh] overflow-auto rounded-sm border border-line">
                  <table className="w-full border-collapse font-mono text-2xs">
                    <thead className="sticky top-0 z-10 bg-bg-1 text-left font-sans text-xs text-text-1">
                      <tr>{["", "Key", "Name", "Column", "Client", "Database", "Note"].map((h) => <th key={h} className="px-2 py-2 font-medium">{h}</th>)}</tr>
                    </thead>
                    <tbody>
                      {differences.map((d) => {
                        const k = pickKey(d);
                        const note = [d.noImport && `Not used: ${d.noImport}`, d.noWrite && `Not saved: ${d.noWrite}`].filter(Boolean).join(". ");
                        return (
                          <tr key={k} className={cx("border-t border-line text-text-0", picked.has(k) ? "bg-[var(--tint)]" : "hover:bg-bg-3")}>
                            <td className="px-2 py-2">
                              <input
                                type="checkbox"
                                aria-label={`${d.key} ${d.column}`}
                                className="accent-gold"
                                checked={picked.has(k)}
                                disabled={!!d.noImport && !!d.noWrite}
                                onChange={(e) => setPicked((p) => { const next = new Set(p); if (e.target.checked) next.add(k); else next.delete(k); return next; })}
                              />
                            </td>
                            <td className="px-2">{d.key}</td>
                            <td className="max-w-[160px] truncate px-2" title={d.name}>{d.name}</td>
                            <td className="px-2">{d.column}</td>
                            <td className="max-w-[160px] truncate border-l border-line px-2" title={d.client}>{d.client}</td>
                            <td className="max-w-[160px] truncate border-l border-line px-2 text-gold" title={d.database}>{d.database}</td>
                            <td className="px-2 font-sans text-text-3">{note}</td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )
        )}
        {waits && !closed && <p className="text-text-2">{waits}.</p>}
      </div>
    </Modal>,
  );
}
