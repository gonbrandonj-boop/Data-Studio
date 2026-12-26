// "Clone" in Quick edit: the values typed for the copy beside its name, and the copy as the table would make it: every
// value that is not the original's, before and after (session/clone_preview.rs). Shown, nothing is written.
import { useRef } from "react";
import type { ClonePreview, ColumnView } from "../lib/api";
import type { Thing } from "../features/table/newRowWords";
import { columnWords, copiedLine, looksWords, MOST_CHANGES, MOST_EXTRAS, replacedLine, sameNameLine, type Extra } from "./cloneRules";
import type { QuickField } from "./quickFields";
import { Button } from "./ui/primitives";

const BOX = "h-7 min-w-0 rounded-sm border border-line-strong bg-bg-0 px-2 font-mono text-text-0 focus:border-gold/70 focus:outline-none";

export function CloneExtras({ fields, extras, onChange }: { fields: QuickField[]; extras: Extra[]; onChange: (next: Extra[]) => void }) {
  const set = (at: number, part: Partial<Extra>) => onChange(extras.map((e, i) => (i === at ? { ...e, ...part } : e)));
  const add = useRef<HTMLDivElement>(null);
  /** Another field for a line: its box takes that field's value, unless something else was typed there. */
  const choose = (at: number, key: string) => {
    const was = fields.find((f) => f.key === extras[at]?.key);
    const typed = extras[at]?.text ?? "";
    const kept = typed !== "" && typed !== (was?.text ?? "");
    set(at, { key, text: kept ? typed : (fields.find((f) => f.key === key)?.text ?? "") });
  };
  /** The line goes; the keyboard stays in the form (the removed button had it). */
  const remove = (at: number) => {
    onChange(extras.filter((_, i) => i !== at));
    // After the line is gone: "A value…" is off while the form is full.
    window.setTimeout(() => add.current?.querySelector("button")?.focus(), 0);
  };
  return (
    <fieldset className="flex flex-col gap-1">
      <legend className="text-text-1">Also change in the copy</legend>
      {extras.map((e, at) => {
        const field = fields.find((f) => f.key === e.key);
        return (
          <div key={at} className="flex items-center gap-1.5">
            <select aria-label={`Value ${at + 1} to change`} value={e.key} className={`${BOX} w-36 shrink-0`} onChange={(ev) => choose(at, ev.target.value)}>
              <option value="">Choose a value…</option>
              {fields.map((f) => <option key={f.key} value={f.key}>{f.title}</option>)}
            </select>
            <input aria-label={field ? `The copy's ${field.title}` : `Value ${at + 1}`} value={e.text} disabled={!field} spellCheck={false} title={field ? `The original has ${field.text || "nothing"}${field.says ? ` (${field.says})` : ""}` : undefined} className={`${BOX} flex-1`} onChange={(ev) => set(at, { text: ev.target.value })} />
            <Button tone="ghost" className="h-6 text-xs" aria-label={`Leave ${field?.title ?? `value ${at + 1}`} as the original has it`} onClick={() => remove(at)}>×</Button>
          </div>
        );
      })}
      <div ref={add}>
        <Button className="h-6 text-xs" disabled={extras.length >= MOST_EXTRAS} title={extras.length >= MOST_EXTRAS ? `${MOST_EXTRAS} values at most here: change the others on the copy itself` : undefined} onClick={() => onChange([...extras, { key: "", text: "" }])}>A value…</Button>
      </div>
    </fieldset>
  );
}

export function ClonePreviewTable({ thing, columns, preview, reading, over }: {
  thing: Thing;
  columns: ColumnView[];
  preview: ClonePreview | null;
  reading: boolean;
  /** The row the copy is written over, in words; absent: a new row. */
  over?: string;
}) {
  // One short line that stays in the page is what is read out; the table under it is there to be read.
  const status = (
    <p role="status" aria-live="polite" className={preview ? "text-text-1" : "text-text-2"}>
      {preview ? `What the copy changes: ${preview.changes.length} ${preview.changes.length === 1 ? "value" : "values"}` : reading ? "Reading what the copy would be…" : ""}
    </p>
  );
  if (!preview) return status;
  const named = sameNameLine(thing, preview);
  const replaced = replacedLine(preview, over ?? "The row");
  const shown = preview.changes.slice(0, MOST_CHANGES);
  return (
    <div className="flex flex-col gap-1">
      {status}
      <table aria-label="What the copy changes" className="w-full table-fixed border-collapse text-left">
        <thead>
          <tr className="text-2xs text-text-2">
            <th scope="col" className="w-2/5 font-normal">Value</th>
            <th scope="col" className="font-normal">Original</th>
            <th scope="col" className="font-normal">Copy</th>
          </tr>
        </thead>
        <tbody>
          {shown.map((c) => (
            <tr key={`${c.inside ?? ""}/${c.column}`} className="border-t border-line align-top">
              <th scope="row" className="truncate pr-1 font-normal text-text-1" title={c.column}>{columnWords(columns, c, thing)}</th>
              <td className="break-words pr-1 font-mono text-text-2">{c.before || "(empty)"}</td>
              <td className="break-words font-mono text-text-0">{c.after || "(empty)"}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {preview.changes.length > shown.length && <p className="text-text-2">And {preview.changes.length - shown.length} more of the same kind.</p>}
      {replaced && <p className="text-text-1">{replaced}</p>}
      <p className="text-text-2">{copiedLine(preview)} {looksWords(thing)}</p>
      {named && <p className="text-warn">{named}</p>}
    </div>
  );
}
