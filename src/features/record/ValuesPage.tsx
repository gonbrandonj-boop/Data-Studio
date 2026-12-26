// "Compare values" (Direction D v31 `Borrow12`, studio12.jsx:4-26, with `Curtain13` and `Difference13`,
// compare13.jsx:2-13): the row in front (Current) and another row of its list (Reference) under the title line, their
// models side by side or one wiped over the other with a divider, their cameras one view at one scale. Beside them
// every value of the two, to be ticked; "Review" shows the ticked ones alone, and "Apply to table" writes them into
// the current row as one change of the table, undone like any other (compareRows.ts `takeValue`, through the table's
// own `run`). The rows are read as the old window reads them (compareRead.ts), which stays one press away for more
// rows, another client and the database. Nothing but the current row is ever written, and nothing before the apply.
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";
import { AlertTriangle, ArrowLeft, ArrowRight, BookOpen, Box, Check, ChevronDown, ChevronLeft, ChevronRight, ChevronsLeftRight, Circle, Columns2, Equal, FileText, Grid3x3, Link2, ListFilter, PencilLine, Scan, ShieldCheck, Table2, X, type LucideIcon } from "lucide-react";
import { api, errorMessage, type Step, type TableInfo } from "../../lib/api";
import { isCharacterFile } from "../../lib/tableNames";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { usePairCameras } from "../lineup/usePairCameras";
import { rowKey } from "../table/common";
import { readOwn } from "../table/ownTypes";
import { factColumns, rowFacts } from "../table/recordRow";
import { VALUES_TITLE } from "../table/rowDragRules.ts";
import { typedSet } from "../table/useCellEdit";
import type { Run } from "../table/useChange";
import { mayBeAnother, type Kind } from "./compareKinds.ts";
import { readAll, type Read } from "./compareRead.ts";
import { AS_DRAWN, type StageDisplay } from "./stageDisplay";
import {
  appliedSaid, isWipeKey, noteOf, planned, reviewOf, reviewStale, shareOf, shownLines, SPLIT_LEAST, SPLIT_MOST, SPLIT_START, splitAt, splitKey, splitSaid, spotDelta, spotOf, spotWord, stepped, valueLines, valuesSaid,
  type Reviewed, type ValueLine,
} from "./valuesRules.ts";

const RecordStage = lazy(() => import("./RecordStage"));

/** As many rows of the current item's type as are offered as a reference; as many rows before and after any other
 *  row. */
const FAMILY = 300, AROUND = 120;
const LOOKS: { id: string; label: string; title: string; icon: LucideIcon; display: StageDisplay }[] = [
  { id: "material", label: "Material", title: "As the game draws them", icon: Box, display: AS_DRAWN },
  { id: "clay", label: "Clay", title: "Without their textures: the shapes alone", icon: Circle, display: { ...AS_DRAWN, plain: true } },
  { id: "wireframe", label: "Wireframe", title: "As lines: every triangle's edges", icon: Grid3x3, display: { ...AS_DRAWN, wireframe: true } },
];
const SEG = "flex h-[27px] items-center gap-1.5 rounded-sm px-2.5 text-sm whitespace-nowrap";
const seg = (on: boolean) => cx(SEG, on ? "bg-[var(--hi)] text-gold-strong" : "text-text-1 hover:bg-bg-3 hover:text-text-0");
const TOOL = "flex h-[31px] w-8 shrink-0 items-center justify-center rounded-sm text-text-1 hover:bg-bg-3 hover:text-text-0";
const NO_EDITS: never[] = [];
const ROW = "grid grid-cols-[20px_minmax(0,1fr)_21%_13px_22%] items-center gap-[5px]";
/** A line whose values are words (a name, a choice by its name): the two values take the room the numbers' bar
 *  leaves free, so less of them is cut short. */
const WORDS = "grid grid-cols-[20px_minmax(0,30%)_minmax(0,1fr)_13px_minmax(0,1fr)] items-center gap-[5px]";

/** A row offered as the reference. */
interface Option { key: number; name: string; id: string | null }
const nameOf = (r: Read) => r.row.name?.trim() || r.row.label;
/** Under a row's name: its kind and its number, as the list has them; else what the form calls it. */
const underOf = (r: Read): string => [r.facts.kind, r.facts.id].filter((x): x is string => x !== null).join(" · ") || r.number;

