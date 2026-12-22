// A faction's blessing levels as a ladder, over the form's own table of every value: each level with the blessing it
// needs, how far that is from the level before (a bar), what the level adds over the one before, and what is wrong with
// its place in the order (killStatus.ts). It reads the editor's draft, so it changes as the boxes below are typed in,
// and writes nothing. A level's line goes to its row below.

import { useEffect } from "react";
import { cx } from "../../components/ui/primitives";
import { keyOf } from "./form.ts";
import type { Form } from "./FormFields";
import { BLESSINGS } from "./forms.ts";
import { added, addedWords, ladderSummary, LEVELS, levelNotes, levelsOf, stepOf } from "./killStatus.ts";

const HEAD = "px-2 py-1 text-left font-normal text-text-2";

export default function BlessingLadder({ form }: { form: Form }) {
  const key = keyOf(LEVELS);
  const view = form.views.get(key);
  const failed = form.failed.get(key);
  const has = !!form.cell(LEVELS);
  const { load } = form;
  useEffect(() => {
    if (!view && failed === undefined && has) load(LEVELS);
  }, [view, failed, has, load]);
  if (!has || !view || form.query !== "") return null;
  const levels = levelsOf(LEVELS, view.rows.map((r) => r.step), form.get, BLESSINGS.length);
  const widest = Math.max(1, ...levels.map((_, i) => Math.abs(stepOf(levels, i))));
  const hidden = view.count - view.rows.length;
  return (
    <section data-group="Ladder" data-preview className="scroll-mt-2 border-b border-line py-4">
      <h3 className="mb-1 text-[15px] font-semibold text-text-0">The levels as a ladder</h3>
      <p role="status" className="mb-3 text-xs text-text-1">{ladderSummary(levels, BLESSINGS)}.{hidden > 0 ? ` The other ${hidden} levels are only in the table.` : ""}</p>
      <div className="max-h-[420px] overflow-y-auto rounded-sm border border-line">
        <table className="w-full border-collapse text-xs">
          <thead className="sticky top-0 z-[1] bg-bg-1">
            <tr>
              <th className={cx(HEAD, "w-14")}>Level</th>
              <th className={cx(HEAD, "w-28 text-right")}>Blessing needed</th>
              <th className={cx(HEAD, "w-56")}>From the level before</th>
              <th className={HEAD}>Adds over the level before</th>
            </tr>
          </thead>
          <tbody>
            {levels.map((l, i) => {
              const notes = levelNotes(levels, i, BLESSINGS);
              const step = stepOf(levels, i);
              const more = added(levels, i).filter((p) => p.by > 0);
              return (
                <tr key={String(l.step)} data-level={i} className="border-t border-line align-top">
                  <td className="px-2 py-1.5 font-mono text-text-1 tabular">{i}</td>
                  <td className="px-2 py-1.5 text-right font-mono text-text-0 tabular">{l.bless}</td>
                  <td className="px-2 py-1.5">
                    {i > 0 && (
                      <div className="flex items-center gap-2">
                        <span aria-hidden className="h-2 w-28 shrink-0 overflow-hidden rounded-full bg-bg-2">
                          <span className={cx("block h-full rounded-full", step <= 0 ? "bg-warn" : "bg-gold/70")} style={{ width: `${Math.max(2, (Math.abs(step) / widest) * 100)}%` }} />
                        </span>
                        <span className={cx("font-mono tabular", step <= 0 ? "text-warn" : "text-text-1")}>{step > 0 ? `+${step}` : step}</span>
                      </div>
                    )}
                  </td>
                  <td className="px-2 py-1.5">
                    <span className={more.length ? "text-text-0" : "text-text-3"}>{more.length ? addedWords(more, BLESSINGS) : i === 0 ? "the level without a blessing" : "nothing"}</span>
                    {notes.map((n) => <p key={n} className="pt-0.5 text-2xs text-warn">{n}</p>)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </section>
  );
}
