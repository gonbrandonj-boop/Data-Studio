// "Balance by level" (Direction D v31's `Balance6`), opened by "Adjust" on the Balance tab: one number of the rows of
// a kind changed by a percent that follows their level. Left: the curve of five points (dragged, or moved with the
// arrows; a double press puts one back at 0), four ready shapes, and the row under the pointer as it would become;
// "Values" draws every row's number and where it would go instead. Right: every row with what it holds and what it
// would hold; a press takes a row out or back in, and a row whose result cannot be written says why and stays as it
// is. "Apply" writes all the rows that change as ONE change of the table (`table_edit_rows`): Undo takes them all
// back, and a refusal of any row changes none. It is an unsaved change like any other: nothing is saved here.
// The rows are read whole and at one state of the table; the change is refused if the table moved since.
// Its rules: adjustRules.ts.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from "react";
import { ArrowRight, ChartScatter, ChartSpline, Lock, RotateCcw, ShieldCheck, Square, SquareCheck, X } from "lucide-react";
import { api, errorMessage, type ColumnView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { Button, cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { tableTitle, useApp } from "../../stores/app";
import { editRows } from "../servermap/tools/rowsApi";
import { IconSprite } from "../table/IconSprite";
import type { Run } from "../table/useChange";
import { balanceNumber, groupFilter, levelKeyOf, metricsWith, nth, typeOfRow } from "./balanceRules.ts";
import { adjustable, allOut, anyFree, basesOf, changing, FLAT, levelAt, MOST, partsOf, pointPut, PRESETS, proposedSaid, samePoints, samplesFrom, signed, someOut, spanOf, tallySaid, topOf, windowOf, type Points, type Sample } from "./adjustRules.ts";

/** Rows asked for at a time: the list is read whole, a page after another. */
const PAGE = 2000;
/** A row of the preview, in pixels: the list draws only the rows in sight. */
const ROW = 33;
/** Stems drawn at most in "Values": more would lie on each other. */
const STEMS = 420;
const TICKS = [MOST, MOST / 2, 0, -MOST / 2, -MOST];

/** `key`: the read it answers. `home`: the table and list. `filter`: the rows asked for of them. `shape`: the
 *  count of the changes that moved the table's rows (GridView). */
type Read = { key: string; home: string; filter: string; rows: RowView[]; columns: ColumnView[]; revision: number; shape: number };

/** Every row the filter finds, as the table holds them at one moment. `wanted`: false once nobody waits for it. */
async function readAll(tableId: number, list: Step[], filter: string, wanted: () => boolean): Promise<Omit<Read, "key" | "home" | "filter">> {
  const first = await api.tableView(tableId, list, 0, PAGE, filter, []);
  const rows = [...first.rows];
  while (rows.length < first.matched && wanted()) {
    const next = await api.tableView(tableId, list, rows.length, PAGE, filter, []);
    if (next.tableRevision !== first.tableRevision) throw new Error("The table changed while its rows were read.");
    if (next.rows.length === 0) break;
    rows.push(...next.rows);
  }
  return { rows, columns: first.columns, revision: first.tableRevision, shape: first.shape };
}

function Picture(p: { sample: Sample; size: number }) {
  return (
    <span aria-hidden className="flex shrink-0 items-center justify-center overflow-hidden rounded-md border border-line bg-bg-2 font-semibold text-text-2" style={{ width: p.size, height: p.size }}>
      {p.sample.icon ? <IconSprite cell={p.sample.icon} size={p.size - 2} label="" quiet /> : p.sample.name.trim().match(/^./u)?.[0]}
    </span>
  );
}

/** `row`, `columns`: the selected row as the table's view holds it. `metric`, `all`: what the Balance tab compares
 *  when this opens. `run`: the table's own way to change. */
export default function BalanceAdjust(p: { info: TableInfo; list: Step[]; row: RowView; columns: ColumnView[]; metric: string; all: boolean; run: Run; onClose: () => void }) {
  const { info, list, row } = p;
  const item = info.schemaId === "ITEM";
  const client = useApp((s) => (info.archiveId ? (s.archives[info.archiveId]?.client?.name ?? null) : null));
  // The client's format profile, as the title line's chip says it (frame/TitleMenu.tsx).
  const profile = useApp((s) => (info.archiveId ? (s.archives[info.archiveId]?.client?.profile?.name ?? null) : null));
  const id = useId();
  const [metric, setMetric] = useState(p.metric);
  const [all, setAll] = useState(p.all);
  const [points, setPoints] = useState<Points>(FLAT);
  const [skip, setSkip] = useState<ReadonlySet<number>>(() => new Set());
  const [over, setOver] = useState(row.index);
  const [values, setValues] = useState(false);
  const [again, setAgain] = useState(0);
  const [busy, setBusy] = useState(false);
  const making = useRef(false);

  const type = useMemo(() => typeOfRow(row, p.columns), [row, p.columns]);
  const filter = groupFilter(info.schemaId, type, all);
  /** The table and list the rows are of, whichever of them are asked for. */
  const home = JSON.stringify([info.tableId, list]);
  const key = JSON.stringify([home, filter, info.state.revision, again]);
  const [read, setRead] = useState<Read | null>(null);
  const [fault, setFault] = useState<{ key: string; message: string } | null>(null);
  /** Said under the list once: the rows taken out by hand were let go, and why. */
  const [moved, setMoved] = useState(false);
  const seen = useRef<{ home: string; shape: number } | null>(null);
  const skipped = useRef(skip);
  skipped.current = skip;
  useEffect(() => {
    // The dialog's own change moves the table's state before it is known to have been taken: it closes then, and a
    // refusal asks for the rows again (`again`).
    if (making.current) return;
    let live = true;
    readAll(info.tableId, list, filter, () => live).then(
      (got) => {
        if (!live) return;
        // Rows taken out by hand are known by their place. Once the table's rows moved (one added, removed or put
        // elsewhere behind this window) a place may be another row's: every row is in again, and the list says so.
        // The count of such moves is the table's, whichever of its rows are asked for.
        const was = seen.current;
        if (was && was.home === home && was.shape !== got.shape) {
          if (skipped.current.size) (setSkip(new Set()), setMoved(true));
          setOver(row.index);
        }
        seen.current = { home, shape: got.shape };
        setRead({ key, home, filter, ...got });
        setFault(null);
      },
      (e: unknown) => live && setFault({ key, message: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  // The rows read before stay in sight while rows are read again (a refusal, a change behind the window, other rows
  // asked for: the controls stay where they are, and the keyboard on them); only a read of this very state and of
  // the rows asked for is written from.
  const now = read?.home === home ? read : null;
  const fresh = read?.key === key;
  const failed = fault?.key === key ? fault.message : null;

  const levelKey = levelKeyOf(info.schemaId);
  const metrics = useMemo(() => (now ? metricsWith(adjustable(info.schemaId), now.rows, now.columns) : []), [now, info.schemaId]);
  const stat = metrics.find((m) => m.id === metric) ?? metrics[0] ?? null;
  // The number asked for is not among these rows' (another kind of rows was chosen): the first one stands in, with
  // a flat curve, since the curve drawn was drawn for another number.
  const statId = stat?.id ?? null;
  useEffect(() => {
    if (statId !== null && statId !== metric) (setMetric(statId), setPoints(FLAT), setSkip(new Set()));
  }, [statId]); // eslint-disable-line react-hooks/exhaustive-deps
  // Read once for a view of the table; a curve that moves only counts again.
  const bases = useMemo(() => (now && stat ? basesOf(now.rows, now.columns, stat, levelKey, info.editable, row.index) : null), [now, stat, levelKey, info.editable, row.index]);
  const span = useMemo(() => spanOf(bases ? bases.rows.map((b) => b.level) : []), [bases]);
  const samples = useMemo(() => (bases ? samplesFrom(bases, points, span, skip) : []), [bases, points, span, skip]);
  const count = useMemo(() => changing(samples).length, [samples]);
  const tally = useMemo(() => tallySaid(samples), [samples]);
  const place = useMemo(() => new Map((bases?.rows ?? []).map((b, i) => [b.index, i])), [bases]);
  const at = place.get(over) ?? 0;
  const focus = samples[at] ?? null;

  const close = () => void (making.current || p.onClose());
  const box = useRef<HTMLDivElement>(null);
  useFocusTrap(box, close);

  // The curve: a point follows the pointer that holds it, between 50 % less and 50 % more.
  const plot = useRef<HTMLDivElement>(null);
  const put = (i: number, v: number) => setPoints((was) => pointPut(was, i, v));
  const slide = (e: ReactPointerEvent<HTMLButtonElement>, i: number) => {
    const b = plot.current?.getBoundingClientRect();
    if (b && b.height > 0) put(i, MOST - ((e.clientY - b.top) / b.height) * 2 * MOST);
  };
  const onKnot = (e: KeyboardEvent<HTMLButtonElement>, i: number, v: number) => {
    const by = e.key === "ArrowUp" || e.key === "ArrowRight" ? 1 : e.key === "ArrowDown" || e.key === "ArrowLeft" ? -1 : e.key === "PageUp" ? 10 : e.key === "PageDown" ? -10 : 0;
    const to = e.key === "Home" ? -MOST : e.key === "End" ? MOST : by ? v + by * (e.shiftKey ? 5 : 1) : null;
    if (to === null) return;
    e.preventDefault();
    put(i, to);
  };

  // The preview: only the rows in sight are drawn, so a list of thousands scrolls as one of ten.
  const scroller = useRef<HTMLDivElement>(null);
  const [sight, setSight] = useState({ top: 0, height: 420 });
  const measure = () => {
    const el = scroller.current;
    if (el) setSight((was) => (was.top === el.scrollTop && was.height === el.clientHeight ? was : { top: el.scrollTop, height: el.clientHeight }));
  };
  useLayoutEffect(() => {
    measure();
    const el = scroller.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const seen = new ResizeObserver(measure);
    seen.observe(el);
    return () => seen.disconnect();
  }, [now !== null && stat !== null]); // eslint-disable-line react-hooks/exhaustive-deps
  const shown = windowOf(samples.length, sight.top, Math.max(0, sight.height - ROW), ROW);
  const show = (i: number) => {
    const el = scroller.current;
    if (!el) return;
    const y = i * ROW, room = el.clientHeight - ROW;
    if (y < el.scrollTop) el.scrollTop = y;
    else if (y + ROW > el.scrollTop + room) el.scrollTop = y + ROW - room;
  };
  const toggle = (s: Sample) => {
    if (s.reason) return;
    setMoved(false);
    setSkip((was) => {
      const next = new Set(was);
      if (!next.delete(s.index)) next.add(s.index);
      return next;
    });
  };
  const onList = (e: KeyboardEvent<HTMLDivElement>) => {
    const page = Math.max(1, Math.floor((sight.height - ROW) / ROW) - 1);
    const to = e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "PageDown" ? at + page : e.key === "PageUp" ? at - page : e.key === "Home" ? 0 : e.key === "End" ? samples.length - 1 : null;
    if (to !== null) {
      e.preventDefault();
      const next = Math.max(0, Math.min(samples.length - 1, to));
      if (samples[next]) (setOver(samples[next].index), show(next));
    } else if ((e.key === " " || e.key === "Enter") && focus) {
      e.preventDefault();
      // The row the key acts on is in sight when it does.
      show(at);
      toggle(focus);
    }
  };
  // The row the list opens on (the selected one) is in sight once the rows are there, and whenever the list takes
  // the keyboard by Tab: a key never acts on a row that is not seen. A press on a row gives the list the keyboard
  // too, and must not move the rows under the pointer (the press would land on another row, or on none).
  // Other rows asked for ("All types") are another list: it opens on the selected row as well.
  const listed = bases !== null ? now?.filter : undefined;
  useLayoutEffect(() => void (listed !== undefined && show(at)), [listed]); // eslint-disable-line react-hooks/exhaustive-deps
  const free = useMemo(() => anyFree(samples), [samples]);
  const out = useMemo(() => someOut(samples, skip), [samples, skip]);
  const setAllRows = () => (setMoved(false), setSkip(out ? new Set() : allOut(samples)));

  const apply = async () => {
    if (making.current || !now || !fresh || !stat || count === 0) return;
    making.current = true;
    setBusy(true);
    const parts = partsOf(list, samples);
    const said = `${stat.label}: updated ${balanceNumber(count)} ${count === 1 ? "record" : "records"} by level in ${tableTitle(info)} (one undo step)`;
    const ok = await p.run(async () => (await editRows(info.tableId, parts, now.revision)).state, said).catch(() => false);
    making.current = false;
    setBusy(false);
    // A refusal changed nothing (the table said why): the rows are read again, the curve stays as it is drawn.
    if (ok) p.onClose();
    else setAgain((n) => n + 1);
  };

  const top = useMemo(() => topOf(samples), [samples]);
  const levelled = useMemo(() => samples.filter((s) => s.level !== null), [samples]);
  const every = Math.max(1, Math.ceil(levelled.length / STEMS));
  const stems = useMemo(() => (every === 1 ? levelled : levelled.filter((s, i) => i % every === 0 || s.index === over)), [levelled, every, over]);
  const x = (level: number) => `${Math.max(0, Math.min(100, ((level - span.lo) * 100) / (span.hi - span.lo)))}%`;
  const y = (v: number) => `${100 - (v * 100) / top}%`;
  const words = stat?.label ?? "";

  return (
    <div className="studio-scrim fixed inset-0 z-40 flex items-center justify-center text-left" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Balance by level" data-adjust className="studio-modal adjust flex max-h-[94vh] w-[min(1160px,96vw)] flex-col border border-line-strong bg-bg-0 outline-none">
        <header className="adjust-title flex shrink-0 items-center gap-[9px] border-b border-line pr-2.5 pl-[21px]">
          <ChartSpline size={19} aria-hidden className="shrink-0 text-gold" />
          <h2 className="m-0 shrink-0 text-lg font-semibold tracking-tight text-text-0">Balance by level</h2>
          <i aria-hidden className="mx-2.5 h-[18px] w-px shrink-0 bg-line-strong" />
          {client !== null && <b className="min-w-0 truncate text-sm font-semibold text-text-0">{client}</b>}
          {profile !== null && <small className="shrink-0 rounded-xs bg-bg-4 px-1.5 py-px text-2xs font-semibold text-gold">{profile}</small>}
          <small className="min-w-0 truncate text-xs text-text-2">{tableTitle(info)}</small>
          <span className="flex-1" />
          <div role="group" aria-label="What is drawn" className="adjust-seg">
            <button type="button" aria-pressed={!values} onClick={() => setValues(false)}><ChartSpline size={14} aria-hidden />Curve</button>
            <button type="button" aria-pressed={values} onClick={() => setValues(true)}><ChartScatter size={14} aria-hidden />Values</button>
          </div>
          <button type="button" aria-label="Close" title="Close (Esc)" aria-disabled={busy || undefined} className="ml-3 flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={close}>
            <X size={14} aria-hidden />
          </button>
        </header>
        {!now || !stat ? (
          <div className="adjust-main grid place-items-center px-6 text-center text-sm text-text-2">
            {failed ? <p role="alert" className="text-warn">The rows could not be read: {failed} <button type="button" className="ml-2 text-gold underline" onClick={() => setAgain((n) => n + 1)}>Read again</button></p>
              : !now ? <p role="status" aria-busy="true">Reading the rows…</p>
              : <p role="status">None of these rows has a number to adjust.</p>}
          </div>
        ) : (
          <div className="adjust-main grid">
            <div className="adjust-chart flex min-w-0 flex-col">
              <div className="flex items-center gap-[9px]">
                <select aria-label="The number to adjust" value={stat.id} onChange={(e) => (setMetric(e.target.value), setSkip(new Set()), setMoved(false))} className="adjust-select">
                  {metrics.map((m) => <option key={m.id} value={m.id}>{m.label}</option>)}
                </select>
                {item && type !== null && (
                  <select aria-label="The rows to adjust" value={all ? "all" : "kind"} onChange={(e) => (setAll(e.target.value === "all"), setSkip(new Set()), setMoved(false))} className="adjust-select">
                    <option value="kind">Same type</option>
                    <option value="all">All types</option>
                  </select>
                )}
                <span className="flex-1" />
                <Button tone="ghost" icon={RotateCcw} title="Reset: the curve flat again, every row back in" onClick={() => (setPoints(FLAT), setSkip(new Set()), setMoved(false))}>Reset</Button>
              </div>
              {values ? (
                <div className="adjust-curve adjust-values" data-adjust-values>
                  {/* As far in from the left as its longest number is wide: a price has seven digits where an attack has two. */}
                  <div className="adjust-plot" style={{ left: `calc(${Math.max(2, balanceNumber(top).length)}ch + 30px)` }}>
                    {[0, 1, 2, 3, 4].map((i) => (
                      <div key={i} className="contents">
                        <div className="adjust-tick" style={{ top: `${25 * i}%` }}><span>{balanceNumber(top - (top * i) / 4)}</span></div>
                        <span className="adjust-major" style={{ left: `${i * 25}%` }}><b>Lv {levelAt(span, i)}</b></span>
                      </div>
                    ))}
                    {focus && focus.level !== null && (
                      <div className="adjust-cross" style={{ left: x(focus.level) }}>
                        <b style={{ top: y(focus.chosen ? focus.proposed : focus.value) }} className={focus.level > span.lo + (span.hi - span.lo) * 0.75 ? "is-left" : undefined}>{balanceNumber(focus.chosen ? focus.proposed : focus.value)}</b>
                      </div>
                    )}
                    {stems.map((s) => {
                      const next = s.chosen ? s.proposed : s.value;
                      return (
                        <span key={s.index} className={cx("adjust-stem", s.index === focus?.index && "is-active", next === s.value && "is-same")} style={{ left: x(s.level!), top: y(Math.max(s.value, next)), height: `${(Math.abs(next - s.value) * 100) / top}%` }}>
                          <i style={{ top: next >= s.value ? "100%" : "0" }} />
                          <button type="button" tabIndex={-1} aria-label={`${s.name} · ${balanceNumber(s.value)} → ${balanceNumber(next)}`} title={`${s.name} · ${balanceNumber(s.value)} → ${balanceNumber(next)}`} style={{ top: next >= s.value ? "0" : "100%" }}
                            onPointerEnter={() => setOver(s.index)} onClick={() => (setOver(s.index), show(place.get(s.index) ?? 0))} />
                        </span>
                      );
                    })}
                  </div>
                </div>
              ) : (
                <div className="adjust-curve" data-adjust-curve>
                  <div ref={plot} className="adjust-plot">
                    {TICKS.map((n) => <div key={n} className={cx("adjust-tick", n === 0 && "is-mid")} style={{ top: `${MOST - n}%` }}><span>{signed(n)}%</span></div>)}
                    <svg viewBox="0 0 400 200" preserveAspectRatio="none" aria-hidden>
                      <defs>
                        <linearGradient id={`${id}-area`} x1="0" x2="0" y1="0" y2="1">
                          <stop stopColor="var(--color-main-1)" stopOpacity=".42" />
                          <stop offset="1" stopColor="var(--color-main-1)" stopOpacity=".08" />
                        </linearGradient>
                      </defs>
                      <path d={`M0 100 ${points.map((v, i) => `L${100 * i} ${100 - v * 2}`).join(" ")} L400 100Z`} fill={`url(#${id}-area)`} />
                      <polyline fill="none" stroke="var(--color-main-1)" strokeWidth="2.4" vectorEffect="non-scaling-stroke" points={points.map((v, i) => `${100 * i},${100 - v * 2}`).join(" ")} />
                    </svg>
                    {points.map((v, i) => (
                      <div key={i} className="contents">
                        <span className="adjust-major" style={{ left: `${i * 25}%` }}><b>Lv {levelAt(span, i)}</b></span>
                        <button type="button" role="slider" data-adjust-knot={i} aria-label={`Point ${i + 1} of 5, at level ${levelAt(span, i)}`} aria-orientation="vertical" aria-valuemin={-MOST} aria-valuemax={MOST} aria-valuenow={v} aria-valuetext={`${signed(v)} percent`}
                          title="Drag, or use the arrow keys (Shift: by 5). A double press puts it back at 0." className="adjust-knot" style={{ left: `${i * 25}%`, top: `${MOST - v}%` }}
                          onPointerDown={(e) => e.button === 0 && e.currentTarget.setPointerCapture(e.pointerId)} onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && slide(e, i)} onDoubleClick={() => put(i, 0)} onKeyDown={(e) => onKnot(e, i, v)}>
                          <small className={v > 40 ? "is-flip" : undefined}>{signed(v)}%</small>
                        </button>
                      </div>
                    ))}
                    {focus && focus.level !== null && <div className="adjust-hover" style={{ left: x(focus.level) }}><i style={{ top: `${MOST - focus.percent}%` }} /></div>}
                  </div>
                </div>
              )}
              <div role="group" aria-label="Ready shapes" className="adjust-presets flex items-center gap-1.5">
                {PRESETS.map(([name, shape]) => <button key={name} type="button" aria-pressed={samePoints(points, shape)} onClick={() => setPoints(shape)}>{name}</button>)}
              </div>
              {focus && (
                <div data-adjust-sample className="flex items-center gap-3 border-t border-line pt-[11px]">
                  <Picture sample={focus} size={44} />
                  <div className="min-w-0">
                    <b className="block truncate text-base font-semibold text-text-0">{focus.name}</b>
                    <small className="mt-[3px] block text-xs text-text-3">Level {focus.level ?? "?"} · {words}</small>
                  </div>
                  <span className="flex-1" />
                  <s className="font-mono text-sm text-text-3 no-underline tabular">{balanceNumber(focus.value)}</s>
                  <ArrowRight size={15} aria-hidden className="shrink-0 text-text-3" />
                  <strong className={cx("font-mono text-lg font-semibold tabular", focus.reason ? "text-warn" : "text-gold")}>{proposedSaid(focus)}</strong>
                </div>
              )}
              {values ? (
                <p className="adjust-legend m-0 text-xs text-text-3"><b>Current</b><b>Proposed</b> Press a point to find its record. Use Curve to adjust.{every > 1 && ` Every ${nth(every)} record is drawn.`}</p>
              ) : (
                <p className="m-0 text-xs leading-[1.52] text-text-3">
                  {info.editable
                    ? "Drag a point or use the arrow keys. Each row gets the percent the line stands at over its level, and its value is rounded. A result that would not fit its field leaves the row as it is."
                    : `${info.readOnlyReason ?? "This table cannot be edited"}: the curve is tried on here, and nothing is written.`}
                </p>
              )}
            </div>
            <div className="adjust-table flex min-h-0 min-w-0 flex-col border-l border-line">
              <div className="flex h-[55px] shrink-0 items-center gap-[9px] px-[15px]">
                <b className="text-sm font-semibold text-text-0">Preview</b>
                <small className="text-xs text-text-3">{balanceNumber(samples.length)} {samples.length === 1 ? "record" : "records"}</small>
                <span className="flex-1" />
                {free && <Button tone="ghost" className="text-xs! text-gold!" onClick={setAllRows}>{out ? "Select all" : "Clear selection"}</Button>}
              </div>
              {moved && <p role="status" data-adjust-moved className="m-0 shrink-0 border-t border-line px-[15px] py-1.5 text-xs text-warn">The table's rows moved meanwhile: every row is selected again.</p>}
              <div ref={scroller} role="listbox" aria-multiselectable="true" aria-label={`${words} of ${samples.length === 1 ? "1 record" : `${balanceNumber(samples.length)} records`}: what each holds and would hold`} tabIndex={0}
                aria-activedescendant={focus ? `${id}-r-${focus.index}` : undefined} onKeyDown={onList} onScroll={measure} onFocus={(e) => e.target === e.currentTarget && e.currentTarget.matches(":focus-visible") && show(at)} className="adjust-rows">
                <div className="adjust-head" aria-hidden><span>Name</span><span>Level</span><span>Current</span><span>Proposed</span></div>
                <div className="relative" style={{ height: samples.length * ROW }}>
                  {/* The rows in sight, and the row the keyboard is on wherever it is: the list always has the row it names. */}
                  {[...(focus && (at < shown.from || at >= shown.to) ? [at] : []), ...Array.from({ length: Math.max(0, shown.to - shown.from) }, (_, i) => shown.from + i)].map((i) => {
                    const s = samples[i]!;
                    const what = s.reason ? `${s.reason}: stays as it is` : s.chosen ? "Included: press to leave it as it is" : "Excluded: press to include it";
                    return (
                      <div key={s.index} id={`${id}-r-${s.index}`} role="option" data-adjust-row={s.index} aria-selected={s.chosen} aria-disabled={s.reason ? true : undefined} aria-setsize={samples.length} aria-posinset={i + 1}
                        aria-label={`${s.name}, level ${s.level ?? "unknown"}, ${balanceNumber(s.value)}, ${s.reason ? `stays: ${s.reason}` : s.chosen ? `would be ${balanceNumber(s.proposed)}` : "excluded"}`}
                        // By a pointer that moves, not by rows that pass under one that rests: the keyboard's row stays the keyboard's.
                        title={`${what} · ${s.name}`} onPointerMove={() => over !== s.index && setOver(s.index)} onClick={() => (setOver(s.index), toggle(s))}
                        className={cx("adjust-row", s.index === focus?.index && "is-over", s.reason && "is-held")} style={{ top: i * ROW }}>
                        <span>{s.reason ? <Lock size={14} aria-hidden /> : s.chosen ? <SquareCheck size={14} aria-hidden className="text-gold" /> : <Square size={14} aria-hidden />}<b>{s.name}</b></span>
                        <span>{s.level ?? "?"}</span>
                        <span>{balanceNumber(s.value)}</span>
                        <strong className={s.reason ? "is-warn" : s.chosen && s.proposed !== s.value ? "is-change" : undefined}>{s.reason || balanceNumber(s.chosen ? s.proposed : s.value)}</strong>
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>
          </div>
        )}
        <footer className="adjust-bottom flex shrink-0 items-center gap-[9px] border-t border-line-strong px-[19px] text-xs text-text-1">
          <ShieldCheck size={16} aria-hidden className="shrink-0 text-ok" />
          {/* A read that failed while older rows are in sight is said here, with the way to ask again: the rows above are not the table's any more. */}
          {now && stat && failed && !busy
            ? <span role="alert" data-adjust-tally className="min-w-0 truncate text-warn" title={failed}>The rows could not be read again: {failed} <button type="button" data-adjust-again className="ml-1 text-gold underline" onClick={() => setAgain((n) => n + 1)}>Read again</button></span>
            : <span role="status" data-adjust-tally className="min-w-0 truncate">{!now || !stat ? "" : fresh || busy ? tally : "Reading the rows…"}</span>}
          <span className="flex-1" />
          <Button tone="ghost" onClick={close} aria-disabled={busy || undefined} className="aria-disabled:cursor-default aria-disabled:opacity-45">Cancel</Button>
          <Button tone="primary" data-adjust-apply aria-disabled={count === 0 || busy || !fresh ? true : undefined} className="aria-disabled:cursor-default aria-disabled:opacity-45" title={!fresh ? "The rows are being read again" : count === 0 ? "Nothing would change: move a point of the curve" : "One change of the table: Undo takes every row back. Nothing is saved yet."} onClick={() => void apply()}>
            {busy ? "Applying…" : "Apply to table"}
          </Button>
        </footer>
      </div>
    </div>
  );
}
