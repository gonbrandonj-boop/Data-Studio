// A text typed in place in the map tab's Water window (a frame's name, a colour's bytes): handed on once, on Enter or
// on leaving the field, when it is not the text shown. Escape puts the layout's own back. NumberCell's rules, for text.

import { useEffect, useRef, useState } from "react";
import { TextInput } from "../../../components/ui/primitives";

export interface TextCellProps {
  label: string;
  /** The text shown. */
  value: string;
  /** Off while an edit is on its way, and when there is nothing to edit. */
  disabled: boolean;
  /** Hands the text on; false: it was not taken. A text not taken stays in the field, marked, to be put right;
   *  Escape puts the layout's own back. */
  onCommit: (text: string) => void | boolean;
  className?: string;
  placeholder?: string;
}

export function TextCell({ label, value, disabled, onCommit, className = "h-7 min-w-0 flex-1 font-mono text-xs", placeholder }: TextCellProps) {
  const [text, setText] = useState(value);
  // The text just handed on. The edit turns the field off, which takes the keyboard from it: leaving the field that
  // way must not hand the same text on a second time.
  const sent = useRef<string | null>(null);
  // Escape was pressed on something typed: leaving the field after it hands nothing on.
  const left = useRef(false);
  // The text that was not taken: it stays in the field, and is not handed on again until it is typed over.
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    sent.current = null;
    setRefused(null);
    setText(value);
  }, [value]);
  // The edit ended and the value is what it was: the text was refused. It stays, marked, so nothing typed is lost.
  useEffect(() => {
    if (disabled || sent.current === null) return;
    setRefused(sent.current);
    sent.current = null;
  }, [disabled, value]);
  const keep = () => {
    if (left.current) return void (left.current = false);
    if (text === value || text === sent.current || text === refused) return;
    sent.current = text;
    if (onCommit(text) !== false) return;
    sent.current = null;
    setRefused(text);
  };
  const back = () => {
    left.current = true;
    setRefused(null);
    setText(value);
  };
  const typed = (next: string) => {
    left.current = false;
    setRefused(null);
    setText(next);
  };
  return <TextInput aria-label={label} title={refused !== null && refused === text ? `${label}: not kept as typed. Put it right, or press Escape for what the layout holds.` : label} aria-invalid={refused !== null && refused === text ? true : undefined} value={text} disabled={disabled} placeholder={placeholder} spellCheck={false} className={className} onChange={(e) => typed(e.target.value)} onBlur={keep} onKeyDown={(e) => (e.key === "Enter" ? keep() : e.key === "Escape" && text !== value && (e.stopPropagation(), back()))} />;
}
