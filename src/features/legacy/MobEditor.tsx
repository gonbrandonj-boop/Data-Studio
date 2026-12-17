// A monster of the old server's database: its own values in Mobs (HP, stats, defense,
// resistances, AI, vision, attacks, XP and gold, quest item: whatever columns the catalog has) and its drop places 1 to
// 9 in MobItems, grade and rate, Set and Clear. Saved as a client table's values are: every statement shown, this page
// the one ask, Writing on, one transaction read back. Loads in its own chunk, from Browse.
import { useEffect, useState } from "react";
import { Database, Save } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { dbApi, type Monster, type Plan } from "../../lib/legacy/dbApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, TextInput, WithReason, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { GradeName } from "../table/GradeName";
import { markOf } from "../table/gradeBags";
import { useGradeNames } from "../table/gradeMarks";
import { placeOf, saveWhy } from "./dbPairs";
import { useDbWindow } from "./useDbWindow";
import { connectionText, STATE_LABEL } from "./setup";
import { bagText, gradesOf } from "./dropRules";
import { editable, monsterConfirm, monsterEdits, type TypedDrop } from "./dbEdits";

/** The items of a grade named beside its drop place. */
const NAMED = 6;
const CELL = "h-6 w-24 px-1 font-mono text-2xs";

