// The number of a new row in the "Create new …" forms: the next free one as plain text, worked out by the backend when the
// row is made, or one typed in the box that "Choose the number myself" opens.

import type { ReactNode } from "react";
import { TextInput } from "../../components/ui/primitives";

/** `value`: the number typed, or null while the studio gives it. `why`: what is wrong with the one typed. `code`: it is a
 *  text. `place`: it is the row's place, so there is nothing to choose. */
export function RowNumber({ label, next, value, onChange, least, most, why, hint, code, place }: { label: string; next: string | null; value: string | null; onChange: (value: string | null) => void; least: number; most: number; why: string | null; hint?: ReactNode; code?: boolean; place?: boolean }) {
  return (
    <div className="flex flex-col gap-1" role="group" aria-label={label}>
      {value !== null && <span className="text-xs text-text-2">{label}</span>}
      {value === null ? (
        <span className="text-sm tabular">{next === null ? `${label}: none free` : `${label} ${next}${place ? "" : ", the next free one"}`}</span>
      ) : (
        <TextInput autoFocus type={code ? "text" : "number"} aria-label={label} aria-invalid={why !== null} min={least} max={most} maxLength={code ? most : undefined} value={value} onChange={(e) => onChange(e.target.value)} />
      )}
      {value !== null && (
        <span className={`text-2xs ${why ? "text-err" : "text-text-3"}`} aria-live="polite">
          {why ?? (code ? "This one is free" : `${least} to ${most}: this one is free`)}
        </span>
      )}
      {hint && <span className="text-2xs text-text-3">{hint}</span>}
      {next !== null && !place && (
        <button type="button" className="min-h-6 self-start text-2xs text-gold hover:underline" onClick={() => onChange(value === null ? next : null)}>
          {value === null ? (code ? "Choose the code myself" : "Choose the number myself") : "Use the next free one"}
        </button>
      )}
    </div>
  );
}
