// The Lineup (Direction D v31's page of that name): up to four rows of one list side by side under the title line,
// each with its model on a stage of its own and a few of its numbers as bars, the longest bar the largest of the
// four. One slot is the reference: a tick on the others' bars marks its numbers, and Differences says each number
// against it. A slot's row is changed from the strip at the foot. The page reads the table and writes nothing.
//
// Two rows alone are "Compare models" (`pair`; PairPage.tsx, a page of its own): "Compare pair" here opens it on the
// reference and the active slot's row, and its "Lineup" comes back to four.
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowLeft, ArrowUpRight, Columns2, Maximize, Pin, Search, X } from "lucide-react";
import { api, errorMessage, type GridView, type RowView } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { focusOn } from "../../lib/recordRules";
import { isCharacterFile } from "../../lib/tableNames";
import { useApp } from "../../stores/app";
import type { ViewSide } from "../../components/ModelViewport";
import { Button, cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { RailMark } from "../../components/frame/RailMark";
import { wordsFilter } from "../record/goods";
import { nameView } from "../record/names";
import { AS_DRAWN, type StageDisplay } from "../record/stageDisplay";
import { IconSprite, useClientIcons } from "../table/IconSprite";
import { useOwnNames } from "../table/ownTypes";
import { factColumns, rowFacts } from "../table/recordRow";
import { showLineup, useLineup, type Lineup } from "./ask";
import PairPage from "./PairPage";
import { barOf, deltaOf, filledSaid, linesOf, monsterFilter, pagesOf, pairOf, replaced, searchable } from "./rules";

const RecordStage = lazy(() => import("../record/RecordStage"));

/** As many rows as the strip at the foot offers at once, and as many as are read for them where nothing is typed: a
 *  client's table holds runs of "???" rows, which are not offered then. */
const OFFERED = 60, READ = 160;
const LOOKS: { id: string; label: string; title: string; display: StageDisplay }[] = [
  { id: "material", label: "Material", title: "As the game draws them", display: AS_DRAWN },
  { id: "clay", label: "Clay", title: "Without their textures: the shapes alone", display: { ...AS_DRAWN, plain: true } },
  { id: "wireframe", label: "Wireframe", title: "As lines: every triangle's edges", display: { ...AS_DRAWN, wireframe: true } },
];
const SEG = "flex h-7 items-center gap-1.5 rounded-sm px-2.5 text-sm whitespace-nowrap";
const seg = (on: boolean) => cx(SEG, on ? "bg-bg-4 font-medium text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0");

/** One slot's row as the table has it now. */
interface Held { head: GridView; row: RowView }

function Window({ lineup, close }: { lineup: Lineup; close: () => void }) {
  const { tableId, list } = lineup;
  /** A slot as the page names it: 1 to 4. */
  const slotName = (i: number) => String(i + 1);
  const box = useRef<HTMLDivElement>(null);
  useFocusTrap(box, close);
  const info = useApp((s) => s.tables[tableId]);
  const client = useApp((s) => (info ? s.tabs.find((t) => t.kind === "archive" && t.archiveId === info.archiveId)?.title : undefined));
  const revision = info?.state.revision ?? 0;
  const schema = info?.schemaId ?? "";
  // The table closed under the page: there is nothing left to line up.
  useEffect(() => void (info === undefined && close()), [info, close]);
  // A tab chosen in the title line is where the user went: the page gives way to it.
  useEffect(() => useApp.subscribe((s, was) => void (s.activeTab !== was.activeTab && close())), [close]);

  const [slots, setSlots] = useState(lineup.slots);
  const [touched, setTouched] = useState(false);
  const [reference, setReference] = useState(0);
  const [active, setActive] = useState(lineup.slots[1] === null ? 0 : 1);
  // What was read, a slot each; a slot whose row is another by now is not drawn from it (`held` below).
  const [got, setHeld] = useState<(Held | null)[]>(() => slots.map(() => null));
  const held = useMemo(() => slots.map((index, i) => (got[i] && got[i]!.row.index === index ? got[i]! : null)), [got, slots]);
  // The strip's pictures are this table's client's, whatever editor is in front or beside.
  useClientIcons(info?.archiveId ?? null);
  const [problem, setProblem] = useState<string | null>(null);
  const key = slots.join(",");
  // The kind in words under each name, as the table's own grid names it.
  const ownNames = useOwnNames(info?.archiveId ?? 0);
  useEffect(() => {
    let live = true;
    void Promise.all(slots.map((index) => (index === null ? null : api.tableView(tableId, list, index, 1, "", []).then((raw): Held | null => { const head = nameView(raw, "", ownNames); return head.rows[0]?.index === index ? { head, row: head.rows[0] } : null; })))).then(
      (got) => live && (setHeld(got), setProblem(null)),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, list, key, revision, ownNames]); // eslint-disable-line react-hooks/exhaustive-deps

  const pages = useMemo(() => pagesOf(schema), [schema]);
  const [page, setPage] = useState(0);
  const [differences, setDifferences] = useState(false);
  const columns = held.find((h) => h)?.head.columns;
  const lines = useMemo(() => (columns && pages[page] ? linesOf(pages[page], held.map((h) => h?.row ?? null), columns) : []), [columns, pages, page, held]);
  const facts = useMemo(() => (columns ? factColumns(columns) : null), [columns]);

  const [look, setLook] = useState(0);
  const [face, setFace] = useState<{ to: ViewSide; n: number }>({ to: "front", n: 0 });
  const [fit, setFit] = useState(0);
  const bare = useMemo(() => ({ display: LOOKS[look]!.display, face, fit }), [look, face, fit]);

  // The strip at the foot: the rows the words find; with none typed, the rows around the active slot's own.
  const [typed, setTyped] = useState("");
  const [offered, setOffered] = useState<{ rows: RowView[]; matched: number } | null>(null);
  const around = slots[active] ?? 0;
  useEffect(() => {
    let live = true;
    const filter = schema === "ITEM" ? wordsFilter(typed) : schema === "MONS" ? monsterFilter(typed) : "";
    const timer = setTimeout(() => {
      api.tableView(tableId, list, filter ? 0 : Math.max(0, around - 4), filter ? OFFERED : READ, filter, []).then(
        (v) => live && setOffered({ rows: filter ? v.rows : v.rows.filter((r) => !r.namePlaceholder || slots.includes(r.index)).slice(0, OFFERED), matched: filter ? v.matched : v.count }),
        (e: unknown) => live && (setOffered({ rows: [], matched: 0 }), setProblem(errorMessage(e))),
      );
    }, typed ? 160 : 0);
    return () => (live = false, clearTimeout(timer));
  }, [tableId, list, schema, typed, typed ? 0 : around, revision]); // eslint-disable-line react-hooks/exhaustive-deps

  const put = (row: number) => (setSlots((s) => replaced(s, active, row)), setTouched(true));
  /** The row in the table's own tab, selected there; the page gives way. */
  const show = (h: Held) => {
    const focus = typeof list[0] === "string" ? focusOn(list[0], h.head, h.row) : null;
    close();
    if (focus) useApp.getState().focusTable(tableId, focus);
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.target instanceof HTMLInputElement || e.ctrlKey || e.altKey || e.metaKey) return;
    if (/^[1-4]$/.test(e.key) && slots[Number(e.key) - 1] !== undefined) return void (e.preventDefault(), setActive(Number(e.key) - 1));
    if (e.key.toLowerCase() === "d" && lines.length > 0) return void (e.preventDefault(), setDifferences((d) => !d));
  };
  const said = touched ? null : filledSaid(lineup.chosen);
  const own = isCharacterFile(schema);
  // The other way to stand the rows: the reference and the active slot's alone, as "Compare models" (PairPage). The
  // reference is its A, the active slot's its B.
  const two = pairOf(slots, reference, active);
  const title = "Lineup";

  return (
    <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label={title} data-lineup onKeyDown={onKey} className="fixed inset-x-0 top-12 bottom-0 z-40 flex flex-col bg-bg-0 text-left outline-none">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line bg-[var(--chrome-low)] pr-2.5 pl-3">
        <Button tone="ghost" icon={ArrowLeft} onClick={close} title="Back to the table as you left it (Escape)">Studio</Button>
        <span aria-hidden className="h-5 w-px bg-line" />
        <span aria-hidden className="flex h-5 w-5 items-center justify-center text-gold [&>svg]:h-5 [&>svg]:w-5"><RailMark page="lineup" /></span>
        <h1 className="text-base font-semibold text-text-0">{title}</h1>
        <p className="min-w-0 flex-1 truncate text-xs text-text-2">{info?.title}{client ? ` of ${client}` : ""}</p>
        <button type="button" data-to-pair disabled={!two} className={cx(seg(false), "disabled:opacity-50")}
          title={two ? `Compare pair: the reference and slot ${active + 1} alone, as "Compare models"` : "Compare pair: choose a slot other than the reference's, with a row in both"}
          onClick={() => two && showLineup({ tableId, list, slots: two, chosen: 2, pair: true })}>
          <Columns2 size={14} aria-hidden />Compare pair
        </button>
        <div role="group" aria-label="Turn every model" className="flex shrink-0 items-center gap-0.5">
          <button type="button" className={seg(false)} title="Every model from the front" onClick={() => setFace((f) => ({ to: "front", n: f.n + 1 }))}>Front</button>
          <button type="button" className={seg(false)} title="Every model from the side" onClick={() => setFace((f) => ({ to: "side", n: f.n + 1 }))}>Side</button>
          <button type="button" className={seg(false)} title="Fit each model to its own stage again" onClick={() => setFit((n) => n + 1)}><Maximize size={14} aria-hidden />Fit each</button>
        </div>
        <div role="group" aria-label="How the models are drawn" className="flex shrink-0 items-center gap-0.5 rounded-md border border-line bg-bg-1 p-0.5">
          {LOOKS.map((l, i) => <button key={l.id} type="button" aria-pressed={look === i} title={l.title} className={seg(look === i)} onClick={() => setLook(i)}>{l.label}</button>)}
        </div>
        <button type="button" aria-label="Close" title="Close (Escape)" className="flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={close}>
          <X size={15} />
        </button>
      </header>
      {(problem || said) && <p role={problem ? "alert" : "status"} className={cx("shrink-0 border-b border-line px-4 py-1.5 text-xs break-words", problem ? "text-err" : "text-text-2")}>{problem ?? said}</p>}

      <div className="grid min-h-0 flex-1 grid-cols-4 divide-x divide-line">
        {slots.map((index, i) => {
          const h = held[i] ?? null;
          const name = h ? h.row.name?.trim() || h.row.label : "";
          const f = h && facts ? rowFacts(h.row, facts) : null;
          const under = [f?.id ?? (h?.row.name ? h.row.label : null), f?.kind ?? null].filter((x): x is string => x !== null);
          return (
            <section key={i} aria-label={`Slot ${slotName(i)}${name ? `: ${name}` : ""}`} data-slot={i + 1} data-active={active === i || undefined} onMouseDown={() => setActive(i)}
              className={cx("flex min-h-0 min-w-0 flex-col border-t-2", reference === i ? "border-t-gold" : active === i ? "border-t-text-2" : "border-t-transparent")}>
              <header className="flex shrink-0 flex-col gap-1 px-3 pt-2 pb-2.5">
                <button type="button" aria-pressed={reference === i} disabled={index === null} onClick={() => setReference(i)}
                  title={reference === i ? "The reference: a tick on the other slots' bars marks its numbers" : "Make this slot the reference the others are measured against"}
                  className={cx("flex h-6 w-fit items-center gap-1.5 rounded-sm border px-1.5 text-xs font-medium", reference === i ? "border-[var(--home-tint-edge)] bg-bg-4 text-gold" : "border-line bg-bg-1 text-text-1 hover:text-text-0")}>
                  <Pin size={12} aria-hidden />{slotName(i)}{reference === i && " · Reference"}
                </button>
                <div className="flex min-w-0 items-center gap-1.5">
                  <h2 className="min-w-0 truncate text-lg font-semibold tracking-tight text-text-0" title={name}>{index === null ? "Empty slot" : h ? name : "Reading…"}</h2>
                  {h && (
                    <button type="button" aria-label={`Show ${name} in the table`} title="Show this row in the table, selected there" onClick={() => show(h)} className="flex h-6 w-6 shrink-0 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0">
                      <ArrowUpRight size={14} />
                    </button>
                  )}
                </div>
                <p className="flex h-4 min-w-0 items-center gap-1.5 truncate text-2xs text-text-2">
                  {under.map((s, n) => <span key={n} className={n === 0 ? "font-mono tabular" : "truncate"}>{n > 0 && <span aria-hidden className="mr-1.5">·</span>}{s}</span>)}
                </p>
              </header>
              <div className="flex min-h-[120px] flex-1 flex-col border-y border-line">
                {index === null ? (
                  <p className="m-auto px-4 text-center text-xs text-text-2">This list has no more rows for this slot.</p>
                ) : (
                  <Suspense fallback={<div className="flex-1" aria-busy="true" />}>
                    <RecordStage tableId={tableId} list={list} index={index} edits={NO_EDITS} own={own} revision={revision} bare={bare} />
                  </Suspense>
                )}
              </div>
              {lines.length > 0 && (
                <dl className="flex shrink-0 flex-col gap-2 px-3 py-3">
                  {lines.map((l) => {
                    const v = l.values[i] ?? null, ref = l.values[reference] ?? null;
                    const delta = differences && i !== reference ? deltaOf(v, ref) : null;
                    return (
                      <div key={l.stat.id} className="grid grid-cols-[minmax(0,6rem)_minmax(0,1fr)_auto] items-center gap-x-2.5 text-xs">
                        <dt className="truncate text-text-1">{l.stat.label}</dt>
                        <dd aria-hidden className="relative h-[3px] rounded-full bg-text-0/10">
                          <span className={cx("absolute inset-y-0 left-0 rounded-full", reference === i ? "bg-gold" : "bg-text-1")} style={{ width: `${barOf(v, l.most)}%` }} />
                          {i !== reference && ref !== null && ref > 0 && <span className="absolute top-[-4px] h-[11px] w-0.5 rounded-full bg-text-0" style={{ left: `calc(${barOf(ref, l.most)}% - 1px)` }} />}
                        </dd>
                        <dd className="flex min-w-[3.25rem] items-baseline justify-end gap-1.5 font-mono tabular text-text-0">
                          {delta !== null && <span data-delta className={cx("text-2xs", delta === "=" ? "text-text-3" : "text-text-1")}>{delta}</span>}
                          <span className="font-semibold">{v === null ? "–" : formatCount(v)}</span>
                        </dd>
                      </div>
                    );
                  })}
                </dl>
              )}
            </section>
          );
        })}
      </div>

      <div className="flex h-9 shrink-0 items-center gap-2 border-y border-line bg-bg-1 px-3">
        {pages.length > 0 ? (
          <>
            <div role="group" aria-label="Which numbers" className="flex items-center gap-0.5 rounded-md border border-line bg-bg-0 p-0.5">
              {pages.map((p, i) => <button key={p.id} type="button" aria-pressed={page === i} className={cx(seg(page === i), "h-6")} onClick={() => setPage(i)}>{p.label}</button>)}
            </div>
            <button type="button" aria-pressed={differences} disabled={lines.length === 0} title="Each number against the reference's: +, − or = (D)" className={cx(seg(differences), "h-6 disabled:opacity-50")} onClick={() => setDifferences((d) => !d)}>Differences</button>
            {lines.length === 0 && held.some((h) => h) && <span className="text-xs text-text-2">None of these rows has a number on this page.</span>}
          </>
        ) : (
          <span className="text-xs text-text-2">The rows of this list are models alone: there are no numbers to line up.</span>
        )}
        <span className="min-w-0 flex-1" />
        {held[reference] && <span className="flex min-w-0 items-center gap-1.5 truncate text-xs text-text-1"><Pin size={12} aria-hidden className="shrink-0 text-gold" /><span className="truncate">{held[reference]!.row.name?.trim() || held[reference]!.row.label}</span></span>}
      </div>

      <div className="flex h-[124px] shrink-0 items-stretch gap-3 bg-bg-0 px-3 py-2.5">
        <div className="flex w-[176px] shrink-0 flex-col justify-between">
          <p className="text-sm font-semibold text-text-0">Replace slot {slotName(active)}</p>
          {searchable(schema) && (
            <label className="flex h-8 items-center gap-2 rounded-sm border border-line bg-bg-1 px-2.5 text-sm focus-within:border-gold/60">
              <Search size={14} aria-hidden className="shrink-0 text-text-2" />
              <input type="text" role="searchbox" aria-label="Find a row by its name or number" placeholder="Name or ID" value={typed} onChange={(e) => setTyped(e.target.value)} className="min-w-0 flex-1 bg-transparent text-text-0 outline-none placeholder:text-text-3" />
            </label>
          )}
          <div role="group" aria-label="The slot a chosen row goes into" className="flex items-center gap-0.5 rounded-md border border-line bg-bg-1 p-0.5">
            {slots.map((_, i) => <button key={i} type="button" aria-pressed={active === i} title={`Slot ${slotName(i)}${reference === i ? ", the reference" : ""}`} className={cx(seg(active === i), "h-6 flex-1 justify-center px-0")} onClick={() => setActive(i)}>{reference === i ? <Pin size={12} aria-label="Reference" /> : null}{slotName(i)}</button>)}
          </div>
        </div>
        <ul aria-label={`Rows to put in slot ${slotName(active)}`} className="flex min-w-0 flex-1 items-stretch gap-1.5 overflow-x-auto pb-1">
          {offered?.rows.map((r) => {
            const name = r.name?.trim() || r.label;
            const at = slots.indexOf(r.index);
            return (
              <li key={r.index} className="shrink-0">
                <button type="button" data-offer={r.index} aria-pressed={at === active} onClick={() => put(r.index)}
                  title={at === active ? `${name} stands in slot ${slotName(active)}` : at >= 0 ? `${name} stands in slot ${slotName(at)}: it changes places with slot ${slotName(active)}` : `Put ${name} in slot ${slotName(active)}`}
                  className={cx("flex h-full w-[104px] flex-col items-center justify-center gap-1.5 rounded-md border px-1.5 text-center", at === active ? "border-[var(--home-tint-edge)] bg-bg-4" : "border-transparent bg-bg-1 hover:border-line-strong hover:bg-bg-2")}>
                  <span aria-hidden className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-bg-2 shadow-[inset_0_0_0_1px_var(--color-line-strong)]">
                    {r.icon ? <IconSprite cell={r.icon} size={32} label={name} from={info?.archiveId} quiet showInitial /> : <span className="text-base font-semibold text-text-2">{name.match(/^./u)?.[0]}</span>}
                  </span>
                  <span className="line-clamp-2 w-full text-2xs leading-tight break-words text-text-1">{name}</span>
                  {at >= 0 && at !== active && <span className="sr-only">, in slot {slotName(at)}</span>}
                </button>
              </li>
            );
          })}
          {offered && offered.rows.length === 0 && <li className="m-auto text-xs text-text-2">{typed.trim() ? "No row of this list has that name or number." : "This list has no rows."}</li>}
          {offered && typed.trim() !== "" && offered.matched > offered.rows.length && <li className="flex w-[124px] shrink-0 items-center px-2 text-2xs text-text-2">{formatCount(offered.matched - offered.rows.length)} more: type more of the name</li>}
        </ul>
      </div>

      <footer className="flex h-7 shrink-0 items-center gap-2 border-t border-line bg-[var(--chrome-low)] px-3 text-2xs text-text-2">
        <span className="truncate">Each model turns on its own stage · Drag to turn, wheel to zoom · Pin a reference: ticks mark its numbers · Nothing here changes the table</span>
        <span className="min-w-0 flex-1" />
        <span className="shrink-0 whitespace-nowrap"><kbd className="font-mono">1</kbd>–<kbd className="font-mono">{slots.length}</kbd> choose slot · <kbd className="font-mono">D</kbd> differences · <kbd className="font-mono">Esc</kbd> return</span>
      </footer>
    </div>
  );
}

const NO_EDITS: never[] = [];

export default function LineupLayer() {
  const open = useLineup((s) => s.open);
  const close = useCallback(() => useLineup.setState({ open: null }), []);
  if (!open) return null;
  const key = `${open.tableId}:${open.pair ? "pair" : "four"}:${open.slots.join(",")}`;
  return open.pair ? <PairPage key={key} lineup={open} close={close} /> : <Window key={key} lineup={open} close={close} />;
}
