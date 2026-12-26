// "Balance", a tab of the strip under a record's model (Direction D v31): one number of the selected row among the
// others of its kind, as bars in the order of their level, the middle value drawn across. Reads only: the rows as the
// table holds them now, edits not yet saved included. A press on a bar shows that row. Its rules: balanceRules.ts.

import { useEffect, useMemo, useState, type KeyboardEvent } from "react";
import { ChartSpline, ListFilter } from "lucide-react";
import { api, errorMessage, type ColumnView, type GridView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { useHeld } from "../../lib/useKept";
import { cx } from "../../components/ui/primitives";
import { BALANCE_ROWS, balanceNumber, barsOf, comparedSaid, drawn, groupFilter, heightOf, levelKeyOf, medianOf, metricsOf, metricsWith, typeOfRow } from "./balanceRules.ts";

type Read = { key: string; view: GridView };
/** A row walked past with the arrows asks nothing. */
const SETTLE = 140;
const SAY = "px-4 pb-3 text-xs text-text-2";

/** `row`, `columns`: the selected row as the table's view holds it. `onShow`: shows another row of the list, by its place in the list. */
export function Balance(p: { info: TableInfo; list: Step[]; row: RowView; columns: ColumnView[]; revision: number; onShow?: (index: number) => void; /** Opens "Balance by level" (BalanceAdjust.tsx) on what is compared here; left out where the table has no way to change. */ onAdjust?: () => void }) {
  const { info, list, row } = p;
  const item = info.schemaId === "ITEM";
  const [metric, setMetric] = useHeld(`balance:${info.schemaId}:metric`, "");
  const [all, setAll] = useHeld("balance:all", false);
  const type = useMemo(() => typeOfRow(row, p.columns), [row, p.columns]);
  const filter = groupFilter(info.schemaId, type, all);
  const key = JSON.stringify([info.tableId, list, filter]);
  const [read, setRead] = useState<Read | null>(null);
  const [fault, setFailed] = useState<{ key: string; message: string } | null>(null);
  const failed = fault?.key === key ? fault.message : null; // another group's failure is not this one's
  // The table's own revision moves with every edit, undo and redo: the bars follow them.
  const edited = info.state.revision;
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => {
      api.tableView(info.tableId, list, 0, BALANCE_ROWS, filter, []).then(
        (view) => live && (setRead({ key, view }), setFailed(null)),
        (e: unknown) => live && setFailed({ key, message: errorMessage(e) }),
      );
    }, SETTLE);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [key, edited, p.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  const view = read?.key === key ? read.view : null;
  const levelKey = levelKeyOf(info.schemaId);
  const metrics = useMemo(() => (view ? metricsWith(metricsOf(info.schemaId), view.rows, view.columns) : []), [view, info.schemaId]);
  const stat = metrics.find((m) => m.id === metric) ?? metrics[0] ?? null;
  const bars = useMemo(() => {
    if (!view || !stat) return [];
    const got = barsOf(view.rows, view.columns, stat, levelKey, row.index);
    if (got.some((b) => b.index === row.index)) return got;
    // The selected row is beyond the rows read: its own bar stands among them all the same.
    return [...got, ...barsOf([row], p.columns, stat, levelKey, row.index)].sort((a, b) => a.level - b.level || a.index - b.index);
  }, [view, stat, levelKey, row, p.columns]);
  const shown = useMemo(() => drawn(bars, row.index), [bars, row.index]);
  const [over, setOver] = useState<number | null>(null);

  if (failed && !view) return <p role="alert" className="px-4 pb-3 text-xs text-warn">The rows to compare with could not be read: {failed}</p>;
  if (!view) return <p role="status" aria-busy="true" className={SAY}>Reading the rows to compare with…</p>;
  if (!stat) return <p role="status" className={SAY}>None of these rows has a number to compare.</p>;

  const top = Math.max(1, ...bars.map((b) => b.value));
  const median = medianOf(bars.map((b) => b.value));
  const own = bars.find((b) => b.index === row.index) ?? null;
  const focus = shown.find((b) => b.index === over) ?? own;
  const words = stat.label.toLowerCase();
  // One tab stop for the bars; the arrows, Home and End walk them.
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-bar]")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to = e.key === "ArrowRight" ? at + 1 : e.key === "ArrowLeft" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : null;
    if (to === null || at < 0) return;
    e.preventDefault();
    all[Math.max(0, Math.min(all.length - 1, to))]?.focus();
  };
  const stop = own ? row.index : shown[0]?.index;
  return (
    <div data-balance className="px-4 pb-2">
      <div className="flex h-[30px] items-center gap-2">
        <select aria-label="The number to compare" value={stat.id} onChange={(e) => (setMetric(e.target.value), setOver(null))} className="h-[25px] max-w-[190px] rounded-sm border border-line-strong bg-bg-2 px-1.5 text-xs">
          {metrics.map((m) => <option key={m.id} value={m.id}>{m.label}</option>)}
        </select>
        {item && type !== null && (
          <button type="button" aria-pressed={all} title={all ? "Compared with the items of every type: press for this item's type alone" : "Compared with the items of its own type: press for every type"} onClick={() => (setAll(!all), setOver(null))}
            className={cx("flex h-[25px] shrink-0 items-center gap-1.5 rounded-sm px-2 text-xs", all ? "bg-[var(--hi)] text-gold" : "bg-bg-2 text-text-1 hover:text-text-0")}>
            <ListFilter size={13} aria-hidden />
            {all ? "All types" : "Same type"}
          </button>
        )}
        {p.onAdjust && (
          <button type="button" data-balance-adjust title="Adjust progression: change this number of these rows by a percent that follows their level" onClick={p.onAdjust}
            className="flex h-[25px] shrink-0 items-center gap-1.5 rounded-sm bg-bg-2 px-2 text-xs text-gold hover:bg-[var(--hi)]">
            <ChartSpline size={14} aria-hidden />
            <span className="@max-[420px]:sr-only">Adjust</span>
          </button>
        )}
        <span className="flex-1" />
        <small className="shrink-0 text-xs text-text-3">Median <b className="ml-1 font-semibold text-text-0 tabular">{balanceNumber(median)}</b></small>
      </div>
      <div role="group" aria-label={`${stat.label} of ${bars.length === 1 ? "1 record" : `${bars.length} records`}, by level`} onKeyDown={onKey} onMouseLeave={() => setOver(null)}
        onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setOver(null)} className={cx("relative mt-1 flex h-[69px] items-end border-b border-line-strong", shown.length > 60 ? "gap-px" : "gap-[2px]")}>
        {shown.map((b) => {
          const current = b.index === row.index;
          return (
            <button key={b.index} type="button" data-bar={b.index} tabIndex={b.index === stop ? 0 : -1} aria-current={current ? "true" : undefined}
              aria-label={`${b.name}, level ${b.level}, ${words} ${balanceNumber(b.value)}${current ? ", the selected row" : ""}`} title={`${b.name} · ${stat.label} ${balanceNumber(b.value)}`}
              onMouseEnter={() => setOver(b.index)} onFocus={() => setOver(b.index)} onClick={() => !current && p.onShow?.(b.index)} // The selected row's place is a lit column: its bar alone is a few pixels where the others tower over it.
              className={cx("group flex h-full max-w-[60px] min-w-0 flex-1 items-end rounded-none", current && "bg-gold/15")}>
              <i style={{ height: `${heightOf(b.value, top)}%` }} className={cx("block w-full rounded-t-xs", current ? "border-t-2 border-text-0 bg-gold" : "bg-[color-mix(in_srgb,var(--color-gold)_42%,var(--color-line))] group-hover:bg-gold-strong group-focus-visible:bg-gold-strong")} />
            </button>
          );
        })}
        <hr aria-hidden style={{ bottom: `${(median / top) * 100}%` }} className="pointer-events-none absolute inset-x-0 m-0 border-0 border-t border-dashed border-warn opacity-65" />
      </div>
      <div className="flex h-[30px] items-center gap-2 text-xs">
        <b className="min-w-0 truncate font-semibold text-text-0">{focus?.name ?? (row.name || row.label)}</b>
        <code className="shrink-0 font-mono text-gold tabular">{focus ? balanceNumber(focus.value) : `No ${words}`}</code>
        {focus && <span className="shrink-0 text-text-3">Lv {focus.level}</span>}
        <span className="flex-1" />
        <small role="status" className="min-w-0 truncate text-xs text-text-3">{comparedSaid(bars.length, shown.length, view.rows.length, view.matched)}</small>
      </div>
    </div>
  );
}
