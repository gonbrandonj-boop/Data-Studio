// "Put a template here…" of an item table's row menu: a kept row (templates.ts) written over the item clicked, which
// keeps its type and id (session/template_over.rs). The official clients fill nearly every item type with 255 rows, so
// "Create new" has no free id there, and an unused row is the only place a template's values can go; which row that
// is, is the user's choice. Every value that would change is read first and listed before and after; the write is one
// undo step. Loaded when it is asked for.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage, type ClonePreview, type GridView, type RowView } from "../../lib/api";
import { Button, Field, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { columnWords, looksUnused } from "../../components/cloneRules";
import { kindFilter, rowKey } from "../../components/quickFields";
import { useApp } from "../../stores/app";
import { nameView } from "../record/names";
import { LOOK_AFTER_MS, MOST_SHOWN, putLine, putWhy, usedWarning } from "./putTemplateRules.ts";
import { seenAt } from "./seen";
import { readTemplates, STORED, templatesFor, type NamedTemplate } from "./templates.ts";

type Read = { view: GridView; row: RowView; key: number; of: string };
const SELECT = "h-7 w-full rounded-sm border border-line bg-bg-0 px-1.5 text-xs text-text-0";

/** The row as the grid shows it, alone, with what a template must be of to fit it. */
async function readRow(tableId: number, list: string, index: number): Promise<Read> {
  const read = await api.tableView(tableId, [list], index, 1, "", []);
  const row = read.rows[0];
  const key = row && rowKey(read, row);
  if (!row || key === null || key === undefined) throw new Error("that row is no longer in the table");
  const view = nameView(read, kindFilter(read, row));
  const plan = await api.tableNewRowPlan(tableId, [list], key);
  return { view, row: view.rows[0]!, key, of: plan.of };
}

/** `index`: the row's document index in the list `list`. */
export default function PutTemplate({ tableId, list, index, onDone, onClose }: { tableId: number; list: string; index: number; onDone: (row: number) => void; onClose: () => void }) {
  const [read, setRead] = useState<Read | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [all, setAll] = useState<NamedTemplate[]>([]);
  const [at, setAt] = useState(-1);
  const [name, setName] = useState("");
  const [looked, setLooked] = useState<{ preview: ClonePreview } | { why: string } | null>(null);
  const [busy, setBusy] = useState(false);
  /** The kept templates could not be read: none is offered, and that is not said as "none fits". */
  const [unread, setUnread] = useState(false);
  useEffect(() => {
    let live = true;
    readRow(tableId, list, index).then(
      (r) => live && setRead(r),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    try {
      setAll(readTemplates(localStorage.getItem(STORED)));
    } catch (e) {
      setError(errorMessage(e)); // a store that cannot be read is told, and nothing is offered from it
      setUnread(true);
    }
    return () => void (live = false);
  }, [tableId, list, index]);
  const fit = useMemo(() => (read ? templatesFor(all, read.of, [read.key >> 8]) : []), [all, read]);
  const chosen = fit[at] ?? null;
  const what = read ? `${read.key >> 8}:${read.key & 255} ${(read.row.name ?? "").trim() || "(no name)"}` : "";
  const why = read && !unread ? putWhy(chosen !== null, name, fit.length) : null;
  // The row as the template would make it, once the form rests: nothing is changed by the look.
  useEffect(() => {
    setLooked(null);
    if (!read || !chosen || why || unread) return;
    const over = { row: index, key: read.key };
    let live = true;
    const timer = window.setTimeout(() => {
      api.tableTemplateOverPreview(tableId, [list], chosen.row, over, name, seenAt(read.view)).then(
        (preview) => live && setLooked({ preview }),
        (e: unknown) => live && setLooked({ why: errorMessage(e) }),
      );
    }, LOOK_AFTER_MS);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `chosen` is by `at` and `fit`
  }, [read, at, fit, name, why, tableId, list, index]);
  const preview = looked && "preview" in looked ? looked.preview : null;
  const refusal = looked && "why" in looked ? looked.why : null;
  const write = async () => {
    if (!read || !chosen || !preview || busy) return;
    setBusy(true);
    setError(null);
    try {
      const made = await api.tableTemplateOver(tableId, [list], chosen.row, { row: index, key: read.key }, name, seenAt(read.view));
      const { setTableState, toast } = useApp.getState();
      setTableState(tableId, made.state);
      toast("ok", `${name.trim()} was written over ${what} from the template ${chosen.name}. One Undo takes it back.`);
      onDone(made.value);
    } catch (e) {
      setError(errorMessage(e)); // nothing was written: the form stays as it is
      setBusy(false);
    }
  };
  const warn = read ? usedWarning(what, looksUnused(read.row.name ?? null)) : null;
  const shown = preview?.changes.slice(0, MOST_SHOWN) ?? [];
  // While the row is written the window stays: what came of it, a refusal too, is told here.
  const close = () => void (busy || onClose());
  return (
    <Modal
      title="Put a template here"
      onClose={close}
      width={620}
      footer={
        <>
          <Button tone="ghost" disabled={busy} onClick={close}>Cancel</Button>
          <Button tone="primary" disabled={busy || !preview || preview.changes.length === 0} onClick={() => void write()}>Write over this row</Button>
        </>
      }
    >
      <form className="flex flex-col gap-3 text-xs" onSubmit={(e) => (e.preventDefault(), void write())}>
        {!read && !error && <p className="text-text-1">Reading the row…</p>}
        {read && (
          <>
            <p className="text-sm text-text-1">
              The values of a template are written over <span className="font-medium text-text-0">{what}</span>. The row keeps its type and id, so no number moves; every other value becomes the template&apos;s.
            </p>
            {warn && <p role="alert" className="text-warn">{warn}.</p>}
            <Field label="Template">
              <select aria-label="Template to write" className={SELECT} value={at} disabled={fit.length === 0} onChange={(e) => (setAt(Number(e.target.value)), setName((n) => n || (fit[Number(e.target.value)]?.name ?? "")))}>
                <option value={-1}>{fit.length ? "Choose a template" : unread ? "The kept templates could not be read" : "No template fits this row"}</option>
                {fit.map((t, i) => <option key={t.name} value={i}>{t.name}</option>)}
              </select>
            </Field>
            <Field label="Name of the item">
              <TextInput value={name} onChange={(e) => setName(e.target.value)} />
            </Field>
            {why && <p className="text-text-2" aria-live="polite">{why}.</p>}
            {refusal && <p role="alert" className="break-words text-err">It would be refused: {refusal}</p>}
            <p role="status" aria-live="polite" className="text-text-1">{preview ? `${putLine(preview, what)}.` : chosen && !why && !refusal ? "Reading what would change…" : ""}</p>
            {preview && shown.length > 0 && (
              <table aria-label="What the template changes" className="w-full table-fixed border-collapse text-left">
                <thead>
                  <tr className="text-2xs text-text-2">
                    <th scope="col" className="w-2/5 font-normal">Value</th>
                    <th scope="col" className="font-normal">Now</th>
                    <th scope="col" className="font-normal">With the template</th>
                  </tr>
                </thead>
                <tbody>
                  {shown.map((c) => (
                    <tr key={`${c.inside ?? ""}/${c.column}`} className="border-t border-line align-top">
                      <th scope="row" className="truncate pr-1 font-normal text-text-1" title={c.column}>{columnWords(read.view.columns, c, "item")}</th>
                      <td className="break-words pr-1 font-mono text-text-2">{c.before || "(empty)"}</td>
                      <td className="break-words font-mono text-text-0">{c.after || "(empty)"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {preview && preview.changes.length > shown.length && <p className="text-text-2">And {preview.changes.length - shown.length} more.</p>}
            {preview && preview.namedSo > 0 && <p className="text-warn">{preview.namedSo === 1 ? "Another item has" : `${preview.namedSo} other items have`} this name already.</p>}
          </>
        )}
        {error && <p role="alert" className="break-words text-err">{error}</p>}
      </form>
    </Modal>
  );
}
