// The other open tables of the same kind in Batch edit, and what changes in each (batchMany.ts).
import type { TableInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import type { Part } from "./batchMany";
import { CHOICE_ROW } from "../legacy/OperationUI";
import { previewLine } from "./batchPreview";
import { ChangeSample } from "./ChangeSample";

export function BatchTables({ tables, ticked, onTick, filter, found, onFound, parts }: {
  tables: TableInfo[];
  ticked: ReadonlySet<number>;
  onTick: (id: number, on: boolean) => void;
  /** The filter of the list on screen, and whether only the rows it finds change in the other tables. */
  filter: string;
  found: boolean;
  onFound: (on: boolean) => void;
  /** null while they are read. */
  parts: Part[] | null;
}) {
  const archives = useApp((s) => s.archives);
  const some = tables.some((t) => ticked.has(t.tableId));
  return (
    <fieldset className="flex flex-col gap-1.5 border-t border-line pt-3">
      <legend className="sr-only">Other open tables of this kind</legend>
      <p className="font-medium text-text-1">Also in these open tables, as one change with one Undo:</p>
      {tables.map((t) => {
        const part = ticked.has(t.tableId) ? parts?.find((p) => p.tableId === t.tableId) : undefined;
        return (
          <div key={t.tableId} className="flex flex-col gap-1">
            <label className={CHOICE_ROW}>
              <input type="checkbox" checked={ticked.has(t.tableId)} onChange={(e) => onTick(t.tableId, e.target.checked)} />
              <span className="min-w-0 break-words">
                {t.title} <span className="block font-mono text-2xs text-text-2">{t.file ?? archives[t.archiveId]?.path}</span>
              </span>
            </label>
            {part && (typeof part.said === "string" ? <p role="alert" className="text-err">{part.said}</p> : <p className="text-text-1">{part.said.rows ? previewLine(part.said) : "It has no such row."}</p>)}
            {part && typeof part.said !== "string" && part.said.changes > 0 && <ChangeSample sample={part.said.sample} />}
          </div>
        );
      })}
      {some && (
        <label className="flex items-center gap-2 text-text-1">
          In those tables
          <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0" value={found ? "found" : "all"} onChange={(e) => onFound(e.target.value === "found")}>
            <option value="all">every row</option>
            {filter && <option value="found">the rows this list&rsquo;s filter finds</option>}
          </select>
        </label>
      )}
    </fieldset>
  );
}
