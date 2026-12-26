// Properties of the table in front and of its selected row: what it is, where it is kept, whether it can be changed,
// and the row's identity and first fields. It shows; the table and its record panel edit.
import { KeyRound, Lock, Table2 } from "lucide-react";
import { useState } from "react";
import { Badge, KeyValue, SectionLabel, cx } from "../../components/ui/primitives";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { columnName } from "../table/common";
import { cellDisplay, TONE_CLASS } from "../table/record";
import { fieldsFound, firstFields } from "./rules";

/** How many of a row's values Properties shows; the record panel (Alt+Enter) has them all. */
const FIELDS = 16;

export function PropertiesPanel({ tableId }: { tableId: number }) {
  const info = useApp((s) => s.tables[tableId]);
  const selection = useApp((s) => s.tableSelection[tableId]);
  // What is typed to find one of the row's values: it stays while other rows are chosen, so one value is read down a list.
  const [asked, setAsked] = useState("");
  if (!info) return null;
  const query = asked.trim();
  const row = selection?.rows === 1 ? selection.row : undefined;
  const fields = !row || !selection ? [] : query ? fieldsFound(selection.columns, row.cells, query) : firstFields(selection.columns, selection.identityField, FIELDS);
  const facts: [string, string][] = [
    // A table with no file of its own was read from a client: from its change list, or from its files. With neither
    // on record, that is said.
    ["Kept in", info.file ?? (info.fromStaged ? "the client's change list" : info.archiveId ? "the client's files" : "not recorded")],
    ["Format", info.format],
    ["Texts read as", info.codePage],
    ...(selection ? ([["Rows in this list", formatCount(selection.count)]] as [string, string][]) : []),
    ["Unsaved changes", formatCount(info.state.unsaved)],
  ];
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <div className="flex items-center gap-2">
        <Table2 size={16} className="shrink-0 text-gold" />
        <h3 className="min-w-0 flex-1 truncate text-md font-semibold text-text-0" title={info.title}>{info.title}</h3>
        {!info.editable && <Badge tone="warn" title={info.readOnlyReason ?? undefined}>Read-only</Badge>}
      </div>
      {!info.editable && info.readOnlyReason && (
        <p className="mt-2 flex items-start gap-2 rounded-sm border border-warn/30 bg-warn/5 px-2.5 py-2 text-xs text-text-1">
          <Lock size={13} className="mt-px shrink-0 text-warn" /> {info.readOnlyReason}
        </p>
      )}
      <div className="mt-3"><KeyValue rows={facts} /></div>

      <SectionLabel className="mt-5 mb-2">Selection</SectionLabel>
      {!selection || selection.rows === 0 ? (
        <p className="text-xs text-text-2">No row selected. Select a row in the table to see its values here.</p>
      ) : selection.rows === 1 && !row ? (
        <p role="status" className="text-xs text-text-2">Reading the row…</p>
      ) : !row ? (
        <p className="text-xs text-text-1">{formatCount(selection.rows)} rows selected. Select one row to see its values.</p>
      ) : (
        <>
          <div className="mb-2 flex items-baseline gap-2">
            <span className={cx("min-w-0 flex-1 truncate text-sm font-semibold", row.namePlaceholder ? "text-text-3 italic" : "text-text-0")} data-selectable title={row.name ?? row.label}>{row.name ?? row.label}</span>
            <span className="shrink-0 font-mono text-2xs text-text-3">row {row.index}</span>
          </div>
          <input
            type="search"
            value={asked}
            onChange={(e) => setAsked(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && asked !== "" && (e.stopPropagation(), setAsked(""))}
            placeholder="Find a value"
            aria-label="Find one of this row's values by its name or by what it holds"
            className="mb-2 h-7 w-full rounded-xs border border-line bg-bg-0 px-2 text-xs text-text-0 placeholder:text-text-3"
          />
          {query && fields.length === 0 && <p role="status" className="text-xs text-text-2">No value of this row is called that or holds that.</p>}
          <dl className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
            {fields.map((i) => {
              const column = selection.columns[i]!, cell = row.cells[i];
              if (!cell) return null;
              const shown = cellDisplay(cell);
              return (
                <div key={column.key} className="contents">
                  <dt className="truncate text-text-2" title={column.note || columnName(column)}>
                    {column.title ?? column.key}
                    {column.key === selection.identityField && <KeyRound size={11} aria-label="Rows of this list are found by this value" className="ml-1 inline text-gold" />}
                  </dt>
                  <dd className={cx("truncate text-right font-mono tabular", shown.tone === "value" ? "text-text-0" : TONE_CLASS[shown.tone])} data-selectable title={cell.label ? `${shown.text} · ${cell.label}` : shown.text}>
                    {shown.text}
                    {cell.label && <span className="ml-1.5 font-sans text-text-2">{cell.label}</span>}
                  </dd>
                </div>
              );
            })}
          </dl>
          {query
            ? fields.length > 0 && <p className="mt-3 text-2xs text-text-3">{fields.length} of {selection.columns.length} values found. Escape in the box shows the first ones again.</p>
            : selection.columns.length > fields.length && <p className="mt-3 text-2xs text-text-3">The first {fields.length} of {selection.columns.length} values; the box above finds any of them. Record (Alt+Enter) in the table shows and edits them all.</p>}
        </>
      )}
      {info.notes.length > 0 && (
        <>
          <SectionLabel className="mt-5 mb-2">About this table</SectionLabel>
          <ul className="flex flex-col gap-1.5 text-xs leading-snug text-text-2">{info.notes.map((note) => <li key={note}>{note}</li>)}</ul>
        </>
      )}
    </div>
  );
}
