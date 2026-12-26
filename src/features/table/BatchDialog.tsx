import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { api, errorMessage, isCommandError, type ColumnView, type Step } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { ChangeSample } from "./ChangeSample";
import { columnName } from "./common";
import { previewApi, previewKey, previewLine, type BatchPreview } from "./batchPreview";
import { alike, anyCaseOf, applyMany, partOf, ready, replaceOp, sameRows, wordsOf, type Part } from "./batchMany";
import { BatchTables } from "./BatchTables";
import { namesChanged } from "./ownNames";
import { scalable } from "./scale";
import type { Run } from "./useChange";
import { mustSee, type Seen } from "./seen";

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";
const NameInText = lazy(() => import("./NameInText"));
const ScaleDialog = lazy(() => import("./ScaleDialog"));

/** An operation refused because its rows are found by other names now stays typed for the list's next Batch edit (never
 *  another list's, whose columns may share a key). */
const kept = new Map<string, { column: string; op: string }>();
const selectAgain = (refused: string) => `${refused} Close this dialog, select the rows again and open Batch edit again: the operation stays typed there.`;

export default function BatchDialog({
  columns,
  count,
  busy,
  tableId,
  path,
  filter,
  rowIndexes,
  names,
  seen,
  run,
  toast,
  onClose,
  materials = false,
  start,
  title,
}: {
  /** The columns a batch may change: never one that identifies the rows. */
  columns: ColumnView[];
  count: number;
  /** A change is running: Apply waits (a second click would apply the operation twice). */
  busy: boolean;
  tableId: number;
  path: Step[];
  /** The list's filter, which can also choose the rows of the other tables. */
  filter: string;
  rowIndexes: (names?: string, at?: Seen) => Promise<number[]>;
  /** The read of the table the rows shown are of (`useGrid`). */
  seen: () => Seen | undefined;
  /** The names the selected rows were found by (`GridView.names`). */
  names: string | undefined;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  onClose: () => void;
  /** Opened for the enchant material names at once (the row menu). */
  materials?: boolean;
  /** The column and operation the dialog opens on ("Find and replace", Ctrl+H). */
  start?: { column: string; op: string };
  /** The dialog's title when it is not "Batch edit N rows". */
  title?: string;
}) {
  const key = JSON.stringify([tableId, path]);
  const was = kept.get(key);
  const [column, setColumn] = useState(start && columns.some((x) => x.key === start.column) ? start.column : was && columns.some((x) => x.key === was.column) ? was.column : (columns[0]?.key ?? ""));
  const [op, setOp] = useState(start?.op ?? was?.op ?? "=");
  const [by] = useState(names); // as the dialog opened
  const c = columns.find((x) => x.key === column);
  const words = wordsOf(op);
  const anyCase = anyCaseOf(op);
  const typed = words ? words[0] !== "" : op.trim().length >= 2;
  const tables = useApp((s) => s.tables);
  const own = tables[tableId];
  const others = own ? alike(Object.values(tables), own, path) : [];
  const [ticked, setTicked] = useState<ReadonlySet<number>>(new Set());
  const [found, setFound] = useState(false);
  const also = others.filter((t) => ticked.has(t.tableId)).map((t) => t.tableId);
  const choice = previewKey(column, op) + JSON.stringify([also, found]);
  const [plan, setPlan] = useState<{ choice: string; said: BatchPreview | string; rows?: number[]; parts?: Part[] } | null>(null);
  const [again, setAgain] = useState(0); // after a refused Apply: what it would change now
  const latest = useRef(0);
  const readOnce = useRef(false); // the rows are read again once, not with every letter typed after the refusal
  useEffect(() => {
    const id = ++latest.current;
    if (!column || !typed) return;
    const timer = setTimeout(() => {
      const show = (said: BatchPreview | string, rows?: number[], parts?: Part[]) => id === latest.current && setPlan({ choice, said, rows, parts });
      const stale = (e: { code: string }) => {
        if (e.code !== "names_changed") return false;
        if (!readOnce.current) namesChanged(e);
        return (readOnce.current = true);
      };
      const revision = own?.state.revision ?? -1; // the rows are those of this state, or Apply is refused
      rowIndexes(by)
        .then(async (rows) => {
          const said = await previewApi(tableId, path, rows, column, op);
          show(said, rows, also.length ? [{ tableId, rows, revision, said }, ...(await Promise.all(also.map((t) => partOf(t, path, found ? filter : "", column, op))))] : undefined);
        })
        .catch((e: unknown) => show(isCommandError(e) && stale(e) ? selectAgain(e.message) : errorMessage(e)));
    }, 200);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [choice, again]);
  useEffect(() => () => void latest.current++, []);
  const said = typed && plan?.choice === choice ? plan.said : null;
  const preview = typeof said === "object" ? said : null;
  const parts = said ? (plan?.parts ?? null) : null;
  const apply = async () => {
    const ok = await run(async () => {
      try {
        if (parts) {
          const done = await applyMany(parts, path, column, op);
          for (const d of done) if (d.tableId !== tableId) useApp.getState().setTableState(d.tableId, d.state);
          const rows = done.reduce((n, d) => n + d.value, 0);
          toast("ok", `${column}: changed ${formatCount(rows)} rows in ${done.length} ${done.length === 1 ? "table" : "tables"} (one undo step)`);
          return done.find((d) => d.tableId === tableId)?.state;
        }
        // The rows are named and changed on one read of the table: Rust refuses both once other rows may be there.
        const at = mustSee(seen());
        const r = await api.tableBatch(tableId, path, sameRows(plan?.rows ?? [], await rowIndexes(by, at)), column, op, at);
        toast("ok", `${column}: changed ${formatCount(r.value)} rows (one undo step)`);
        return r.state;
      } catch (e) {
        // This dialog's rows are the ones shown before; Apply again would be refused again.
        throw isCommandError(e) && e.code === "names_changed" ? { ...e, message: selectAgain(e.message) } : e;
      }
    });
    if (!ok) {
      setAgain((n) => n + 1);
      return void (by !== undefined && kept.set(key, { column, op })); // rows found by names
    }
    kept.delete(key);
    onClose();
  };
  // An item's enchant material (record20, item.ts) has a name to put in its description.
  const [naming, setNaming] = useState(materials);
  const hasNames = ["record20", "description"].every((k) => columns.some((x) => x.key === k));
  // Several number columns times one percent, with a level range and recipes (ScaleDialog.tsx).
  const [scaling, setScaling] = useState(false);
  const hasNumbers = scalable(columns).length > 0;
  if (scaling) return <Suspense fallback={null}><ScaleDialog columns={columns} count={count} busy={busy} tableId={tableId} path={path} rowIndexes={rowIndexes} names={by} seen={seen} run={run} toast={toast} onClose={onClose} onBack={() => setScaling(false)} /></Suspense>;
  if (naming) return <Suspense fallback={null}><NameInText count={count} busy={busy} tableId={tableId} path={path} rowIndexes={(at) => rowIndexes(by, at)} seen={seen} run={run} toast={toast} onClose={onClose} /></Suspense>;
  const text = c && ["utf8", "codePage"].includes(c.kind);
  const numeric = c && ["integer", "float", "bool"].includes(c.kind);
  return (
    <Modal
      title={title ?? `Batch edit ${formatCount(count)} ${count === 1 ? "row" : "rows"}`}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button tone="primary" disabled={busy || (also.length ? !parts || !ready(parts) : !preview?.changes)} onClick={() => void apply()}>
            Apply
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        {(hasNames || hasNumbers) && (
          <div className="flex flex-wrap gap-2">
            {hasNumbers && <Button onClick={() => setScaling(true)} title="Several number columns times one percent, with a level range and recipes">Scale several columns…</Button>}
            {hasNames && <Button onClick={() => setNaming(true)}>Enchant material names in descriptions…</Button>}
          </div>
        )}
        <label className="flex flex-col gap-1">
          <span className="font-medium text-text-1">Column</span>
          <select
            className={SELECT}
            value={column}
            onChange={(e) => setColumn(e.target.value)}
          >
            {columns.map((x) => (
              <option key={x.key} value={x.key}>
                {columnName(x)}, {x.ty}
              </option>
            ))}
          </select>
        </label>
        {(text || words) && (
          <label className="flex flex-col gap-1">
            <span className="font-medium text-text-1">Change</span>
            <select className={SELECT} value={words ? "replace" : "set"} onChange={(e) => setOp(e.target.value === "replace" ? replaceOp("", "") : "=")}>
              <option value="set">Set the whole text</option>
              <option value="replace">Find and replace in the text</option>
            </select>
          </label>
        )}
        {words ? (
          <div className="flex gap-2">
            <label className="flex flex-1 flex-col gap-1">
              <span className="font-medium text-text-1">Find</span>
              <TextInput value={words[0]} onChange={(e) => setOp(replaceOp(e.target.value, words[1], anyCase))} autoFocus />
            </label>
            <label className="flex flex-1 flex-col gap-1">
              <span className="font-medium text-text-1">Replace with</span>
              <TextInput value={words[1]} onChange={(e) => setOp(replaceOp(words[0], e.target.value, anyCase))} />
            </label>
            <label className="flex shrink-0 items-center gap-1.5 self-end whitespace-nowrap pb-1.5 text-text-1" title="Off: “wolf” also finds “Wolf” and “WOLF”. What is put in is always as typed.">
              <input type="checkbox" checked={!anyCase} onChange={(e) => setOp(replaceOp(words[0], words[1], !e.target.checked))} />
              Case as typed
            </label>
          </div>
        ) : (
          <label className="flex flex-col gap-1">
            <span className="font-medium text-text-1">Operation</span>
            <TextInput value={op} onChange={(e) => setOp(e.target.value)} placeholder={numeric ? "=60, +5, -1, *1.1" : "=new text"} autoFocus />
          </label>
        )}
        <p className="text-text-2">
          {words
            ? `Every place the text is found in the column, ${anyCase ? "in upper or lower case" : "upper and lower case as typed"}. Rows without it stay as they are.`
            : numeric
            ? "=value sets it, +n and -n add, *f scales (whole-number columns round). Each value must stay in its column's range; if one does not, nothing changes."
            : "=text sets the same text on every selected row."}
        </p>
        {typeof said === "string" && <p className="text-err" role="alert">{said}</p>}
        {typed && typeof said !== "string" && <p className="text-text-1" aria-live="polite">{preview ? previewLine(preview) : "Reading what would change…"}</p>}
        {!!preview?.changes && <ChangeSample sample={preview.sample} />}
        {others.length > 0 && (
          <BatchTables
            tables={others}
            ticked={ticked}
            onTick={(id, on) => setTicked((t) => new Set(on ? [...t, id] : [...t].filter((x) => x !== id)))}
            filter={filter}
            found={found}
            onFound={setFound}
            parts={parts}
          />
        )}
      </div>
    </Modal>
  );
}
