// A number of the selected row, always open for typing. Enter or leaving the field saves it through the editor's queue. A
// value that is refused stays in the field with the reason; one whose field goes away is kept in a toast (draft.ts).

import { useEffect, useId, useRef, useState, type RefObject } from "react";
import type { CellView, ColumnView } from "../../lib/api";
import { useApp } from "../../stores/app";
import { cx, TextInput } from "../../components/ui/primitives";
import { notApplied } from "../table/autoSave";
import { checkNumber } from "../table/numbers";
import { answered, done, typed, unsent, type Draft, type Save } from "./draft";

/** The fields that hold typed text which is not saved. `save`: saves it now, or keeps it and takes the focus. */
export interface Drafts { open: RefObject<Map<string, () => Promise<boolean>>>; changed: () => void }

export function MapField(p: {
  label: string;
  /** The label is for screen readers only. */
  bare?: boolean;
  column: ColumnView;
  cell: CellView;
  /** Goes up when `cell` was read again. */
  revision: number;
  /** No change came after that. */
  fresh: boolean;
  drafts: Drafts;
  /** Saves to the row as it is shown now. */
  save: Save;
  /** Enter and Escape leave the field, as they leave a cell of the grid. */
  leave: () => void;
  className?: string;
}) {
  const { label, column, cell, revision, drafts } = p, id = useId();
  const [draft, setDraft] = useState<Draft | null>(null);
  const now = useRef<Draft | null>(null), box = useRef<HTMLInputElement>(null), latest = useRef(p);
  /** The last text on its way to the table; what was sent before it is written first (behindSave). */
  const sent = useRef<{ text: string; done: Promise<boolean> } | null>(null), closed = useRef(false);
  latest.current = p;

  const put = (d: Draft | null) => {
    now.current = d;
    setDraft(d);
    if (d && !d.saved) drafts.open.current.set(id, () => save());
    else drafts.open.current.delete(id);
    drafts.changed();
  };
  const left = () => unsent(now.current, { cell: latest.current.cell.text, fresh: latest.current.fresh, sent: sent.current?.text ?? null });
  /** `again`: also a text that was refused before. */
  const save = async (again = false): Promise<boolean> => {
    const d = now.current;
    if (!d || d.saved) return true;
    if (d.text === sent.current?.text) return sent.current.done;
    if (left() === null) return put(null), true;
    if (checkNumber(column.ty, d.text) !== null || (d.problem !== null && !again)) {
      box.current?.closest("details")?.setAttribute("open", ""); // a field in a closed "More" takes no focus
      return box.current?.focus(), false;
    }
    const mine = { text: d.text, done: Promise.resolve(false) };
    sent.current = mine;
    mine.done = d.save(d.text).then((refused) => {
      const last = sent.current === mine;
      if (last) sent.current = null;
      if (!closed.current) put(answered(now.current, mine.text, refused, last));
      else if (last && refused && !refused.kept) useApp.getState().toast("error", `${label}: ${notApplied(mine.text)}`, true);
      return !refused;
    });
    return mine.done;
  };
  useEffect(() => {
    if (now.current?.saved) put(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [revision]);
  useEffect(() => {
    const input = box.current, open = drafts.open.current;
    return () => {
      if (input?.isConnected) return; // StrictMode runs this once with the field still on the page
      const text = left();
      closed.current = true;
      now.current = null;
      open.delete(id);
      drafts.changed();
      if (text !== null) useApp.getState().toast("warn", `${label}: the field closed. ${notApplied(text)}`, true);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <label className={cx("flex min-w-0 flex-col gap-1", p.className)} title={column.note || undefined}>
      <span className={p.bare ? "sr-only" : "text-xs text-text-2"}>{label}</span>
      <TextInput
        ref={box}
        className={cx("w-full min-w-0 font-mono", draft?.problem && "border-err! focus:border-err!")}
        value={draft?.text ?? cell.text}
        aria-invalid={!!draft?.problem}
        aria-describedby={draft?.problem ? `${id}-problem` : undefined}
        onChange={(e) => put(typed(now.current, e.target.value, checkNumber(column.ty, e.target.value), cell.text, p.save))}
        onBlur={() => now.current?.problem === null && void save()}
        onKeyDown={(e) => {
          if (e.key === "Enter") void save(true).then((ok) => ok && done(now.current) && document.activeElement === box.current && p.leave());
          else if (e.key === "Escape") put(null), p.leave();
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
      {draft?.problem && <span id={`${id}-problem`} className={cx("text-2xs wrap-anywhere text-err", p.bare && "w-44 self-end text-right")}>{draft.problem}</span>}
    </label>
  );
}
