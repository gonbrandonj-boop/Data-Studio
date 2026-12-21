// "Clone" in Quick edit: a copy of the record shown, named, as one undo step. As a new row with the next free number
// where the list has one; an item whose type is full (the official clients' types are) is written over a row of the
// type that looks unused, which the user chooses. The table decides and checks everything (session/create.rs,
// session/copy_over.rs); the copy is then the record shown.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type GridView, type NewRowPlan, type RowView, type TableState } from "../lib/api";
import { useApp } from "../stores/app";
import type { Thing } from "../features/table/newRowWords";
import { track } from "../features/table/pending";
import { seenAt } from "../features/table/seen";
import { cloneName, cloneOf, cloneWhere, OVER_WORDS, overWords, SERVER_WORDS } from "./cloneRules";
import { rowKey } from "./quickFields";
import { Button } from "./ui/primitives";

const BOX = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-0 px-2 font-mono text-text-0 focus:border-gold/70 focus:outline-none";

export default function QuickClone({ tableId, list, thing, view, row, name, onDone, onClose }: {
  tableId: number;
  list: string;
  thing: Thing;
  /** The read the record shown is of: the copy is of the row at its place in that read. */
  view: GridView;
  row: RowView;
  name: string;
  /** The copy's place in the list. */
  onDone: (row: number) => void;
  onClose: () => void;
}) {
  const [plan, setPlan] = useState<NewRowPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [typed, setTyped] = useState(() => cloneName(name));
  const [over, setOver] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  // An item's copy is of its own type: the type is in its key.
  const like = thing === "item" ? (rowKey(view, row) ?? undefined) : undefined;
  useEffect(() => {
    let live = true;
    api.tableNewRowPlan(tableId, [list], like).then(
      (p) => live && setPlan(p),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, list, like, view.tableRevision]);
  const said = plan ? cloneOf(thing, plan, row.index, like) : null;
  const target = said?.way === "over" ? (said.rows.find((s) => s.row === over) ?? said.rows[0]!) : null;
  const create = async () => {
    if (!said || said.way === "none" || busy) return;
    if (!typed.trim()) return setError("Give the copy a name.");
    setBusy(true);
    setError(null);
    try {
      const seen = seenAt(view);
      const made = await track(
        tableId,
        target
          ? invoke<{ state: TableState; value: number }>("table_copy_over", { tableId, list: [list], from: row.index, to: target.row, key: target.key, name: typed.trim(), seen })
          : api.tableCreateRow(tableId, [list], { like, copy: row.index, name: typed.trim() }, seen),
      );
      useApp.getState().setTableState(tableId, made.state);
      useApp.getState().toast("ok", `${typed.trim()} was made as ${target ? `${target.key >> 8}:${target.key & 255}, over ${(target.name ?? "").trim() || "a row with no name"}` : said.way === "new" ? said.id : ""}. Undo takes it back.`);
      onDone(made.value);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <form
      aria-label="Clone this record"
      className="mt-2 flex flex-col gap-1.5 rounded-sm border border-line-strong bg-bg-2 p-2 text-xs"
      onSubmit={(e) => (e.preventDefault(), void create())}
      onKeyDown={(e) => {
        // Escape closes this, not Quick edit; the record's own keys (Alt+arrows, Ctrl+Enter) are not for the copy's form.
        e.stopPropagation();
        if (e.key === "Escape") onClose();
      }}
    >
      {!said && !error && <p className="text-text-1">Reading the next free number…</p>}
      {said?.way === "none" && <p className="text-text-1">{said.why}</p>}
      {said?.way === "new" && <p className="text-text-1">A copy of every value of this {thing}, as <span className="font-mono text-text-0">{said.id}</span>. {cloneWhere(thing)}</p>}
      {said?.way === "over" && target && (
        <>
          <p className="text-text-1">{OVER_WORDS}</p>
          <label className="flex items-center gap-2">
            <span className="w-36 shrink-0 text-text-1">Write it over</span>
            <select aria-label="The row the copy is written over" value={target.row} onChange={(e) => setOver(Number(e.target.value))} className={BOX}>
              {said.rows.map((s) => <option key={s.row} value={s.row}>{overWords(s)}</option>)}
            </select>
          </label>
        </>
      )}
      {said && said.way !== "none" && (
        <>
          <label className="flex items-center gap-2">
            <span className="w-36 shrink-0 text-text-1">The copy's name</span>
            <input autoFocus aria-label="The copy's name" value={typed} spellCheck={false} onChange={(e) => setTyped(e.target.value)} className={BOX} />
          </label>
          <p className="text-text-2">{SERVER_WORDS}</p>
        </>
      )}
      {error && <p role="alert" className="break-words text-err">{error}</p>}
      <div className="flex justify-end gap-1.5">
        <Button tone="ghost" onClick={onClose}>Cancel</Button>
        <Button tone="primary" disabled={busy || !said || said.way === "none"} onClick={() => void create()}>{target ? `Copy over ${target.key >> 8}:${target.key & 255}` : "Create the copy"}</Button>
      </div>
    </form>
  );
}
