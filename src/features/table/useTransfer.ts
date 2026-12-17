import { createElement, lazy, Suspense, useState, type ReactNode } from "react";
import { api, type ColumnView, type SortKey, type Step, type TableInfo } from "../../lib/api";
import type { Scope } from "./ExportDialog";
import { spansOf, type Bounds, type Selection } from "./selection";
import type { Run } from "./useChange";

// Each dialog loads when first opened: they stay out of the startup chunk (halves.test.ts).
const ImportDialog = lazy(() => import("./ImportDialog").then((m) => ({ default: m.ImportDialog })));
const ExportDialog = lazy(() => import("./ExportDialog").then((m) => ({ default: m.ExportDialog })));
const loading = (name: string) => createElement("div", { role: "dialog", "aria-busy": "true", "aria-label": `Loading ${name}` });

/** The Import… and Export… dialogs: `layer` goes in the editor's tree. */
export function useTransfer(a: {
  info: TableInfo;
  path: Step[];
  filter: string;
  sort: SortKey[];
  display: number[];
  total: number;
  count: number;
  sel: Selection | null;
  bounds: Bounds;
  names: () => string | undefined;
  columns: ColumnView[];
  identityField: string | null;
  protectedFields: string[] | null;
  busy: boolean;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
}): { openImport: () => void; openExport: () => void; layer: ReactNode } {
  const { info, path, filter, sort, display, total, count, sel, bounds, columns, identityField, busy, run, toast } = a;
  const [open, setOpen] = useState<{ kind: "import"; file: string } | { kind: "export" } | null>(null);
  const close = () => setOpen(null);
  const selected = sel?.mode === "rows" ? spansOf(sel, bounds) : [];
  const counts: Partial<Record<Scope, number>> = { all: count, ...(filter ? { filtered: total } : {}), ...(selected.length ? { selected: selected.reduce((n, s) => n + s.rows, 0) } : {}) };
  const layer =
    open?.kind === "import"
      ? createElement(Suspense, { fallback: loading("Import") }, createElement(ImportDialog, { info, path, file: open.file, columns, identityField, keys: a.protectedFields ?? [], busy, run, toast, onClose: close }))
      : open?.kind === "export"
        ? createElement(Suspense, { fallback: loading("Export") }, createElement(ExportDialog, { tableId: info.tableId, title: info.title, path, filter, sort, display, counts, spans: () => selected, names: a.names, toast, onClose: close }))
        : null;
  return {
    openImport: () => void api.pickFile("Import into this list", ["csv", "tsv", "txt", "SData"], "CSV, TSV or an Episode 8 language file").then((file) => file && setOpen({ kind: "import", file })),
    openExport: () => setOpen({ kind: "export" }),
    layer,
  };
}
