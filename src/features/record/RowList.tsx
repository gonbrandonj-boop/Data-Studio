// The rows of a list to choose one from, found by the table's own filter: where no list of its own kind exists (items
// have ItemList.tsx). In Compare (CompareItems.tsx), for every row that is not an item. Reads only.

import { useEffect, useId, useState } from "react";
import { api, errorMessage, type GridView, type RowView, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { formatCount } from "../../lib/format";
import { TextInput } from "../../components/ui/primitives";
import { IconSprite } from "../table/IconSprite";

/** As many matches are listed: the search narrows them. */
const SHOWN = 60;
const WAIT_MS = 160;

export function RowList({ tableId, list, label, many, onAdd }: {
  tableId: number;
  list: Step[];
  label: string;
  /** What the rows are: "monsters". */
  many: string;
  /** A row chosen: its place in the list and its name. */
  onAdd: (index: number, name: string) => void;
}) {
  const id = useId();
  const [text, setText] = useState("");
  const [found, setFound] = useState<GridView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const revision = useApp((s) => s.tablesRevision);
  const at = JSON.stringify(list);
  useEffect(() => {
    let live = true;
    // Typed text is the table's own filter: words, or a condition as its filter box takes it.
    const wait = setTimeout(() => {
      api.tableView(tableId, JSON.parse(at) as Step[], 0, SHOWN, text, []).then(
        (view) => live && (setFound(view), setError(null)),
        (e: unknown) => live && setError(errorMessage(e)),
      );
    }, WAIT_MS);
    return () => {
      live = false;
      clearTimeout(wait);
    };
  }, [tableId, at, text, revision]);
  const nameOf = (r: RowView) => r.name || r.label;

  return (
    <div className="flex flex-col gap-2">
      <TextInput aria-label={label} aria-controls={id} placeholder={`Search the ${many}: a name, or a condition as the table's filter takes it`} value={text} onChange={(e) => setText(e.target.value)} />
      {error && <p role="alert" className="text-sm text-err">{error}</p>}
      <ul id={id} aria-label={label} className="h-[min(300px,34vh)] overflow-auto rounded-sm border border-line">
        {found?.rows.map((r) => (
          <li key={r.index}>
            <button type="button" className="flex min-h-8 w-full items-center gap-2 border-b border-line px-2 py-1 text-left text-sm text-text-0 hover:bg-bg-2 focus-visible:bg-bg-2 focus-visible:outline-none" onClick={() => onAdd(r.index, nameOf(r))}>
              {r.icon && <IconSprite cell={r.icon} size={24} label="" />}
              <span className="min-w-0 flex-1 wrap-anywhere">{nameOf(r)}</span>
              <span className="shrink-0 text-xs text-text-2 tabular">Row {r.index}</span>
            </button>
          </li>
        ))}
        {found && found.rows.length === 0 && <li className="p-3 text-sm text-text-1">No {many} found.</li>}
      </ul>
      <p aria-live="polite" className="text-2xs text-text-2">
        {found ? (found.matched > found.rows.length ? `The first ${formatCount(found.rows.length)} of ${formatCount(found.matched)}: type to narrow them. ` : `${formatCount(found.matched)} found. `) : "Reading… "}
        Click one to add it.
      </p>
    </div>
  );
}
