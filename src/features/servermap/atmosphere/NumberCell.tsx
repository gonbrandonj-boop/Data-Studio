// A number typed in place in one of the map tab's windows: handed on once, on Enter or on leaving the field, when it is
// a number and not the one shown. What is typed and is no number, or is a number that was not taken, stays in the
// field, marked, with the words why; Escape puts the map's number back.

import { useEffect, useRef, useState } from "react";
import { TextInput } from "../../../components/ui/primitives";
import { numberTyped } from "./atmosphere";

export interface NumberCellProps {
  label: string;
  /** The number shown; null: none, and the field starts empty. */
  value: number | null;
  /** Off while an edit is on its way, and when there is nothing to edit. */
  disabled: boolean;
  /** Hands the number on; false: it was not taken. A number not taken stays in the field, marked, to be put right. */
  onCommit: (v: number) => void | boolean;
  className?: string;
}

const same = (a: number, b: number) => Math.fround(a) === Math.fround(b);

export function NumberCell({ label, value, disabled, onCommit, className = "h-7 w-20 font-mono text-xs" }: NumberCellProps) {
  const shown = value === null ? "" : String(value);
  const [text, setText] = useState(shown);
  // The number just handed on. The edit turns the field off, which takes the keyboard from it: leaving the field that
  // way must not hand the same number on a second time.
  const sent = useRef<number | null>(null);
  // Escape was pressed on something typed: it drops that (and is not the window's Escape, which closes it), and
  // leaving the field after it hands nothing on.
  const left = useRef(false);
  const [bad, setBad] = useState(false);
  // The text that was a number and was not taken: it stays in the field, and is not handed on again as it is.
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    sent.current = null;
    setText(shown);
    setBad(false);
    setRefused(null);
  }, [shown]);
  // The edit ended and the map's number is what it was: the one typed was refused. It stays, marked, so nothing typed
  // is lost.
  useEffect(() => {
    if (disabled || sent.current === null) return;
    sent.current = null;
    setRefused(text);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [disabled, shown]);
  const keep = () => {
    if (left.current) return void (left.current = false);
    const v = numberTyped(text);
    // Nothing typed is the map's own number again; something that is no number stays, to be put right.
    if (v === null) return text.trim() === "" ? setText(shown) : setBad(true);
    if (sent.current !== null && same(v, sent.current)) return;
    if (refused !== null && text === refused) return;
    if (value !== null && same(v, value)) return void setText(shown);
    sent.current = v;
    if (onCommit(v) !== false) return;
    sent.current = null;
    setRefused(text);
  };
  const back = () => {
    left.current = true;
    setText(shown);
    setBad(false);
    setRefused(null);
  };
  const typed = (next: string) => {
    left.current = false;
    setBad(false);
    setRefused(null);
    setText(next);
  };
  const kept = refused !== null && refused === text;
  return (
    <>
      <TextInput aria-label={label} title={label} value={text} disabled={disabled} inputMode="decimal" aria-invalid={bad || kept || undefined} className={className} onChange={(e) => typed(e.target.value)} onBlur={keep} onKeyDown={(e) => (e.key === "Enter" ? keep() : e.key === "Escape" && (bad || kept || text !== shown) && (e.stopPropagation(), back()))} />
      {bad && <span role="alert" className="text-2xs text-warn">{text.trim()} is not a number.</span>}
      {kept && <span role="alert" className="text-2xs text-warn">{text.trim()} was not kept: put it right, or press Escape.</span>}
    </>
  );
}