export default function ValuesPage({ table, list, keys, places, kind, take, onMore, onClose }: {
  table: TableInfo;
  list: Step[];
  /** The current row and the reference it opens on (compareKinds.ts `Kind.by`: an item's key, another row's place). */
  keys: readonly [number, number];
  /** The places the two rows were asked for at, where they were (a row dropped, the row in front): what is read by
   *  a row's number is checked against them once, as the page opens. */
  places?: readonly [number, number];
  kind: Kind;
  /** The table can be edited: its one change at a time. */
  take?: Run;
  /** The old window on these rows: more rows, another client, the database. */
  onMore: (keys: number[]) => void;
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [step, setStep] = useState<"choose" | "review">("choose");
  const stepNow = useRef(step);
  stepNow.current = step;
  const closeNow = useRef(onClose);
  closeNow.current = onClose;
  /** The page is gone: an answer that comes after it changes nothing of it. */
  const gone = useRef(false);
  useEffect(() => { gone.current = false; return () => void (gone.current = true); }, []);
  // Escape goes back from the review first, and closes the page second.
  const back = useCallback(() => (stepNow.current === "review" ? setStep("choose") : closeNow.current()), []);
  useFocusTrap(box, back);
  // A tab chosen in the title line is where the user went: the page gives way to it.
  useEffect(() => useApp.subscribe((s, was) => void (s.activeTab !== was.activeTab && closeNow.current())), []);
  const toast = useApp((s) => s.toast);
  const client = useApp((s) => s.archives[table.archiveId]?.client?.name);

  // The two rows as their table holds them now, what is not saved yet included.
  const cur = keys[0];
  const [ref, setRef] = useState(keys[1]);
  const refNow = useRef(ref);
  refNow.current = ref;
  const revision = table.state.revision;
  const [got, setGot] = useState<{ a: Read; b: Read | null; of: number } | null>(null);
  const [fault, setFault] = useState<string | null>(null);
  /** The count of rows added to or removed from the list when the page first read it (compareKinds.ts `mayBeAnother`). */
  const shape0 = useRef<number | undefined>(undefined);
  useEffect(() => {
    let live = true;
    void readOwn(table.archiveId).then((own) => readAll(table, own, list, kind, 0, [cur, ref])).then(
      (all) => {
        if (!live) return;
        const a = all.find((r) => r.key === cur), b = all.find((r) => r.key === ref) ?? null;
        // Its place may hold another row now: nothing is shown as if it were the same row, and nothing is written.
        if (a && mayBeAnother(kind, a.identity, shape0.current, a.shape)) return void (toast("warn", `Rows were added or removed: ${VALUES_TITLE} was closed, since a place may hold another ${kind.one} now.`), closeNow.current());
        if (!a) return void (toast("warn", `The ${kind.one} this comparison was opened on is no longer in its list.`), closeNow.current());
        // As it opens, each row read by its number must be the row that was asked for by its place: where two rows
        // of the list share a number, the first of them would be shown, and a value given there would go to it.
        if (places && shape0.current === undefined && (a.index !== places[0] || (b && ref === keys[1] && b.index !== places[1])))
          return void (toast("warn", `Two ${kind.many} of this list share a number: they cannot be told apart here, so nothing is compared or changed.`), closeNow.current());
        shape0.current ??= a.shape;
        setGot({ a, b, of: ref });
        setFault(b ? null : "The reference is no longer in its list: choose another.");
      },
      (e: unknown) => live && setFault(errorMessage(e)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the list and the kind are the table's own and stay
  }, [table.tableId, cur, ref, revision]);
  const a = got?.a ?? null;
  // A reference just chosen is not shown as the one before.
  const b = got && got.of === ref ? got.b : null;

  const editable = !!take && table.editable;
  const lines = useMemo(() => (a && b ? valueLines(a.item, b.item, editable, kind.one) : []), [a, b, editable, kind.one]);
  const [onlyDiffers, setOnlyDiffers] = useState(true);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [reviewed, setReviewed] = useState<Reviewed[]>([]);
  const given = useMemo(() => planned(lines, ticked), [lines, ticked]);
  const review = step === "review";
  /** One press writes once: the table's own change is waited for. While it is, the table's new state (which may
   *  come before the change's own answer) is not said to be a change under the review. */
  const busy = useRef(false);
  const [writing, setWriting] = useState(false);
  const stale = review && !writing && reviewStale(reviewed, lines, given);
  const shown = useMemo(() => (review ? lines.filter((l) => reviewed.some((r) => r.id === l.id)) : shownLines(lines, onlyDiffers)), [review, lines, reviewed, onlyDiffers]);
  const [over, setOver] = useState<string | null>(null);
  const [last, setLast] = useState<string | null>(null);
  const spot = spotOf(shown, over, last !== null && ticked.has(last) ? last : null);
  const tick = (l: ValueLine, on: boolean) => {
    if (l.hold || review) return;
    setTicked((was) => { const next = new Set(was); if (on) next.add(l.id); else next.delete(l.id); return next; });
    setLast(on ? l.id : null);
  };
  const toReview = () => given.length > 0 && (setReviewed(reviewOf(given)), setStep("review"));
  const apply = () => {
    if (!take || !a || !b || busy.current || stale || fault || given.length === 0) return;
    busy.current = true;
    setWriting(true);
    const free = () => { busy.current = false; if (!gone.current) setWriting(false); };
    const rowPath = [...a.at.list, a.at.step];
    const writes = given.flatMap((g) => g.writes);
    const set = typedSet(table.tableId, { path: rowPath, rows: { list: a.at.list, count: a.count }, seen: a.seen }, valuesSaid(given.length), undefined, (seen) => api.tableSetFields(table.tableId, rowPath, writes, seen));
    // A page closed while its change was on its way closes nothing more: another page may stand there by then.
    void take(set, appliedSaid(given.length, nameOf(a), nameOf(b))).then((done) => (done ? gone.current || closeNow.current() : free()), free);
  };

  // The rows offered as the reference: an item's own type, any other row's neighbours; never the current row.
  const [family, setFamily] = useState<Option[]>([]);
  const place = a?.index;
  useEffect(() => {
    if (place === undefined) return;
    let live = true;
    const ask = kind.by === "key" ? api.tableView(table.tableId, list, 0, FAMILY, `type@${cur >> 8}`, []) : api.tableView(table.tableId, list, Math.max(0, place - AROUND), AROUND * 2, "", []);
    void ask.then(
      (v) => {
        if (!live) return;
        const at = factColumns(v.columns);
        setFamily(v.rows.filter((r) => !r.namePlaceholder).flatMap((r) => { const key = kind.by === "key" ? rowKey(v, r) : r.index; return key === cur ? [] : [{ key, name: r.name?.trim() || r.label, id: rowFacts(r, at).id }]; }));
      },
      // A list that could not be read is said: without it the page offers no other row, and would not say why.
      (e: unknown) => live && (setFamily([]), useApp.getState().toast("error", `The rows to compare with could not be listed: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the list and the kind are the table's own and stay
  }, [table.tableId, cur, place, revision]);
  const options = useMemo(() => (family.some((o) => o.key === ref) || !b ? family : [{ key: ref, name: nameOf(b), id: b.facts.id }, ...family]), [family, ref, b]);
  const pick = (key: number) => key !== cur && key !== refNow.current && (setRef(key), setTicked(new Set()), setLast(null), setOver(null));
  const stepRef = (by: 1 | -1) => { const to = options[stepped(options.length, options.findIndex((o) => o.key === ref), by)]; if (to) pick(to.key); };

  // The two cameras are one view, at one scale for both models (lineup/usePairCameras.ts).
  const { eyeA, eyeB, said, drawn, modelCame, resetBoth, turning, held: hold, onPaneKey } = usePairCameras(box, { linked: true, same: true, active: 0, sideKey: (i) => String(i === 0 ? cur : refNow.current) });
  const [look, setLook] = useState(0);
  const bareA = useMemo(() => ({ display: LOOKS[look]!.display, still: true, eye: eyeA, backdrop: "var(--val-stage-a)", onDraw: () => drawn(0), onModel: () => modelCame(0) }), [look, eyeA, drawn, modelCame]);
  const bareB = useMemo(() => ({ display: LOOKS[look]!.display, still: true, eye: eyeB, backdrop: "var(--val-stage-b)", onDraw: () => drawn(1), onModel: () => modelCame(1) }), [look, eyeB, drawn, modelCame]);
  const bares = [bareA, bareB] as const;

  // Side by side, or the reference wiped over the current row's model from the divider on.
  const [mode, setMode] = useState<"pair" | "wipe">("pair");
  const [split, setSplit] = useState(SPLIT_START);
  const stage = useRef<HTMLDivElement>(null);
  const pull = useRef<{ id: number; from: number } | null>(null);
  const onPull = (e: PointerEvent<HTMLDivElement>) => {
    const r = stage.current?.getBoundingClientRect();
    if (pull.current?.id === e.pointerId && r) setSplit(splitAt(e.clientX, r.left, r.width));
  };
  const centre = () => (resetBoth(), setSplit(SPLIT_START));
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.target instanceof HTMLSelectElement || (e.target instanceof HTMLInputElement && e.target.type !== "checkbox")) return;
    if (isWipeKey({ key: e.key, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, repeat: e.repeat, isComposing: e.nativeEvent.isComposing })) (e.preventDefault(), setMode((m) => (m === "pair" ? "wipe" : "pair")));
  };

  // Each step starts at its heading and at the top of its list.
  const title = useRef<HTMLHeadingElement>(null), listBox = useRef<HTMLDivElement>(null);
  // The heading takes the keyboard without being a stop of Tab's own round, so Tab from it would start the round
  // anew at the page's head (ui/focusTrap.ts): from here it goes on into the column, and Shift+Tab back to the head.
  const fromTitle = (e: KeyboardEvent<HTMLHeadingElement>) => {
    if (e.key !== "Tab" || e.ctrlKey || e.altKey || e.metaKey) return;
    const to = e.shiftKey
      ? box.current?.querySelector<HTMLElement>('header button[aria-label="Close comparison"]')
      : e.currentTarget.closest("aside")?.querySelector<HTMLElement>("button:not(:disabled), input:not(:disabled)");
    if (to) (e.preventDefault(), e.stopPropagation(), to.focus());
  };
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
    // Set, not `scrollTo`: that answers with a promise in a newer WebView2, which an effect must not hand back.
    if (listBox.current) listBox.current.scrollTop = 0;
  }, [step]);

  const note = noteOf({ editable, stale, dirty: table.state.dirty, problem: fault });
  const sides = [a, b] as const;
  const own = isCharacterFile(table.schemaId);
  const file = table.title.split(/[\\/]/).at(-1) ?? table.title;
  const ready = a !== null && b !== null;

  return (
    <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label={VALUES_TITLE} data-values data-mode={mode} data-step={step} onKeyDown={onKey}
      className="values-page fixed inset-x-0 top-12 bottom-0 z-40 grid grid-cols-[minmax(0,1fr)_clamp(338px,28vw,488px)] grid-rows-[57px_minmax(0,1fr)_33px] overflow-hidden bg-bg-1 text-left text-base outline-none [@media(max-height:790px)]:grid-rows-[48px_minmax(0,1fr)_29px]">
      <header className="col-span-2 flex min-w-0 items-center gap-[9px] border-b border-line bg-[var(--chrome-low)] pr-[17px] pl-[13px]">
        <Button tone="ghost" icon={ArrowLeft} onClick={onClose} title="Back to the table as you left it">Studio</Button>
        <span aria-hidden className="h-5 w-px shrink-0 bg-line" />
        <h1 className="shrink-0 text-lg font-semibold tracking-[-0.03em] text-text-0 max-[1260px]:text-md">{VALUES_TITLE}</h1>
        <span aria-hidden className="mx-1.5 h-4 w-px shrink-0 bg-line-strong max-[1260px]:hidden" />
        <p className="min-w-0 flex-1 truncate text-sm text-text-3"><span className="max-[1260px]:hidden">{[client, file].filter(Boolean).join(" · ")}</span></p>
        <div role="group" aria-label="How the two models stand" className="flex shrink-0 items-center gap-0.5 rounded-md border border-line bg-[var(--well)] p-[3px]">
          <button type="button" data-values-mode="pair" aria-pressed={mode === "pair"} title="Side by side" className={seg(mode === "pair")} onClick={() => setMode("pair")}><Columns2 size={16} aria-hidden />Pair</button>
          <button type="button" data-values-mode="wipe" aria-pressed={mode === "wipe"} title="Wipe comparison (W)" className={seg(mode === "wipe")} onClick={() => setMode("wipe")}><ChevronsLeftRight size={16} aria-hidden />Wipe</button>
        </div>
        <div role="group" aria-label="How the models are drawn" className="flex shrink-0 items-center gap-0.5 rounded-md border border-line bg-[var(--well)] p-[3px]">
          {LOOKS.map((l, i) => <button key={l.id} type="button" aria-pressed={look === i} title={l.title} className={seg(look === i)} onClick={() => setLook(i)}>{l.label}</button>)}
        </div>
        <button type="button" data-values-centre aria-label="Center comparison" title="Center comparison: both cameras as a fit shows them, the divider in the middle" className={TOOL} onClick={centre}><Scan size={16} aria-hidden /></button>
        <button type="button" aria-label="Close comparison" title="Close comparison (Escape)" className={TOOL} onClick={onClose}><X size={16} aria-hidden /></button>
      </header>

      <div className="grid min-h-0 min-w-0 grid-rows-[100px_minmax(0,1fr)_68px] [@media(max-height:790px)]:grid-rows-[81px_minmax(0,1fr)_52px]">
        <div className="grid min-w-0 grid-cols-2">
          {([0, 1] as const).map((i) => {
            const r = sides[i];
            return (
              <div key={i} data-side={i} data-values-id={i} className={cx("values-id relative flex min-w-0 flex-col justify-center px-[22px] max-[1260px]:px-3.5", i === 1 && "border-l border-line-strong")}>
                <p className="flex items-center gap-1.5 text-xs tracking-[0.01em] text-[var(--val-own)]">{i === 0 ? <PencilLine size={15} aria-hidden /> : <BookOpen size={15} aria-hidden />}{i === 0 ? "Current" : "Reference"}</p>
                {i === 0 || review ? (
                  <h2 className="truncate text-xl leading-[28.6px] font-semibold tracking-[-0.036em] text-text-0 max-[1260px]:text-lg" title={r ? nameOf(r) : undefined}>{r ? nameOf(r) : "Reading…"}</h2>
                ) : (
                  <label className="relative flex max-w-[calc(100%-59px)] items-center gap-2 self-start rounded-sm focus-within:outline-2 focus-within:outline-offset-[3px] focus-within:outline-gold">
                    <span role="heading" aria-level={2} className="truncate text-xl leading-[28.6px] font-semibold tracking-[-0.036em] text-text-0 max-[1260px]:text-lg">{r ? nameOf(r) : fault ? "No reference" : "Reading…"}</span>
                    <ChevronDown size={16} aria-hidden className="shrink-0 text-[var(--val-own)]" />
                    <select aria-label="Reference record" value={ref} onChange={(e) => pick(Number(e.target.value))} className="absolute inset-0 cursor-pointer opacity-0">
                      {/* A reference that is gone still has its line here: without it the list would show its first row as the one chosen, and choosing that row would choose nothing. */}
                      {!options.some((o) => o.key === ref) && <option value={ref} disabled>No reference</option>}
                      {options.map((o) => <option key={o.key} value={o.key}>{o.id ? `${o.name} · ${o.id}` : o.name}</option>)}
                    </select>
                  </label>
                )}
                <p className="truncate text-sm text-text-3">{r ? underOf(r) : " "}</p>
                {i === 1 && !review && (
                  <div className="absolute top-1/2 right-3.5 flex -translate-y-1/2 gap-[3px] max-[1260px]:right-2">
                    {([-1, 1] as const).map((by) => (
                      <button key={by} type="button" data-values-step={by} disabled={options.length < 2} aria-label={by < 0 ? "Previous reference" : "Next reference"} title={by < 0 ? "Previous reference" : "Next reference"} onClick={() => stepRef(by)}
                        className="flex size-[29px] items-center justify-center rounded-sm border border-line-strong/70 bg-[var(--well)] text-text-1 hover:text-[var(--val-ref)] disabled:opacity-45">
                        {by < 0 ? <ChevronLeft size={16} aria-hidden /> : <ChevronRight size={16} aria-hidden />}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>

        <div ref={stage} data-values-stage className="relative min-h-0 min-w-0 overflow-hidden" style={{ "--split": `${split}%` } as CSSProperties}>
          {([0, 1] as const).map((i) => {
            const r = sides[i];
            return (
              <div key={i} role="application" tabIndex={0} data-pair-scene={i} aria-label={`Orbit the ${i === 0 ? "current" : "reference"} model${r ? `, ${nameOf(r)}` : ""}. Drag or the arrows turn both, the wheel or plus and minus zoom, 0 puts the view back`}
                onKeyDown={(e) => onPaneKey(e, i)} onDoubleClick={centre} onPointerDown={() => hold(i)} onPointerUp={() => hold(null)} onPointerCancel={() => hold(null)}
                className={cx("pair-scene absolute inset-y-0 cursor-grab outline-none active:cursor-grabbing", mode === "wipe" ? "inset-x-0" : i === 0 ? "left-0 w-1/2" : "left-1/2 w-1/2 border-l border-line-strong", mode === "wipe" && i === 1 && "[clip-path:inset(0_0_0_var(--split))]")}>
                {r && (
                  <Suspense fallback={<div className="h-full" aria-busy="true" />}>
                    <div className="flex h-full min-h-0 flex-col">
                      <RecordStage tableId={table.tableId} list={list} index={r.index} edits={NO_EDITS} own={own} revision={revision} bare={bares[i]} />
                    </div>
                  </Suspense>
                )}
                {mode === "pair" && said[i] && <span data-pair-zoom className="pointer-events-none absolute right-4 bottom-[15px] font-mono text-2xs text-text-1 tabular">{said[i]!.zoom}%</span>}
                {turning === i && said[i] && <output data-pair-turn className="pointer-events-none absolute top-2.5 left-1/2 -translate-x-1/2 pair-turn rounded-sm px-2 py-1 font-mono text-sm tabular">{said[i]!.yaw}° · {said[i]!.pitch}°</output>}
              </div>
            );
          })}
          {mode === "pair" ? (
            <span data-values-link title="Linked cameras" className="values-link pointer-events-none absolute top-1/2 left-1/2 z-10 flex size-9 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full"><Link2 size={18} aria-hidden /><span className="sr-only">Linked cameras</span></span>
          ) : (
            <div role="slider" tabIndex={0} data-values-split aria-label="Model divider" aria-orientation="horizontal" aria-valuemin={SPLIT_LEAST} aria-valuemax={SPLIT_MOST} aria-valuenow={split} aria-valuetext={splitSaid(split)}
              title="Drag, or the arrows: the current model on its left, the reference on its right"
              onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), (pull.current = { id: e.pointerId, from: split }))} onPointerMove={onPull} onPointerUp={() => void (pull.current = null)}
              onPointerCancel={() => { if (pull.current) setSplit(pull.current.from); pull.current = null; }} onDoubleClick={() => setSplit(SPLIT_START)}
              onKeyDown={(e) => { const to = e.ctrlKey || e.altKey || e.metaKey ? undefined : splitKey(e.key, e.shiftKey, split); if (to !== undefined) (e.preventDefault(), e.stopPropagation(), setSplit(to)); }}
              className="values-split absolute inset-y-0 left-[var(--split)] z-10 w-7 -translate-x-1/2 cursor-ew-resize touch-none outline-none">
              <span aria-hidden className="values-knob absolute top-[12%] left-1/2 flex size-[37px] -translate-x-1/2 items-center justify-center rounded-full"><ChevronsLeftRight size={21} /></span>
            </div>
          )}
        </div>

        <div data-values-foot className="grid min-w-0 grid-cols-[minmax(0,1fr)_minmax(130px,21%)_minmax(0,1fr)] items-center border-t border-line-strong/70 bg-bg-0 px-[26px] max-[1260px]:px-4">
          {spot ? (
            <>
              <div className="flex min-w-0 items-center gap-4 max-[1260px]:gap-2">
                <b className="max-w-[45%] shrink-0 truncate text-lg font-semibold tracking-[-0.025em] text-[var(--val-cur)] tabular max-[1260px]:text-base" title={spot.now}>{spot.now}</b>
                {spot.a !== null && <span aria-hidden className="values-rail flex h-1 min-w-0 flex-1 justify-end rounded-full bg-line"><i className="values-bar block h-full rounded-full bg-[var(--val-cur)]" style={{ width: `${shareOf(spot.a, spot)}%` }} /></span>}
              </div>
              <div className="flex min-w-0 flex-col items-center gap-0.5 px-2 text-center">
                <b className="max-w-full truncate text-sm font-semibold text-text-0">{spot.label}</b>
                <small className="max-w-full truncate text-2xs text-text-3">{[spotWord(spot, ticked.has(spot.id), review), spotDelta(spot)].filter(Boolean).join(" · ")}</small>
              </div>
              <div className="flex min-w-0 items-center justify-end gap-4 max-[1260px]:gap-2">
                {spot.b !== null && <span aria-hidden className="values-rail flex h-1 min-w-0 flex-1 rounded-full bg-line"><i className="values-bar block h-full rounded-full bg-[var(--val-ref)]" style={{ width: `${shareOf(spot.b, spot)}%` }} /></span>}
                <b className="max-w-[45%] shrink-0 truncate text-lg font-semibold tracking-[-0.025em] text-[var(--val-ref)] tabular max-[1260px]:text-base" title={spot.then}>{spot.then}</b>
              </div>
            </>
          ) : (
            <p className="col-span-3 truncate text-center text-sm text-text-3">{ready ? "These values match." : fault ?? "Reading…"}</p>
          )}
        </div>
      </div>

      <aside aria-label={review ? "The values that will change" : "The values of the two rows"} className="flex min-h-0 min-w-0 flex-col border-l border-line bg-bg-0">
        <div className="shrink-0 px-5 pt-[18px] pb-3.5 [@media(max-height:790px)]:pt-3 [@media(max-height:790px)]:pb-2">
          <h2 ref={title} tabIndex={-1} data-values-title onKeyDown={fromTitle} className="text-xl leading-[27.3px] font-semibold tracking-[-0.035em] text-text-0 outline-none">{review ? "Check the change" : "Copy values"}</h2>
          <p className="mt-[5px] max-h-[3.1em] overflow-y-auto text-sm leading-[1.52] text-text-1">
            {review ? <>Only the checked values will change in <b className="font-semibold text-text-0">{a ? nameOf(a) : ""}</b>.</> : !editable ? "This table is read only. You can inspect the differences." : <>Select fields to update on <b className="font-semibold text-text-0">{a ? nameOf(a) : "the current row"}</b>.</>}
          </p>
          {review ? (
            <p className="mt-2.5 flex h-[27px] items-center gap-[7px] truncate text-sm text-gold-strong"><FileText size={16} aria-hidden className="shrink-0" /><span className="truncate">{[file, client, a ? underOf(a) : null].filter(Boolean).join(" · ")}</span></p>
          ) : (
            <div className="mt-2.5 flex flex-wrap items-center gap-x-4 gap-y-1">
              <button type="button" data-values-only aria-pressed={!onlyDiffers} className="flex h-[27px] items-center gap-[7px] rounded-sm text-sm text-gold-strong hover:underline" onClick={() => setOnlyDiffers((on) => !on)}>
                {onlyDiffers ? <Equal size={16} aria-hidden /> : <ListFilter size={16} aria-hidden />}{onlyDiffers ? "Show equal values" : "Differences only"}
              </button>
              <button type="button" data-values-more title="The window of this comparison: more rows beside these, the same row in another open client, and the row as the database has it" className="flex h-[27px] items-center gap-[7px] rounded-sm text-sm text-text-1 hover:text-text-0 hover:underline" onClick={() => onMore([cur, ref])}>
                <Table2 size={15} aria-hidden />Full comparison…
              </button>
            </div>
          )}
        </div>
        <div aria-hidden className={cx(ROW, "h-[35px] shrink-0 bg-[var(--chrome-low)] pr-7 pl-[18px] text-xs text-text-3")}>
          <span /><span>Property</span><span className="text-right text-[var(--val-cur)]">Current</span><span /><span className="text-right text-[var(--val-ref)]">{review ? "Proposed" : "Reference"}</span>
        </div>
        <div ref={listBox} data-values-list className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]" onPointerLeave={() => setOver(null)}>
          {shown.map((l) => {
            const on = !l.hold && ticked.has(l.id);
            return (
              <label key={l.id} data-values-line={l.label} data-held={l.hold?.word} data-on={on || undefined} data-spot={spot?.id === l.id || undefined} title={l.hold?.why} onPointerEnter={() => setOver(l.id)} onFocus={() => setOver(l.id)}
                className={cx(l.a === null ? WORDS : ROW, "values-line relative min-h-[58px] border-b border-line/75 px-[18px] [@media(max-height:790px)]:min-h-12", l.hold ? "cursor-default" : !review && "cursor-pointer")}>
                <input type="checkbox" className="values-check size-4" checked={on} disabled={l.hold !== null || review} aria-label={`Copy ${l.label}`} aria-description={l.hold?.why ?? `${l.now} to ${l.then}`} onChange={(e) => tick(l, e.target.checked)} />
                <span className="min-w-0 pl-1">
                  <span className="block truncate text-base font-medium" title={l.unit ? `${l.label} (${l.unit})` : l.label}>{l.label}</span>
                  {l.hold && <small className="block truncate text-2xs font-medium">{l.hold.word}</small>}
                </span>
                <code className="values-now truncate text-right font-mono text-sm" title={l.now}>{l.now}</code>
                <ArrowRight size={13} aria-hidden className="text-text-3" />
                <code className="values-then truncate text-right font-mono text-sm" title={l.then}>{l.then}</code>
                {l.a !== null && l.b !== null && (
                  <span aria-hidden className="values-track absolute right-[18px] bottom-2 left-[56%] h-0.5 rounded-full bg-line">
                    <i className="block h-full rounded-full bg-[var(--val-ref)] opacity-70" style={{ width: `${shareOf(l.b, l)}%` }} />
                    <u className="absolute -top-[3px] h-2 w-0.5 -translate-x-full rounded-full bg-[var(--val-cur)]" style={{ left: `max(2px, ${shareOf(l.a, l)}%)` }} />
                  </span>
                )}
              </label>
            );
          })}
          {shown.length === 0 && (
            <div data-values-match className="flex h-full flex-col items-center justify-center gap-1.5 px-5 text-center">
              {ready && lines.length > 0 ? <><Equal size={22} aria-hidden className="text-text-3" /><b className="text-sm text-text-0">These values match.</b><span className="text-xs text-text-3">Nothing differs between the two rows.</span></> : <span className="text-xs text-text-3">{fault ?? (ready ? "These two rows have no values in common." : "Reading…")}</span>}
            </div>
          )}
        </div>
        <div className="values-summary shrink-0 border-t border-line px-[18px] py-[15px] [@media(max-height:790px)]:px-3.5 [@media(max-height:790px)]:py-3">
          <p role="status" data-values-note className={cx("flex items-center gap-[9px] text-sm", note.tone === "bad" ? "text-err" : "text-text-1")}>
            {note.tone === "bad" ? <AlertTriangle size={16} aria-hidden className="shrink-0" /> : <ShieldCheck size={16} aria-hidden className="shrink-0 text-ok" />}<span className="min-w-0 truncate" title={note.text}>{note.text}</span>
          </p>
          <div className="mt-3 flex items-center justify-between gap-[9px]">
            <Button tone="ghost" className="h-[34px] text-md" data-values-back onClick={back}>{review ? "Back" : "Cancel"}</Button>
            {review ? (
              <Button tone="primary" className="h-[34px] gap-[9px] px-4 text-md font-semibold" data-values-apply title="Apply the checked values: one change of the table, which Undo takes back" disabled={!editable || stale || fault !== null || given.length === 0} onClick={apply}>Apply to table<Check size={16} aria-hidden /></Button>
            ) : (
              <Button tone="primary" className="h-[34px] gap-[9px] px-4 text-md font-semibold" data-values-review title="Review selected fields" disabled={!editable || fault !== null || given.length === 0} onClick={toReview}>
                Review<b className="rounded-sm bg-black/15 px-1 text-2xs leading-[14.4px] font-semibold tabular">{given.length}</b><ArrowRight size={16} aria-hidden />
              </Button>
            )}
          </div>
        </div>
      </aside>

      <footer className="col-span-2 flex min-w-0 items-center gap-[9px] border-t border-line bg-[var(--chrome-low)] px-[17px] text-xs text-text-3">
        <Link2 size={16} aria-hidden className="shrink-0 text-gold-strong" />
        <span className="truncate">Linked cameras · Shared scale</span>
        <span className="min-w-0 flex-1" />
        <span className="flex shrink-0 items-center gap-[15px] whitespace-nowrap">
          <span><kbd className="mr-2 font-mono text-2xs">W</kbd>{mode === "pair" ? "Wipe" : "Side by side"}</span><span aria-hidden className="h-4 w-px bg-line-strong" />
          <span className="max-[900px]:hidden">Drag to orbit</span><span aria-hidden className="h-4 w-px bg-line-strong max-[900px]:hidden" />
          <span className="max-[900px]:hidden">Wheel to zoom</span><span aria-hidden className="h-4 w-px bg-line-strong max-[900px]:hidden" />
          <span><kbd className="mr-2 font-mono text-2xs">Esc</kbd>{review ? "Back" : "Close"}</span>
        </span>
      </footer>
    </div>
  );
}
