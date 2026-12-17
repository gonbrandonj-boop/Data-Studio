// The damage and heal of one skill level in the old server's database: whatever columns of Skills the catalog has
// for them. Saved as a monster is (MobEditor.tsx): the statement shown, this page the one ask, Writing on, one
// transaction read back. Loads in its own chunk, from Browse.
import { useEffect, useState } from "react";
import { Database, Save } from "lucide-react";
import { dbApi, type Plan, type Skill } from "../../lib/legacy/dbApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, TextInput, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { NumberChoice } from "../record/NumberChoice";
import { saveWhy } from "./dbPairs";
import { useDbWindow } from "./useDbWindow";
import { monsterConfirm, skillChanges } from "./dbEdits";
import { DAMAGE_HINT, DAMAGE_KINDS, OVER_TIME_HINT, OVER_TIME_KINDS } from "../record/forms.ts";

/** The columns whose number is a choice, in lower case: the database may write them in any. */
const CHOICES: Record<string, { options: typeof DAMAGE_KINDS; hint: string }> = {
  damagetype: { options: DAMAGE_KINDS, hint: DAMAGE_HINT },
  timedamagetype: { options: OVER_TIME_KINDS, hint: OVER_TIME_HINT },
};

export default function SkillEditor({ archiveId, index, skill, level, onClose }: { archiveId: number; index: number; skill: number; level: number; onClose: () => void }) {
  const setup = useSetups((s) => s[archiveId]);
  const [connection] = useState(() => setup?.connections[index]);
  const [read, setRead] = useState<Skill | null>(null);
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [plan, setPlan] = useState<Plan | null>(null);
  const toast = useApp((s) => s.toast);
  const changes = read ? skillChanges(read, typed) : [];
  const unsaved = changes.length ? `${changes.length} change${changes.length === 1 ? "" : "s"} to skill ${skill} level ${level} ${changes.length === 1 ? "is" : "are"} not saved.` : null;
  const win = useDbWindow({ archiveId, index, connection, unsaved, again: () => void load(true), onClose });
  const { step, busy, problem, closed } = win;

  /** `keep`: what was typed stays, over the values the database holds now. */
  const load = async (keep = false) => {
    const s = await step("Reading the skill…", () => dbApi.skill(archiveId, index, skill, level), { keep });
    if (s) setRead(s);
    if (s && !keep) setTyped({});
  };
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per skill level
  }, [archiveId, index, skill, level]);
  const show = async () => {
    const p = await step("Making the save's statement…", () => dbApi.skillPlan(archiveId, index, skill, level, changes));
    if (p) setPlan(p);
  };
  const save = async () => {
    // The page of the statement is the one ask: this button is its yes.
    if (!plan || closed || saveWhy(plan, win.state)) return;
    const saved = await step("Saving: one transaction…", () => dbApi.skillSave(archiveId, index, skill, level, changes, plan.token), { save: true });
    setPlan(null); // after a refusal, back to the values typed
    if (!saved) return;
    toast("ok", `Skill ${skill} level ${level} saved and read back. ${saved.script ? `The script is in ${saved.script}` : `Its script was not kept: ${saved.scriptProblem}`}`);
    await load();
  };

  return win.frame(
    <Modal
      title={plan ? "The save, as it is sent" : `Skill ${skill} level ${level} in the database${read?.name ? `: ${read.name}` : ""}`}
      width={720}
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
            <WithReason reason={busy ?? closed ?? (changes.length ? null : "Change a value first")}>
              <Button tone="primary" icon={Database} onClick={() => void show()} disabled={!!busy || !!closed || !changes.length}>Show the save… ({changes.length})</Button>
            </WithReason>
          </>
        )
      }
    >
      <div className="flex flex-col gap-3 text-xs">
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
          read && (
            <>
              <p className="text-text-1">Its damage and heal (Skills), under the database's own column names. Only the values you change are written, and only to this level.</p>
              <div className="grid max-h-[45vh] grid-cols-3 gap-x-4 gap-y-1 overflow-auto rounded-sm border border-line p-2">
                {read.columns.map((c, i) => {
                  const value = typed[c.name] ?? read.values[i] ?? "";
                  const choice = CHOICES[c.name.toLowerCase()];
                  const none = read.values[i] === null ? "NULL" : undefined;
                  const type = (text: string) => setTyped((t) => ({ ...t, [c.name]: text }));
                  return (
                    <div key={c.name} className={choice ? "col-span-3 flex items-center gap-2" : "contents"}>
                      <label className="flex min-w-0 items-center justify-between gap-2 text-text-0" title={`${c.name}, ${c.kind}${choice ? `. ${choice.hint}` : ""}`}>
                        <span className="truncate">{c.name}</span>
                        {!choice && <TextInput aria-label={c.name} className="h-6 w-20 px-1 font-mono text-2xs" value={value} placeholder={none} onChange={(e) => type(e.target.value)} />}
                      </label>
                      {choice && <NumberChoice label={c.name} text={value} options={choice.options} onType={type} title={choice.hint} placeholder={none} className="studio-input h-6 rounded-sm border border-line-strong bg-bg-2 px-1 text-2xs text-text-0" />}
                    </div>
                  );
                })}
              </div>
            </>
          )
        )}
      </div>
    </Modal>,
  );
}
