// The review's "Every field of a record": what becomes of each in the new format, with the rows it is so in
// (faredWords.ts). Closed until asked for: the lists above it say what is not kept; this says the rest is.

import { fateHint, fateWord, faredLoses, faredRows, faredSummary, type FieldFared } from "./faredWords";

export function FieldsFared({ fields }: { fields: readonly FieldFared[] }) {
  if (fields.length === 0) return null;
  return (
    <details className="rounded-sm border border-line text-xs">
      <summary className="cursor-pointer px-2 py-1.5 text-text-1">
        <span className="font-semibold text-text-0">Every field of a record</span>: {faredSummary(fields)}
      </summary>
      <div className="max-h-[min(300px,36vh)] overflow-auto border-t border-line" tabIndex={0} role="group" aria-label="Every field of a record in the new format">
        <table className="w-full border-separate border-spacing-0">
          <thead>
            <tr className="text-left text-text-2">
              <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1 font-normal">Field</th>
              <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1 font-normal">In the new format</th>
              <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1 font-normal">Rows</th>
            </tr>
          </thead>
          <tbody data-selectable>
            {fields.map((f) => (
              <tr key={f.what}>
                <th scope="row" className="border-b border-line px-2 py-1 text-left font-normal wrap-anywhere text-text-0">{f.what}</th>
                <td className={`border-b border-line px-2 py-1 whitespace-nowrap ${faredLoses(f) ? "font-semibold text-warn" : "text-text-1"}`} title={fateHint(f.fate)}>{fateWord(f.fate)}</td>
                <td className="border-b border-line px-2 py-1 text-text-1">{faredRows(f)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}
