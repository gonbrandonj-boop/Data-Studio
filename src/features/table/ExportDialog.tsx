import { useState } from "react";
import { api, errorMessage, type SortKey, type Step, type TableFormat } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { namesChanged } from "./ownNames";
import { exportName } from "./transfer";

export type Scope = "all" | "filtered" | "selected";

/** Writes the rows of one scope as CSV or TSV, the columns as shown and in view order. */
export function ExportDialog({ tableId, title, path, filter, sort, display, counts, spans, names, toast, onClose }: {
  tableId: number;
  title: string;
  path: Step[];
  filter: string;
  sort: SortKey[];
  display: number[];
  /** Rows per scope; a missing scope is not offered. */
  counts: Partial<Record<Scope, number>>;
  spans: () => { top: number; rows: number }[];
  /** The names the rows shown were found by. */
  names: () => string | undefined;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  onClose: () => void;
}) {
  const [scope, setScope] = useState<Scope>("all");
  const [format, setFormat] = useState<TableFormat>("csv");
  const [found] = useState(names); // as the dialog opened: the grid behind it can be read again
  const [working, setWorking] = useState(false);
  const label: Record<Scope, string> = { all: "All rows", filtered: "Filtered rows", selected: "Selected rows" };
  const go = async () => {
    const file = await api.saveFile("Export this list", exportName(title, path, format), [format], { csv: "CSV (UTF-8)", tsv: "Tab-separated values" }[format]);
    if (!file) return;
    setWorking(true);
    try {
      const [rowsOf, picked, by] = [scope === "all" ? "" : filter, scope === "selected" ? spans() : null, scope === "selected" ? found : undefined];
      const n = await api.tableExport(tableId, path, rowsOf, sort, file, display, picked, format, by);
      toast("ok", `Exported ${formatCount(n)} rows to ${file}`);
      onClose();
    } catch (e) {
      toast("error", errorMessage(e));
      if (namesChanged(e)) return onClose(); // the rows are to be looked at
      setWorking(false);
    }
  };
  return (
    <Modal
      title="Export this list"
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={working} onClick={() => void go()}>Export</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        <fieldset className="flex flex-col gap-1">
          <legend className="mb-1 text-text-2">Rows</legend>
          {(Object.keys(counts) as Scope[]).map((s) => (
            <label key={s} className="flex items-center gap-2">
              <input type="radio" name="scope" checked={scope === s} onChange={() => setScope(s)} />
              {label[s]} ({formatCount(counts[s]!)})
            </label>
          ))}
        </fieldset>
        <fieldset className="flex gap-4">
          <legend className="mb-1 text-text-2">Format</legend>
          {(["csv", "tsv"] as const).map((f) => (
            <label key={f} className="flex items-center gap-2">
              <input type="radio" name="format" checked={format === f} onChange={() => setFormat(f)} />
              {f.toUpperCase()}
            </label>
          ))}
        </fieldset>
        <p className="text-text-3">
          Columns: the {formatCount(display.length)} shown, in view order.
        </p>
      </div>
    </Modal>
  );
}
