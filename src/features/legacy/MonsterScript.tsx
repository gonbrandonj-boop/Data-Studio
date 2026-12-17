// "Save the server's script (monster.sql)…" of an old server's monsters: what the script does and what is odd in
// the table, before the file is written. `ep8`: the table is Episode 8's monsters, whose own file holds what the server's
// tables do; of it there is the script of everything only. The studio runs nothing. Loads in its own chunk.
import { useEffect, useMemo, useState } from "react";
import { Save } from "lucide-react";
import { api, errorMessage, type Issue } from "../../lib/api";
import { databasesOf, goToMonster, monsterExApi, readSetups, type Script, type ScriptForm, type With } from "../../lib/legacy/monsterExApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { CHOICE_ROW } from "./OperationUI";
import { CATCH_UP, isNothing, removedText, scriptText } from "./monsterWords";

const FORMS: [ScriptForm, string, string][] = [
  ["changes", "Only what changed", "The monsters and drop places that differ. It all runs, or none of it."],
  ["everything", "Everything", "Both tables anew, as shStudio writes them, but as one transaction: it all runs, or none of it."],
  ["shStudio", "Everything, exactly shStudio's file", "The same bytes as shStudio's monster.sql, without a transaction: a script that stops halfway leaves both tables half filled, and where there is no PS_GameDefs it empties Mobs and MobItems of the database the window is in."],
];
const EP8: [ScriptForm, string, string] = ["everything", "Everything", "Both tables anew from DBMonsterData.SData, with your unsaved changes. It all runs, or none of it."];
const ISSUES = 200;

export default function MonsterScript({ tableId, ep8, onClose }: { tableId: number; ep8: boolean; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const [form, setForm] = useState<ScriptForm>(ep8 ? "everything" : "changes");
  const [earlier, setEarlier] = useState<string | null>(null);
  const [script, setScript] = useState<Script | null>(null);
  const [issues, setIssues] = useState<Issue[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const own = useApp((s) => s.tables[tableId]?.archiveId ?? 0);
  // A script of everything is held against the first connected database, the own client's before another's.
  const beside = databasesOf(useSetups(), own)[0];
  const [client, index] = form === "changes" || ep8 || !beside ? [null, 0] : [beside.clientId, beside.index];
  const database = useMemo<With | null>(() => (client === null ? null : { kind: "database", clientId: client, index }), [client, index]);
  useEffect(() => void readSetups().catch((e: unknown) => setProblem(errorMessage(e))), []);
  useEffect(() => {
    let live = true;
    setScript(null);
    setProblem(null);
    monsterExApi.script(tableId, form, earlier, null, database).then((s) => live && setScript(s), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, form, earlier, database]);
  useEffect(() => {
    if (ep8) return; // its checks are the client's, which the server's tables do not go by
    let live = true;
    api.tableValidate(tableId).then((all) => live && setIssues(all), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, ep8]);

  const pickEarlier = async () => {
    const path = await api.pickFile("The file the server has now", ["sdata"], "SData files");
    if (path) setEarlier(path);
  };
  const save = async () => {
    const path = await api.saveFile("Save the server's script", "monster.sql", ["sql"], "SQL script");
    if (!path) return;
    setSaving(true);
    try {
      await monsterExApi.script(tableId, form, earlier, path, database);
      toast("ok", `The script is in ${path}. Nothing was sent to a database`);
      onClose();
    } catch (e) {
      setProblem(errorMessage(e));
      setSaving(false);
    }
  };
  const go = (row: number) => {
    onClose();
    goToMonster(tableId, row).catch((e: unknown) => toast("error", errorMessage(e)));
  };
  const why = saving ? "Writing the script…" : !script ? (problem ? "The script cannot be made" : "Reading the table…") : form === "changes" && isNothing(script) ? "Nothing differs" : null;

  return (
    <Modal
      title="The server's script"
      width={640}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Close</Button>
          <WithReason reason={why}>
            <Button tone="primary" icon={Save} disabled={why !== null} onClick={() => void save()}>Save as…</Button>
          </WithReason>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm text-text-1">
        <p>For SQL Server: the tables Mobs and MobItems. The studio only writes the file; you run it on the database yourself.</p>
        <fieldset className="flex flex-col gap-2">
          <legend className="sr-only">What the script holds</legend>
          {(ep8 ? [EP8] : FORMS).map(([key, name, hint]) => (
            <label key={key} className={CHOICE_ROW}>
              <input type="radio" name="monster-script" checked={form === key} disabled={saving} onChange={() => setForm(key)} />
              <span>
                <span className="font-medium text-text-0">{name}</span>
                <span className="block text-xs text-text-2">{hint}</span>
              </span>
            </label>
          ))}
        </fieldset>
        {form === "changes" && (
          <div className="flex items-center gap-2 text-xs">
            <span className="min-w-0 flex-1 truncate" title={earlier ?? undefined}>Since {earlier ?? "this table was opened"}</span>
            {earlier && <Button tone="ghost" disabled={saving} onClick={() => setEarlier(null)}>As opened</Button>}
            <Button disabled={saving} onClick={() => void pickEarlier()} title="Another monsterEx.SData, as the server has it now">Another file…</Button>
          </div>
        )}
        {form === "changes" && !earlier && <p className="text-xs text-text-2">{CATCH_UP}</p>}
        <div role="status" aria-live="polite" className="flex flex-col gap-1.5">
          {!script && !problem && <p>Reading the table…</p>}
          {script && <p className={form === "changes" ? "text-text-0" : "text-warn"}>{scriptText(form, script)}</p>}
          {script && script.counts.removed.length > 0 && <p className="max-h-24 overflow-y-auto text-xs text-warn" data-selectable>Removed: {removedText(script.counts.removed)}</p>}
          {script?.notes.slice(0, ep8 ? undefined : 5).map((n) => <p key={n} className="text-xs text-warn">{n}</p>)}
        </div>
        {problem && <p role="alert" className="break-words text-err">{problem}</p>}
        {issues.length > 0 && (
          <section aria-label="Look at these first" className="flex flex-col gap-1">
            <h3 className="text-sm font-medium text-text-0">Look at these first ({issues.length.toLocaleString("en-US")})</h3>
            <ul className="max-h-48 overflow-y-auto rounded-sm border border-line bg-bg-1 text-xs">
              {issues.slice(0, ISSUES).map((i, n) => {
                const row = i.path[1];
                const tone = i.severity === "error" ? "text-err" : "text-text-1";
                return (
                  <li key={n} className="border-b border-line last:border-b-0">
                    {typeof row === "number" ? <button type="button" className={`w-full px-3 py-1.5 text-left hover:bg-bg-3 ${tone}`} onClick={() => go(row)}>{i.message}</button> : <p className={`px-3 py-1.5 ${tone}`}>{i.message}</p>}
                  </li>
                );
              })}
            </ul>
            {issues.length > ISSUES && <p className="text-xs text-text-2">The first {ISSUES}. Validate lists them all.</p>}
          </section>
        )}
      </div>
    </Modal>
  );
}
