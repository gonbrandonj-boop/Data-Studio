// The row of filter chips under the toolbar, and the "Add a filter" popover (opened by the Filter button, or by a
// column's "Filter…" with `adding` set to its key).

import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import type { ColumnView } from "../../lib/api";
import { Button, TextInput, cx } from "../../components/ui/primitives";
import { columnName } from "./common";
import { chipColumn, chipError, chipLabel, isEdited, opsFor, type Chip } from "./filters";

interface FilterChipsProps {
  columns: ColumnView[];
  chips: Chip[];
  setChips: (c: Chip[]) => void;
  /** null: closed; "": open with no column chosen; a key: open on that column. */
  adding: string | null;
  setAdding: (key: string | null) => void;
}

const OP_NAMES: Record<Chip["op"], string> = {
  contains: "contains", not: "does not contain", equals: "is", startsWith: "starts with", empty: "is empty", notEmpty: "is not empty",
  eq: "=", gt: "above", lt: "below", between: "between", in: "is one of", isNot: "is not",
};
const NO_VALUE = ["empty", "notEmpty"];
const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none";

export function FilterChips({ columns, chips, setChips, adding, setAdding }: FilterChipsProps) {
  const known = new Map(columns.map((c) => [c.key.toLowerCase(), c]));
  return (
    <div className="relative flex flex-wrap items-center gap-1.5 border-b border-line px-3 py-1.5 text-xs">
      {chips.length === 0 && <span className="text-text-3">No filters</span>}
      {chips.map((c, i) => {
        const gone = !isEdited(c) && !known.has(chipColumn(c));
        const label = chipLabel({ ...c, key: known.get(c.key.toLowerCase())?.title ?? c.key });
        return (
          <span
            key={i}
            title={gone ? `No column ${c.key} in this list` : undefined}
            className={cx("flex items-center gap-1 rounded-sm border border-gold/50 bg-gold/10 py-0.5 pr-1 pl-2 text-text-0", gone && "text-text-3 line-through")}
          >
            {label}
            <button type="button" aria-label={`Remove filter ${label}`} className="text-text-3 hover:text-text-0" onClick={() => setChips(chips.filter((_, j) => j !== i))}>
              <X size={11} />
            </button>
          </span>
        );
      })}
      {chips.length > 0 && (
        <button type="button" className="text-text-3 underline hover:text-text-0" onClick={() => setChips([])}>
          Clear all
        </button>
      )}
      {adding !== null && <AddFilter key={adding} columns={columns} first={adding} onAdd={(c) => (setChips([...chips, c]), setAdding(null))} onClose={() => setAdding(null)} />}
    </div>
  );
}

function AddFilter({ columns, first, onAdd, onClose }: { columns: ColumnView[]; first: string; onAdd: (c: Chip) => void; onClose: () => void }) {
  const usable = columns.filter((c) => opsFor(c.kind).length > 0);
  const [key, setKey] = useState(usable.some((c) => c.key === first) ? first : "");
  const [op, setOp] = useState<Chip["op"] | "">("");
  const [value, setValue] = useState("");
  const [value2, setValue2] = useState("");
  const panel = useRef<HTMLDivElement>(null);
  const ops = opsFor(columns.find((c) => c.key === key)?.kind ?? "list");
  const chosen = op && ops.includes(op) ? op : (ops[0] ?? "");
  const draft: Chip | null = key && chosen ? { key, op: chosen, value, value2 } : null;
  const error = draft && chipError(draft);
  const add = () => draft && !error && onAdd(draft);
  useEffect(() => panel.current?.querySelector<HTMLElement>("select")?.focus(), []);
  useEffect(() => {
    const down = (e: MouseEvent) => {
      const t = e.target as Element;
      if (!panel.current?.contains(t) && !t.closest?.("[data-filter-button]")) onClose();
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, [onClose]);
  return (
    <div
      ref={panel}
      role="dialog"
      aria-label="Add a filter"
      onKeyDown={(e) => {
        if (e.key === "Escape") (e.stopPropagation(), onClose());
        else if (e.key === "Enter" && (e.target as Element).tagName !== "BUTTON") (e.preventDefault(), add());
      }}
      className="absolute top-full left-3 z-30 mt-1 flex w-[420px] flex-col gap-2 rounded-md border border-line-strong bg-bg-1 p-3 float-shadow"
    >
      <div className="flex gap-2">
        <select aria-label="Column" className={cx(SELECT, "min-w-0 flex-1")} value={key} onChange={(e) => setKey(e.target.value)}>
          <option value="">Choose a column…</option>
          {usable.map((c) => (
            <option key={c.key} value={c.key}>
              {columnName(c)}
            </option>
          ))}
        </select>
        {key && (
          <select aria-label="Operator" className={SELECT} value={chosen} onChange={(e) => setOp(e.target.value as Chip["op"])}>
            {ops.map((o) => (
              <option key={o} value={o}>
                {OP_NAMES[o]}
              </option>
            ))}
          </select>
        )}
      </div>
      {draft && !NO_VALUE.includes(chosen) && (
        <div className="flex items-center gap-2">
          <TextInput aria-label={chosen === "between" ? "From" : "Value"} className="min-w-0 flex-1" value={value} onChange={(e) => setValue(e.target.value)} />
          {chosen === "between" && (
            <>
              <span className="text-text-3">and</span>
              <TextInput aria-label="To" className="min-w-0 flex-1" value={value2} onChange={(e) => setValue2(e.target.value)} />
            </>
          )}
        </div>
      )}
      {error && <div className="text-warn">{error}</div>}
      <div className="flex justify-end gap-2">
        <Button tone="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button disabled={!draft || !!error} onClick={add}>
          Add
        </Button>
      </div>
    </div>
  );
}
