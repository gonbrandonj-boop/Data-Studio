// The boxes of the effect editor: a number shows in the player as it is typed, a key's time once it is done.

import { useState } from "react";
import { cx } from "../../components/ui/primitives";
import type { EditRecord } from "./edits.ts";
import { flagged, numberOf, type FieldOf } from "./fields.ts";

const BOX = "h-7 min-w-0 rounded-sm border bg-bg-2 px-2 text-sm text-text-0 focus:outline-none";

/** `waits`: the value is taken with Enter or on leaving the box, not while it is typed. */
export function NumberBox({ label, value, whole = false, waits = false, className, onValue }: { label: string; value: number | null; whole?: boolean; waits?: boolean; className?: string; onValue: (value: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  const typed = text === null ? null : numberOf(text, whole);
  const wrong = text !== null && typed === null;
  const done = () => {
    if (waits && typed !== null && typed !== value) onValue(typed);
    setText(null);
  };
  return (
    <input
      aria-label={label}
      aria-invalid={wrong || undefined}
      title={wrong ? (whole ? "A whole number goes here" : "A number goes here") : undefined}
      inputMode="decimal"
      className={cx(BOX, "font-mono tabular", wrong ? "border-err/70 focus:border-err" : "border-line-strong focus:border-gold/70", className)}
      value={text ?? value ?? ""}
      placeholder={value === null ? "no number" : undefined}
      onFocus={(e) => e.target.select()}
      onChange={(e) => {
        setText(e.target.value);
        const n = numberOf(e.target.value, whole);
        if (!waits && n !== null && n !== value) onValue(n);
      }}
      onBlur={done}
      onKeyDown={(e) => e.key === "Enter" && done()}
    />
  );
}

export function Choice({ label, value, options, onValue }: { label: string; value: number; options: [number, string][]; onValue: (value: number) => void }) {
  const known = options.some(([n]) => n === value);
  return (
    <select aria-label={label} className={cx(BOX, "w-full border-line-strong px-1.5 focus:border-gold/70")} value={value} onChange={(e) => onValue(Number(e.target.value))}>
      {!known && <option value={value}>{value} (not known)</option>}
      {options.map(([n, name]) => (
        <option key={n} value={n}>
          {name}
        </option>
      ))}
    </select>
  );
}

/** A value of `record`: one box, a choice, a tick, or three of them for x, y and z. `own`: the record as the file has it. */
export function FieldRow({ of, record, own, onValue }: { of: FieldOf; record: EditRecord; own: EditRecord; onValue: (field: keyof EditRecord, value: number | number[], mark: string) => void }) {
  const { field, label, kind, at } = of;
  const held = record[field] as number | (number | null)[] | null;
  const list = Array.isArray(held) && at === undefined;
  const values: (number | null)[] = !Array.isArray(held) ? [held] : at === undefined ? held : [held[at]!];
  const put = (i: number, value: number) => {
    const next = !Array.isArray(held) ? value : (held.map((v, k) => (k === (at ?? i) ? value : v)) as number[]);
    onValue(field, next, `${field}.${at ?? i}`);
  };
  const box = (value: number | null, i: number) => {
    const name = list ? `${label}, ${"xyz"[i]}` : label;
    if (of.options) return <Choice key={i} label={name} value={value ?? 0} options={of.options} onValue={(n) => put(i, n)} />;
    if (kind === "flag")
      return (
        <label key={i} className="flex h-7 items-center gap-1.5 text-xs text-text-2">
          <input type="checkbox" aria-label={name} checked={value !== 0} onChange={(e) => put(i, flagged(e.target.checked, [own[field] as number | number[]].flat()[at ?? i]))} />
          {list && "xyz"[i]}
        </label>
      );
    return <NumberBox key={i} label={name} value={value} whole={kind === "whole"} className="w-full" onValue={(n) => put(i, n)} />;
  };
  return (
    <div className="grid grid-cols-[150px_minmax(0,1fr)] items-center gap-x-3 gap-y-0.5">
      <span className="text-xs text-text-1">{label}</span>
      <div className="flex items-center gap-1.5">
        {values.map(box)}
        {of.unit && <span className="shrink-0 text-2xs text-text-3">{of.unit}</span>}
      </div>
      {of.hint && <span className="col-start-2 text-2xs text-text-3">{of.hint}</span>}
    </div>
  );
}
