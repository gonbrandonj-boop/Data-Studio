// One number of what is chosen on a map's 3D page, typed in the Details panel. Enter or leaving the field keeps what
// was typed; Escape does not. What is typed stays in the field until it is kept or Escape is pressed: a text that is no
// number the file can hold stays, marked, to be put right, and a value the map refused comes back to its field. With
// many things chosen that do not share the value the field is empty and says "mixed": a number typed there is given to
// all of them. Where the value is not the one the file holds, a small arrow beside its name puts that one back.

import { useState } from "react";
import { RotateCcw } from "lucide-react";
import { cx, TextInput } from "../../components/ui/primitives";

const NOT_A_NUMBER = "Not a number: nothing was changed. Escape puts the value back";

export function TypedNumber({ label, value, mixed = false, keep, reset, resetWords }: {
  label: string;
  /** The value shown; of many that differ, "" with `mixed`. */
  value: string;
  mixed?: boolean;
  keep: (text: string) => Promise<boolean>;
  /** Puts the saved value back; left out where there is none to put back or the value is the saved one. */
  reset?: (() => void) | null;
  resetWords?: string;
}) {
  const [text, setText] = useState<string | null>(null);
  const bad = text !== null && (text.trim() === "" ? !mixed : !Number.isFinite(Math.fround(Number(text))));
  const done = () => {
    if (text === null || bad) return;
    // The number shown, typed again in any form, is no edit: the field shows a rounded value. Nothing typed over
    // "mixed" is no edit either.
    if (text.trim() !== "" && (mixed || Number(text) !== Number(value))) void keep(text).then((kept) => kept || setText((now) => now ?? text));
    setText(null);
  };
  return (
    <label className="flex min-w-0 flex-1 flex-col gap-0.5">
      <span className="flex items-center justify-between gap-1 text-2xs text-text-2">
        {label}
        {reset && (
          <button type="button" aria-label={resetWords ?? `Put ${label} back to the saved value`} title={resetWords ?? `Put ${label} back to the saved value: one edit, undone like any other`} onClick={(e) => (e.preventDefault(), reset())} className="rounded-sm text-gold hover:text-text-0 focus-visible:outline-1">
            <RotateCcw aria-hidden className="size-3" />
          </button>
        )}
      </span>
      <TextInput
        className={cx("w-full min-w-0 px-1! font-mono text-xs!", bad && "border-err! focus:border-err!")}
        inputMode="decimal"
        value={text ?? value}
        placeholder={mixed ? "mixed" : undefined}
        aria-invalid={bad}
        title={bad ? NOT_A_NUMBER : mixed ? "The things chosen differ here: a number typed is given to all of them" : undefined}
        onChange={(e) => setText(e.target.value)}
        onBlur={done}
        onKeyDown={(e) => {
          if (e.key === "Enter") done();
          else if (e.key === "Escape") setText(null);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
    </label>
  );
}