export default function MobEditor({ archiveId, index: first, mob, drops: only = false, onClose }: { archiveId: number; /** The connection it opens on. */ index: number; mob: number; /** Its drop places alone. */ drops?: boolean; onClose: () => void }) {
  const names = useGradeNames(archiveId);
  const setup = useSetups((s) => s[archiveId]);
  // The connection itself, not its place: closed by a save that failed, it must not become another database.
  const [connection, setConnection] = useState(() => setup?.connections[first]);
  const index = connection ? placeOf(setup, connection) : -1;
  const [monster, setMonster] = useState<Monster | null>(null);
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [drops, setDrops] = useState<Record<number, TypedDrop>>({});
  const [bags, setBags] = useState<Record<string, string>>({});
  const [plan, setPlan] = useState<Plan | null>(null);
  const toast = useApp((s) => s.toast);
  const edits = monster ? monsterEdits(monster, typed, drops) : [];
  const unsaved = edits.length ? `${edits.length} change${edits.length === 1 ? "" : "s"} to monster ${mob} in ${connection?.database} ${edits.length === 1 ? "is" : "are"} not saved.` : null;
  const win = useDbWindow({ archiveId, index, connection, unsaved, again: () => void load(true), onClose });
  const { step, busy, problem, closed } = win;

  /** `keep`: what was typed stays, over the values the database holds now. */
  const load = async (keep = false) => {
    const m = await step("Reading the monster…", () => dbApi.monster(archiveId, index, mob), { keep });
    if (m) setMonster(m);
    if (m && !keep) (setTyped({}), setDrops({}));
  };
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per monster
  }, [archiveId, connection, mob]);
  useEffect(() => {
    if (!monster) return;
    let live = true;
    setBags({});
    for (const grade of gradesOf(monster.drops))
      dbApi.browse(archiveId, index, "Items", { column: "Grade", value: grade }, 0, NAMED).then(bagText, errorMessage).then((words) => live && setBags((b) => ({ ...b, [grade]: words })));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per monster read
  }, [archiveId, monster]);
  const change = (to: number) => {
    const go = () => (setMonster(null), setTyped({}), setDrops({}), setConnection(setup?.connections[to]));
    if (!unsaved) return go();
    useApp.getState().askConfirm({
      title: "Change the database and discard what you typed?",
      text: unsaved,
      yes: "Discard and change",
      onYes: go,
    });
  };
  const show = async () => {
    const p = await step("Making the save's statements…", () => dbApi.monsterPlan(archiveId, index, mob, edits, null));
    if (p) setPlan(p);
  };
  const save = async () => {
    // The page of statements is the one ask: this button is its yes.
    if (!plan || closed || saveWhy(plan, win.state)) return;
    const saved = await step("Saving: one transaction…", () => dbApi.monsterSave(archiveId, index, mob, edits, plan.token), { save: true });
    // Back to the values after a refusal: the next plan reads the connection's state again.
    if (!saved) return setPlan(null);
    toast("ok", `Monster ${mob}: ${saved.rows} statement${saved.rows === 1 ? "" : "s"} saved and read back. ${saved.script ? `The script is in ${saved.script}` : `Its script was not kept: ${saved.scriptProblem}`}`);
    setPlan(null);
    await load();
  };
  const setDrop = (place: number, part: "grade" | "rate", value: string, was: { grade: string | null; rate: string | null }) =>
    setDrops((d) => {
      const now = d[place];
      const base = now && now !== "clear" ? now : { grade: was.grade ?? "", rate: was.rate ?? "" };
      return { ...d, [place]: { ...base, [part]: value } };
    });

  return win.frame(
    <Modal
      title={plan ? "The save, statement by statement" : `Monster ${mob}${only ? "'s drops" : ""} in the database`}
      width={860}
      onClose={win.close}
      footer={
        plan ? (
          <>
            <Button tone="ghost" onClick={() => setPlan(null)} disabled={!!busy}>Back</Button>
            <WithReason reason={busy ?? closed ?? saveWhy(plan, win.state)}>
              <Button tone="primary" icon={Save} onClick={() => void save()} disabled={!!busy || !!closed || !!saveWhy(plan, win.state)}>Save into {plan.database}</Button>
            </WithReason>
          </>
        ) : (
          <>
            <Button tone="ghost" onClick={win.close}>Close</Button>
            <WithReason reason={busy ?? closed ?? (edits.length ? null : "Change a value or a drop place first")}>
              <Button tone="primary" icon={Database} onClick={() => void show()} disabled={!!busy || !!closed || !edits.length}>Show the save… ({edits.length})</Button>
            </WithReason>
          </>
        )
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        {!plan && (
          <select aria-label="Connection" className="h-7 min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0" value={index} disabled={!!busy} onChange={(e) => change(Number(e.target.value))}>
            {(setup?.connections ?? []).flatMap((c, i) => (c.state !== "offline" || i === index ? [<option key={i} value={i}>{connectionText(c)} · {STATE_LABEL[c.state]}</option>] : []))}
          </select>
        )}
        {win.note}
        {win.writing}
        {busy && <p aria-live="polite" className="text-text-1">{busy}</p>}
        {problem && <p role="alert" className="break-words whitespace-pre-wrap text-err">{problem}</p>}
        {plan ? (
          <>
            <pre className="max-h-[40vh] overflow-auto rounded-sm border border-line bg-bg-0 p-2 font-mono text-2xs whitespace-pre-wrap text-text-0" data-selectable>
              {plan.statements.join("\n")}
            </pre>
            <p className="text-text-2">{saveWhy(plan, win.state) ?? monsterConfirm(plan)}</p>
          </>
        ) : (
          monster && (
            <>
              {!only && <>
              <h3 className="text-text-1">Its values (Mobs). A value the client's monster file holds too differs from it afterwards: Database on that table brings it in.</h3>
              <div className="grid max-h-[32vh] grid-cols-3 gap-x-4 gap-y-1 overflow-auto rounded-sm border border-line p-2">
                {monster.columns.map((c, i) => (
                  <label key={c.name} className="flex items-center justify-between gap-2 text-text-0" title={c.kind}>
                    <span className="truncate">{c.name}</span>
                    <TextInput
                      aria-label={c.name}
                      className={CELL}
                      disabled={!editable(c)}
                      value={typed[c.name] ?? monster.values[i] ?? ""}
                      placeholder={monster.values[i] === null ? "NULL" : undefined}
                      onChange={(e) => setTyped((t) => ({ ...t, [c.name]: e.target.value }))}
                    />
                  </label>
                ))}
              </div>
              </>}
              <h3 className="text-text-1">Its drops (MobItems): the grade is a bag of items; grade 0 drops nothing. Rates are as the database keeps them.</h3>
              <table className="border-collapse font-mono text-2xs">
                <thead className="text-left text-text-2">
                  <tr>{["Place", "Grade", "Rate", "Items of the grade", ""].map((h) => <th key={h} className="px-2 py-1 font-normal">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {monster.drops.map((d) => {
                    const t = drops[d.place];
                    const cleared = t === "clear";
                    const shown = t && t !== "clear" ? t : { grade: cleared ? "0" : (d.grade ?? ""), rate: cleared ? "0" : (d.rate ?? "") };
                    return (
                      <tr key={d.place} className={cx("border-t border-line text-text-0", cleared && "text-text-3")}>
                        <td className="px-2">{d.place}{d.grade === null && <span className="font-sans text-text-3"> (no row)</span>}</td>
                        {(["grade", "rate"] as const).map((part) => (
                          <td key={part} className="px-2 py-0.5 whitespace-nowrap">
                            <TextInput aria-label={`Place ${d.place} ${part}`} className={CELL} disabled={cleared} value={shown[part]} onChange={(e) => setDrop(d.place, part, e.target.value, d)} />
                            {part === "grade" && <span className="ml-1 inline-flex max-w-40 font-sans"><GradeName mark={markOf(names, shown.grade)} /></span>}
                          </td>
                        ))}
                        <td className="px-2 font-sans text-text-1">{shown.grade === d.grade ? bags[shown.grade] : ""}</td>
                        <td className="px-2">
                          {cleared || t ? (
                            <Button tone="ghost" onClick={() => setDrops((x) => Object.fromEntries(Object.entries(x).filter(([p]) => Number(p) !== d.place)))}>Keep as read</Button>
                          ) : (
                            <WithReason reason={d.grade === null ? "This place has no row: it is empty already" : d.grade === "0" && d.rate === "0" ? "Empty already" : null}>
                              <Button tone="ghost" disabled={d.grade === null || (d.grade === "0" && d.rate === "0")} onClick={() => setDrops((x) => ({ ...x, [d.place]: "clear" }))}>Clear</Button>
                            </WithReason>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </>
          )
        )}
      </div>
    </Modal>,
  );
}
