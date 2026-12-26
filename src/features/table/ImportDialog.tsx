import { useEffect, useRef, useState } from "react";
import { api, errorMessage, type ColumnView, type ImportPlan, type Step, type TableFormat, type TableInfo } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { Button } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { importDone, importPage, importTargets, isLanguageFile, planKey, textsGoTo, whyNotApply } from "./transfer";
import type { Run } from "./useChange";

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";

/** Previews the file (nothing changes), then applies exactly the plan on screen: Apply waits while the choices differ from it. */
export function ImportDialog({ info, path, file, columns, identityField, keys, busy, run, toast, onClose }: {
  info: TableInfo;
  path: Step[];
  file: string;
  columns: ColumnView[];
  identityField: string | null;
  /** The fields that identify the list's rows. */
  keys: string[];
  /** A change is running: Apply waits (a second click would apply twice; `run` refuses it too). */
  busy: boolean;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  onClose: () => void;
}) {
  const { tableId } = info;
  const [format, setFormat] = useState<TableFormat>(/\.csv$/i.test(file) ? "csv" : "tsv");
  const [header, setHeader] = useState<boolean | null>(null); // null: detected by the plan
  const [mapping, setMapping] = useState<(string | null)[] | null>(null); // null: columns by name
  const [shown, setShown] = useState<{ key: string; plan: ImportPlan } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [add, setAdd] = useState(false);
  const key = planKey({ format, header, mapping, add });
  const [refusal, setRefusal] = useState<{ plan: ImportPlan; reason: string } | null>(null); // the plan the engine refused, and why
  const [again, setAgain] = useState(0); // bumped after a refusal: plan again with the same choices
  const latest = useRef(0);
  useEffect(() => {
    const id = ++latest.current;
    const timer = setTimeout(() => {
      api.tableImportPlan(tableId, path, file, format, header, mapping, add).then(
        (plan) => id === latest.current && (setShown({ key, plan }), setError(null)),
        (e) => id === latest.current && setError(errorMessage(e)),
      );
    }, 150);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, again]);

  const plan = shown?.plan;
  const page = plan ? importPage(plan) : null;
  const texts = isLanguageFile(file);
  const targets = importTargets(columns, identityField, keys);
  const mapped = mapping ?? plan?.columns.map((c) => c.target) ?? [];
  const why = whyNotApply({ plan: plan ?? null, planKey: shown?.key ?? null, choicesKey: key, error, busy, refused: !!plan && refusal?.plan === plan });
  const apply = async () => {
    if (!shown || why !== null) return;
    let reason: string | null = null;
    setRefusal(null);
    const ok = await run(async () => {
      try {
        const r = await api.tableImport(tableId, path, file, format, header, mapping, add, shown.plan.token);
        toast("ok", importDone(r.value, shown.plan.added));
        return r.state;
      } catch (e) {
        reason = errorMessage(e);
        throw e; // `run` shows the toast
      }
    });
    if (ok) onClose();
    else if (reason) (setRefusal({ plan: shown.plan, reason }), setAgain((n) => n + 1)); // stale: show why, then the fresh preview
  };
  return (
    <Modal
      title={`Import ${file.split(/[\\/]/).pop() ?? file}`}
      width={720}
      onClose={onClose}
      footer={
        <>
          {why !== null && <FooterNote tone={error || plan?.problems.length ? "text-err" : "text-text-2"}>{why}</FooterNote>}
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={why !== null} onClick={() => void apply()}>Apply</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        {texts ? (
          <p className="text-text-1">The texts of an Episode 8 language file go into the rows with the same key. Nothing else in the table changes. {textsGoTo(info)}</p>
        ) : (
          <div className="flex items-center gap-4">
            <label className="flex items-center gap-2">
              <span className="text-text-2">Format</span>
              <select className={SELECT} value={format} onChange={(e) => (setFormat(e.target.value as TableFormat), setMapping(null))}>
                <option value="csv">CSV</option>
                <option value="tsv">TSV</option>
              </select>
            </label>
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={header ?? plan?.header ?? true} onChange={(e) => (setHeader(e.target.checked), setMapping(null))} />
              <span>First row is a header</span>
            </label>
            <label className="flex items-center gap-2" title="What the file has no column for is 0 or empty in a new row.">
              <input type="checkbox" checked={add} onChange={(e) => setAdd(e.target.checked)} />
              <span>Add the rows that are not in the table</span>
            </label>
          </div>
        )}
        {refusal && <p className="text-err" role="alert">{refusal.reason} (showing a fresh preview)</p>}
        {plan && (
          <>
            {texts ? (
              <p className="text-text-2">{plan.columns.map((c) => `${c.source} → ${c.target}${c.note ? ` (${c.note})` : ""}`).join(" · ")}</p>
            ) : <div className="flex flex-col gap-1">
              {plan.columns.map((c, i) => (
                <label key={i} className="flex items-center gap-2">
                  <span className="w-40 truncate text-text-2" title={c.note ?? undefined}>{c.source}</span>
                  <select
                    className={SELECT}
                    value={mapped[i] ?? ""}
                    onChange={(e) => setMapping(plan.columns.map((_, j) => (j === i ? e.target.value || null : (mapped[j] ?? null))))}
                  >
                    <option value="">Skip</option>
                    {[...targets, ...(mapped[i] && !targets.some((t) => t.value === mapped[i]) ? [{ value: mapped[i]!, label: mapped[i]! }] : [])].map((t) => (
                      <option key={t.value} value={t.value}>{t.label}</option>
                    ))}
                  </select>
                  {c.note && <span className="text-text-3">{c.note}</span>}
                </label>
              ))}
            </div>}
            {page && <p role={page.guess ? "alert" : undefined} className={page.guess ? "text-warn" : "text-text-2"}>{page.words}</p>}
            <div className="max-h-40 overflow-auto rounded-sm border border-line">
              <table className="w-full font-mono">
                <thead>
                  <tr>{plan.columns.map((c, i) => <th key={i} className="px-2 py-1 text-left font-semibold text-text-1">{c.target ?? "Skip"}</th>)}</tr>
                </thead>
                <tbody>
                  {plan.sample.map((r, i) => (
                    <tr key={i}>{r.map((v, j) => <td key={j} className="px-2 py-0.5 text-text-2">{v}</td>)}</tr>
                  ))}
                </tbody>
              </table>
            </div>
            {plan.problems.length > 0 && (
              <ul className="text-err">
                {plan.problems.map((p, i) => <li key={i}>{p.message}</li>)}
                {plan.moreProblems > 0 && <li>and {formatCount(plan.moreProblems)} more</li>}
              </ul>
            )}
            {plan.skipped.map((s) => (
              <details key={s.reason} className="text-text-1">
                <summary>{s.reason}: {formatCount(s.count)}</summary>
                <p className="mt-1 max-h-24 overflow-auto font-mono text-text-2" tabIndex={0}>
                  {s.items.join(", ")}{s.count > s.items.length && ` and ${formatCount(s.count - s.items.length)} more`}
                </p>
              </details>
            ))}
            <p className="text-text-1" aria-live="polite">
              {formatCount(plan.rows)} rows · {formatCount(plan.changes)} cells change{add && !texts ? ` · ${formatCount(plan.added)} new rows` : ""}{plan.key ? ` · rows matched by ${plan.key}` : ""}
            </p>
          </>
        )}
      </div>
    </Modal>
  );
}
