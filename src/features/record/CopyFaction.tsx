// "Copy the other faction…" of a kill status record: every value that differs, shown before it is taken. The values
// go into the record's draft, so nothing is written before Apply, and Apply is one undo step.

import { useEffect, useState } from "react";
import { Button } from "../../components/ui/primitives";
import { api, errorMessage, type GridView, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { SIDES, differences } from "./factionDiff.ts";
import { idOf, lockReason, pathOf, type Form } from "./FormFields";
import { keyOf } from "./form.ts";

const LEVELS: Step[] = ["levels"];
/** As many as the form reads of a list (RecordEditor.tsx `NESTED`). */
const MOST = 100;

export default function CopyFaction({ form, list, onClose, announce }: { form: Form; list: Step[]; onClose: () => void; announce: (text: string) => void }) {
  const [other, setOther] = useState<{ row: number; view: GridView } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const { tableId, row, load } = form;
  const from = 1 - row;
  const revision = useApp((s) => s.tables[tableId]?.state.revision);
  const levels = form.views.get(keyOf(LEVELS));
  useEffect(() => {
    if (!levels) load(LEVELS);
  }, [levels, load]);
  useEffect(() => {
    let live = true;
    setProblem(null);
    api.tableView(tableId, [...list, from, ...LEVELS], 0, MOST, "", []).then((view) => live && setOther({ row, view }), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, from, row, revision]); // eslint-disable-line react-hooks/exhaustive-deps -- `list` is the record's own

  const [mine, theirs] = [SIDES[row] ?? "this faction", SIDES[from] ?? "the other faction"];
  const found = levels && other?.row === row ? differences(levels, other.view, form.get) : null;
  const why = problem ?? (found && "why" in found ? found.why : null);
  const changes = found && "changes" in found ? found.changes : [];
  const locked = changes.map((c) => lockReason(form, pathOf(c.field.at[0]!))).find((x) => x !== null) ?? null;
  const take = () => {
    for (const c of changes) form.type(c.field, c.next);
    announce(`${changes.length} values of ${theirs} are in the form, not applied yet`);
    onClose();
  };
  return (
    <section aria-label={`Copy ${theirs} over ${mine}`} className="my-3 rounded-sm border border-line bg-bg-1 p-3 text-sm">
      <p role="status" className="text-text-1">
        {why ?? (!found ? `Reading ${theirs}…` : changes.length === 0 ? `${mine} and ${theirs} are the same: nothing to copy.` : `${changes.length} ${changes.length === 1 ? "value" : "values"} of ${mine} would become ${theirs}'s. ${theirs} stays as it is. Nothing is written before you press Apply.`)}
      </p>
      {changes.length > 0 && (
        <div className="mt-2 max-h-[40vh] overflow-auto rounded-sm border border-line">
          <table className="w-full border-collapse text-xs" data-selectable>
            <thead className="sticky top-0 bg-bg-2 text-left text-text-2">
              <tr>{["Row", "Value", `${mine} now`, "Becomes"].map((h) => <th key={h} scope="col" className="px-2 py-1 font-normal">{h}</th>)}</tr>
            </thead>
            <tbody>
              {changes.map((c) => (
                <tr key={idOf(c.field)} className="border-t border-line text-text-0">
                  <td className="px-2 py-0.5 tabular">{c.level}</td><td className="px-2">{c.field.label}</td><td className="px-2 font-mono">{c.now}</td><td className="px-2 font-mono text-gold-strong">{c.next}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {locked && changes.length > 0 && <p role="alert" className="mt-2 text-xs text-warn">{locked}</p>}
      <div className="mt-2 flex gap-2">
        {changes.length > 0 && <Button tone="primary" disabled={locked !== null} onClick={take}>Take {theirs}&apos;s values</Button>}
        <Button tone="ghost" onClick={onClose}>Close</Button>
      </div>
    </section>
  );
}
