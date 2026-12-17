import type { BatchPreview } from "./batchPreview";

/** The first values a change would write, old and new. */
export function ChangeSample({ sample }: { sample: BatchPreview["sample"] }) {
  return (
    <div className="max-h-48 overflow-auto rounded-sm border border-line" tabIndex={0} role="region" aria-label="The first changes">
      <table className="w-full font-mono">
        <thead>
          <tr>{["Row", "Old", "New"].map((h) => <th key={h} className="px-2 py-1 text-left font-semibold text-text-1">{h}</th>)}</tr>
        </thead>
        <tbody>
          {sample.map((s) => (
            <tr key={s.row}>
              <td className="tabular px-2 py-0.5 text-text-3">{s.row}</td>
              <td className="px-2 py-0.5 text-text-2">{s.old}</td>
              <td className="px-2 py-0.5 text-text-0">{s.new}{s.new === s.old && <span className="text-text-3"> (shown the same, stored differently)</span>}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
