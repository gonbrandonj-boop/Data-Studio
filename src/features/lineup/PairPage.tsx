// "Compare models" (Direction D v31 `Pair9`, studio9.jsx:2-133): two rows side by side under the title line, A and B,
// each with its model on a stage of its own. The two cameras are linked (one view for both) or each its own; "Same
// scale" draws the smaller model as much smaller as it is. Beside them the numbers both rows have, B measured against
// A; at the foot the rows to load into either side. A side can be the same record of another open client. The page
// reads the tables and writes nothing.
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { ArrowLeft, ArrowUpRight, ArrowLeftRight, Box, Boxes, ChevronDown, Circle, Columns2, Equal, Grid3x3, Info, Link2, ListFilter, MousePointer2, Ruler, Scan, Search, Unlink2, X, type LucideIcon } from "lucide-react";
import { api, errorMessage, type GridView, type RowView } from "../../lib/api";
import { jump } from "../../lib/back";
import { formatCount } from "../../lib/format";
import { quickLabelOf } from "../../lib/legacy/quick";
import { focusOn } from "../../lib/recordRules";
import { isCharacterFile } from "../../lib/tableNames";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { RailMark } from "../../components/frame/RailMark";
import { wordsFilter } from "../record/goods";
import { nameView } from "../record/names";
import { AS_DRAWN, type StageDisplay } from "../record/stageDisplay";
import { IconSprite, useClientIcons } from "../table/IconSprite";
import { useOwnNames } from "../table/ownTypes";
import { factColumns, rowFacts } from "../table/recordRow";
import { noteSecond, showLineup, type Lineup } from "./ask";
import { deltaSaid, differentSaid, differing, fillOf, pairLines, stripKey } from "./pairRules";
import { sideIn, type Side } from "./pairSide";
import { monsterFilter, pairWidened, searchable } from "./rules";
import { other, usePairCameras, type At } from "./usePairCameras";

const RecordStage = lazy(() => import("../record/RecordStage"));

const OFFERED = 60, READ = 160;
const LOOKS: { id: string; label: string; title: string; icon: LucideIcon; display: StageDisplay }[] = [
  { id: "material", label: "Material", title: "As the game draws them", icon: Box, display: AS_DRAWN },
  { id: "clay", label: "Clay", title: "Without their textures: the shapes alone", icon: Circle, display: { ...AS_DRAWN, plain: true } },
  { id: "wireframe", label: "Wireframe", title: "As lines: every triangle's edges", icon: Grid3x3, display: { ...AS_DRAWN, wireframe: true } },
];
const SEG = "flex h-[27px] items-center gap-1.5 rounded-sm px-2.5 text-sm font-medium whitespace-nowrap";
const seg = (on: boolean) => cx(SEG, on ? "bg-[var(--hi)] text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0");
const TOOL = "flex h-[31px] shrink-0 items-center gap-[7px] rounded-sm px-[9px] text-sm font-medium whitespace-nowrap";
const LETTER = ["A", "B"] as const;
const NO_EDITS: never[] = [];
/** How far a strip's card is moved before it is a drag, in pixels. */
const DRAG_FROM = 6;

/** One side's row as its table has it now. */
interface Held { head: GridView; row: RowView; /** The side it was read for. */ of: string }

export default function PairPage({ lineup, close }: { lineup: Lineup; close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useFocusTrap(box, close);
  const [sides, setSides] = useState<[Side, Side]>(() => {
    const a = { tableId: lineup.tableId, list: lineup.list, index: lineup.slots[0] ?? 0 };
    return [a, { ...a, index: lineup.slots[1] ?? a.index }];
  });
  const sidesNow = useRef(sides);
  sidesNow.current = sides;
  // B is where a chosen row goes first, as the reference opens it: A is what was in front.
  const [active, setActive] = useState<At>(1);
  const infoA = useApp((s) => s.tables[sides[0].tableId]), infoB = useApp((s) => s.tables[sides[1].tableId]);
  const infos = [infoA, infoB] as const;
  const archives = useApp((s) => s.archives);
  const clientOf = (i: At) => (infos[i] ? archives[infos[i]!.archiveId]?.client?.name : undefined);
  const clients = useMemo(() => Object.entries(archives).flatMap(([id, a]) => (a.client ? [{ id: Number(id), name: a.client.name }] : [])), [archives]);
  const schema = infoA?.schemaId ?? "";
  // A table closed under the page: there is nothing left to compare.
  const gone = infoA === undefined || infoB === undefined;
  useEffect(() => void (gone && close()), [gone, close]);
  // A tab chosen in the title line is where the user went: the page gives way to it.
  useEffect(() => useApp.subscribe((s, was) => void (s.activeTab !== was.activeTab && close())), [close]);

  const ownA = useOwnNames(infoA?.archiveId ?? 0), ownB = useOwnNames(infoB?.archiveId ?? 0);
  const [got, setGot] = useState<[Held | null, Held | null]>([null, null]);
  const [problem, setProblem] = useState<string | null>(null);
  const revA = infoA?.state.revision ?? 0, revB = infoB?.state.revision ?? 0;
  const sideKey = (s: Side) => `${s.tableId}:${JSON.stringify(s.list)}:${s.index}`;
  const keys = sides.map(sideKey).join("|");
  useEffect(() => {
    let live = true;
    const read = (s: Side, own: typeof ownA) => api.tableView(s.tableId, s.list, s.index, 1, "", []).then((raw): Held | null => { const head = nameView(raw, "", own); return head.rows[0]?.index === s.index ? { head, row: head.rows[0], of: sideKey(s) } : null; });
    void Promise.all([read(sides[0], ownA), read(sides[1], ownB)]).then(
      (now) => live && (setGot([now[0], now[1]]), setProblem(now[0] && now[1] ? null : "A row of this comparison is no longer in its list.")),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [keys, revA, revB, ownA, ownB]); // eslint-disable-line react-hooks/exhaustive-deps
  // A side whose row is another by now is not drawn from what was read for the one before.
  const held = useMemo(() => sides.map((s, i) => (got[i] && got[i]!.of === sideKey(s) ? got[i]! : null)) as [Held | null, Held | null], [got, sides]);
  const nameOf = (h: Held | null) => (h ? h.row.name?.trim() || h.row.label : "");

  // What the two numbers lists hold: every number both rows have, B less A.
  const lines = useMemo(() => pairLines(schema, held[0] && { row: held[0].row, columns: held[0].head.columns }, held[1] && { row: held[1].row, columns: held[1].head.columns }), [schema, held]);
  const [only, setOnly] = useState(false);
  const differ = differing(lines);
  const shownLines = only ? lines.filter((l) => l.delta !== 0) : lines;

  // The two cameras (usePairCameras.ts): linked or each its own, at each model's fit or at one scale for both. The
  // page says which; the hook reads and gives the views.
  const [linked, setLinked] = useState(true);
  const [same, setSame] = useState(false);
  const activeNow = useRef(active);
  activeNow.current = active;
  const { eyeA, eyeB, said, drawn, modelCame, rescale, reset, resetBoth, relink, swapViews, forget, turning, held: hold, onPaneKey } = usePairCameras(box, { linked, same, active, sideKey: (i) => sideKey(sidesNow.current[i]) });
  const link = (on: boolean) => (setLinked(on), relink(on));
  const scaleAs = (to: boolean) => (setSame(to), rescale(to));
  const swap = () => {
    const [a, b] = sidesNow.current;
    // Each view goes with its row.
    swapViews([sideKey(a), sideKey(b)]);
    asked.current = [asked.current[0] + 1, asked.current[1] + 1];
    setSides([b, a]);
    setActive((x) => other(x));
  };

  const [look, setLook] = useState(0);
  const bareA = useMemo(() => ({ display: LOOKS[look]!.display, still: true, eye: eyeA, backdrop: "var(--pair-stage-a)", onDraw: () => drawn(0), onModel: () => modelCame(0) }), [look, drawn, modelCame]);
  const bareB = useMemo(() => ({ display: LOOKS[look]!.display, still: true, eye: eyeB, backdrop: "var(--pair-stage-b)", onDraw: () => drawn(1), onModel: () => modelCame(1) }), [look, drawn, modelCame]);
  const bares = [bareA, bareB] as const;

  // A row into a side: from the strip, by a press, Enter in the search, or a card dragged onto a model.
  /** How often each side was given a row: an answer that took its time (another client's table) is for the side as
   *  it was asked, and is dropped where the side has been given another row since. */
  const asked = useRef<[number, number]>([0, 0]);
  const put = (i: At, row: number) => {
    const s = sidesNow.current[i];
    forget(i);
    asked.current[i] += 1;
    if (i === 1) noteSecond(s.tableId, row);
    setSides((was) => (i === 0 ? [{ ...was[0], index: row }, was[1]] : [was[0], { ...was[1], index: row }]));
  };
  /** The same record of another open client in side `i`. */
  const fromClient = (i: At, archiveId: number) => {
    const h = held[i], info = infos[i];
    if (!h || !info || archiveId === info.archiveId) return;
    const mine = (asked.current[i] += 1);
    void sideIn(archiveId, info.title, h.head, h.row).then(
      (side) => {
        if (asked.current[i] !== mine) return;
        if (typeof side === "string") return useApp.getState().toast("info", side);
        forget(i);
        setSides((was) => (i === 0 ? [side, was[1]] : [was[0], side]));
      },
      (e: unknown) => asked.current[i] === mine && useApp.getState().toast("warn", errorMessage(e)),
    );
  };
  /** The row in its table's own tab, selected there; the page gives way. */
  const show = (i: At) => {
    const h = held[i], info = infos[i], s = sides[i];
    if (!h || !info) return;
    const focus = typeof s.list[0] === "string" ? focusOn(s.list[0], h.head, h.row) : null;
    close();
    void jump(() => useApp.getState().openTable(info.archiveId, info.entry, focus ?? undefined));
  };

  // The strip at the foot: rows of the active side's table; the words find them, else the rows around the side's own.
  const [typed, setTyped] = useState("");
  const [read, setRead] = useState<{ rows: RowView[]; matched: number; /** The list and the words it was read for. */ of: string } | null>(null);
  const from = sides[active], fromInfo = infos[active];
  useClientIcons(fromInfo?.archiveId ?? null);
  const fromRev = fromInfo?.state.revision ?? 0;
  const offerKey = `${from.tableId}:${JSON.stringify(from.list)}:${typed}`;
  // The cards are the ones read for this list and these words: a press or Enter never loads a row of the list before.
  const offered = read && read.of === offerKey ? read : null;
  /** Enter pressed before its words were answered: the first row found is loaded when they are. */
  const entered = useRef<string | null>(null);
  useEffect(() => {
    let live = true;
    const filter = schema === "ITEM" ? wordsFilter(typed) : schema === "MONS" ? monsterFilter(typed) : "";
    const timer = setTimeout(() => {
      api.tableView(from.tableId, from.list, filter ? 0 : Math.max(0, from.index - 4), filter ? OFFERED : READ, filter, []).then(
        (v) => {
          if (!live) return;
          const rows = filter ? v.rows : v.rows.filter((r) => !r.namePlaceholder || r.index === from.index).slice(0, OFFERED);
          setRead({ rows, matched: filter ? v.matched : v.count, of: offerKey });
          if (entered.current === offerKey && rows[0]) put(activeNow.current, rows[0].index);
          entered.current = null;
        },
        (e: unknown) => live && (setRead({ rows: [], matched: 0, of: offerKey }), setProblem(errorMessage(e))),
      );
    }, typed ? 160 : 0);
    return () => (live = false, clearTimeout(timer));
  }, [from.tableId, JSON.stringify(from.list), schema, typed, typed ? 0 : from.index, fromRev]); // eslint-disable-line react-hooks/exhaustive-deps

  // A card of the strip dragged onto a model (pointer events: the window's own file drop takes the browser's drag).
  const press = useRef<{ row: number; name: string; x: number; y: number; id: number; moved: boolean } | null>(null);
  const dragged = useRef(false);
  const [drag, setDrag] = useState<{ name: string; x: number; y: number; over: At | null } | null>(null);
  const paneAt = (x: number, y: number): At | null => { const p = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-pair-pane]")?.dataset.pairPane; return p === "0" ? 0 : p === "1" ? 1 : null; };
  const onCardDown = (e: PointerEvent<HTMLButtonElement>, row: number, name: string) => {
    setDrag(null);
    if (e.button !== 0 || e.pointerType === "touch") return void (press.current = null);
    press.current = { row, name, x: e.clientX, y: e.clientY, id: e.pointerId, moved: false };
    // The card follows the pointer from the press on, wherever it goes: a flick off its edge is still its drag.
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onCardMove = (e: PointerEvent<HTMLButtonElement>) => {
    const p = press.current;
    if (!p || p.id !== e.pointerId) return;
    // No button held: the press ended where no card heard it.
    if (!(e.buttons & 1)) return void ((press.current = null), setDrag(null));
    if (!p.moved && Math.hypot(e.clientX - p.x, e.clientY - p.y) < DRAG_FROM) return;
    p.moved = true;
    setDrag({ name: p.name, x: e.clientX, y: e.clientY, over: paneAt(e.clientX, e.clientY) });
  };
  const onCardUp = (e: PointerEvent<HTMLButtonElement>, cancelled = false) => {
    const p = press.current;
    press.current = null;
    setDrag(null);
    if (!p?.moved) return;
    dragged.current = true; // the press that ends a drag is not a press on the card
    window.setTimeout(() => void (dragged.current = false), 0);
    const over = cancelled ? null : paneAt(e.clientX, e.clientY);
    if (over !== null) (put(over, p.row), setActive(over));
  };
  // A card taken off the strip under the pointer (its list read again) hears no end of its press: the window does.
  const dragging = drag !== null;
  useEffect(() => {
    if (!dragging) return;
    const end = () => ((press.current = null), setDrag(null));
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    return () => (window.removeEventListener("pointerup", end), window.removeEventListener("pointercancel", end));
  }, [dragging]);

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || e.ctrlKey || e.altKey || e.metaKey) return;
    if (/^[ab]$/i.test(e.key)) return void (e.preventDefault(), setActive(e.key.toLowerCase() === "a" ? 0 : 1));
    if (e.key.toLowerCase() === "d" && lines.length > 0) return void (e.preventDefault(), setOnly((d) => !d));
  };
  const strip = useRef<HTMLUListElement>(null);
  /** The card the keyboard was on last: the strip's one stop for Tab. */
  const [card, setCard] = useState<number | null>(null);
  const stop = offered?.rows.some((r) => r.index === card) ? card : offered?.rows.find((r) => r.index === from.index)?.index ?? offered?.rows[0]?.index ?? null;
  const onStripKey = (e: KeyboardEvent<HTMLUListElement>) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const cards = [...(strip.current?.querySelectorAll<HTMLButtonElement>("button[data-offer]") ?? [])];
    const to = stripKey(e.key, cards.indexOf(document.activeElement as HTMLButtonElement), cards.length);
    if (to === undefined) return;
    e.preventDefault();
    cards[to]?.focus();
  };
  const oneTable = sides[0].tableId === sides[1].tableId && JSON.stringify(sides[0].list) === JSON.stringify(sides[1].list);
  const count = held[0]?.head.count;
  const kind = quickLabelOf(infos[active]?.title ?? "") ?? infos[active]?.title.split(/[\\/]/).at(-1) ?? "Rows";
  const own = isCharacterFile(schema);

  return (
    <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Compare models" data-lineup data-pair onKeyDown={onKey} className="pair-page fixed inset-x-0 top-12 bottom-0 z-40 grid grid-cols-[minmax(0,1fr)] grid-rows-[51px_minmax(0,1fr)_clamp(124px,16vh,166px)_31px] overflow-hidden bg-bg-0 text-left text-base outline-none">
      <header className="flex min-w-0 items-center gap-[7px] border-b border-line bg-[var(--chrome-low)] pr-[9px] pl-[13px] @container">
        <Button tone="ghost" icon={ArrowLeft} onClick={close} title="Back to the table as you left it (Escape)">Studio</Button>
        <span aria-hidden className="h-5 w-px shrink-0 bg-line" />
        <span aria-hidden className="flex h-5 w-5 shrink-0 items-center justify-center text-gold"><Columns2 size={20} /></span>
        <h1 className="shrink-0 text-lg font-semibold tracking-[-0.025em] text-text-0 max-[1160px]:text-md">Compare models</h1>
        <span aria-hidden className="mx-1.5 h-5 w-px shrink-0 bg-line-strong" />
        <button type="button" data-pair-link aria-pressed={linked} title="Link cameras: one view for both models" className={cx(TOOL, linked ? "bg-[var(--hi)] text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0")} onClick={() => link(!linked)}>
          {linked ? <Link2 size={16} aria-hidden /> : <Unlink2 size={16} aria-hidden />}{linked ? "Linked" : "Independent"}
        </button>
        <button type="button" data-pair-scale aria-pressed={same} title="Use a common model scale: the smaller model is drawn as much smaller as it is" className={cx(TOOL, same ? "bg-[var(--hi)] text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0")} onClick={() => scaleAs(!same)}>
          <Ruler size={16} aria-hidden />{same ? "Same scale" : "Fit each"}
        </button>
        <button type="button" data-pair-reset aria-label="Reset both cameras" title="Reset both cameras" className={cx(TOOL, "w-[34px] justify-center px-0 text-text-1 hover:bg-bg-3 hover:text-text-0")} onClick={resetBoth}><Scan size={16} aria-hidden /></button>
        <p className="min-w-0 flex-1 truncate pl-2 text-xs text-text-2">{infoA?.title}{clientOf(0) ? ` of ${clientOf(0)}` : ""}</p>
        <div role="group" aria-label="How the models are drawn" className="flex shrink-0 items-center gap-0.5 rounded-md border border-line bg-bg-0 p-0.5">
          {LOOKS.map((l, i) => <button key={l.id} type="button" aria-pressed={look === i} title={l.title} className={seg(look === i)} onClick={() => setLook(i)}><l.icon size={16} aria-hidden className="max-[1160px]:hidden" />{l.label}</button>)}
        </div>
        <button type="button" data-to-lineup aria-disabled={!oneTable || count === undefined || undefined} className={cx(TOOL, "text-text-1 hover:bg-bg-3 hover:text-text-0 aria-disabled:opacity-50")}
          title={oneTable ? "Lineup: these two with the rows next to them, four side by side" : "Lineup stands rows of one table side by side: choose the same client for both models first"}
          onClick={() => oneTable && count !== undefined && showLineup({ tableId: sides[0].tableId, list: sides[0].list, slots: pairWidened([sides[0].index, sides[1].index], count), chosen: 2 })}>
          <span aria-hidden className="flex h-3.5 w-3.5 items-center justify-center [&>svg]:h-3.5 [&>svg]:w-3.5"><RailMark page="lineup" /></span><span className="max-[1160px]:sr-only">Lineup</span>
        </button>
        <span aria-hidden className="mx-1 h-5 w-px shrink-0 bg-line-strong" />
        <button type="button" aria-label="Close model comparison" title="Close model comparison (Escape)" className="flex h-[31px] w-[37px] shrink-0 items-center justify-center rounded-sm text-text-1 hover:bg-bg-3 hover:text-text-0" onClick={close}><X size={19} /></button>
      </header>

      <div className="grid min-h-0 grid-cols-[minmax(0,1fr)_clamp(241px,21vw,380px)]">
        <div className="relative grid min-h-0 min-w-0 grid-cols-2">
          <button type="button" data-pair-swap aria-label="Swap models" title="Swap models: each row goes to the other side, with its view" onClick={swap}
            className="absolute top-8 left-1/2 z-10 flex size-[33px] -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full pair-swap border border-line-strong bg-bg-2 text-text-1 hover:text-text-0 [@media(max-height:795px)]:top-[27px]">
            <ArrowLeftRight size={15} aria-hidden />
          </button>
          {([0, 1] as const).map((i) => {
            const h = held[i], name = nameOf(h), info = infos[i];
            const f = h ? rowFacts(h.row, factColumns(h.head.columns)) : null;
            const under = [f?.id ?? (h?.row.name ? h.row.label : null), f?.kind ?? null].filter((x): x is string => x !== null);
            return (
              <section key={i} aria-label={`Model ${LETTER[i]}${name ? `: ${name}` : ""}`} data-pair-pane={i} data-active={active === i || undefined} data-over={drag?.over === i || undefined}
                className={cx("pair-pane grid min-h-0 min-w-0 grid-rows-[64px_minmax(0,1fr)] [@media(max-height:795px)]:grid-rows-[55px_minmax(0,1fr)]", i === 1 && "border-l border-line-strong")}>
                <div className={cx("flex min-w-0 items-center gap-1 border-b border-line bg-bg-1", i === 0 ? "pr-6 pl-[15px]" : "pr-2.5 pl-[26px]")}>
                  <button type="button" data-pair-side={i} aria-pressed={active === i} title={`Select model ${LETTER[i]}: a row chosen at the foot goes here`} onClick={() => setActive(i)} className="flex h-[46px] min-w-0 flex-1 items-center gap-[11px] rounded-sm text-left max-[1160px]:gap-1.5">
                    <b aria-hidden className="pair-letter flex size-[30px] shrink-0 items-center justify-center rounded-sm text-md font-semibold">{LETTER[i]}</b>
                    <span className="min-w-0">
                      <span className="block truncate text-lg font-semibold tracking-[-0.02em] text-text-0 max-[1160px]:text-md" title={name}>{h ? name : "Reading…"}</span>
                      <span className="mt-[3px] block truncate text-2xs text-text-2">{under.join(" · ")}</span>
                    </span>
                  </button>
                  {clients.length > 0 && info && (
                    <label className="relative flex h-[27px] shrink-0 items-center gap-1.5 rounded-sm border border-line-strong px-1.5 font-mono text-sm text-text-1 focus-within:outline-2 focus-within:outline-gold" title="Source client">
                      <Boxes size={13} aria-hidden className="shrink-0 max-[1160px]:hidden" /><span className="max-w-[9ch] truncate">{clientOf(i) ?? "Client"}</span><ChevronDown size={12} aria-hidden className="shrink-0" />
                      <select aria-label={`Client for ${LETTER[i]}`} value={info.archiveId} onChange={(e) => fromClient(i, Number(e.target.value))} className="absolute inset-0 cursor-pointer opacity-0">
                        {clients.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
                      </select>
                    </label>
                  )}
                  {h && (
                    <button type="button" aria-label={`Open ${name} in editor`} title={`Open ${name} in its table, selected there`} onClick={() => show(i)} className="flex h-[31px] w-[31px] shrink-0 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0 max-[1160px]:w-6">
                      <ArrowUpRight size={15} />
                    </button>
                  )}
                </div>
                <div role="application" tabIndex={0} aria-label={`Orbit model ${LETTER[i]}. Drag or the arrows turn it, the wheel or plus and minus zoom, 0 puts the view back`} data-pair-scene={i}
                  onKeyDown={(e) => onPaneKey(e, i)} onDoubleClick={() => reset(i)} onPointerDown={() => (setActive(i), hold(i))} onPointerUp={() => hold(null)} onPointerCancel={() => hold(null)}
                  className="pair-scene relative min-h-0 cursor-grab outline-none active:cursor-grabbing">
                  <Suspense fallback={<div className="h-full" aria-busy="true" />}>
                    <div className="flex h-full min-h-0 flex-col">
                      <RecordStage tableId={sides[i].tableId} list={sides[i].list} index={sides[i].index} edits={NO_EDITS} own={own} revision={info?.state.revision ?? 0} bare={bares[i]} />
                    </div>
                  </Suspense>
                  {said[i] && <span data-pair-zoom className="pointer-events-none absolute right-2.5 bottom-[9px] font-mono text-2xs text-text-1 tabular">{said[i]!.zoom}%</span>}
                  {turning === i && said[i] && <output data-pair-turn className="pointer-events-none absolute top-2.5 left-1/2 -translate-x-1/2 pair-turn rounded-sm px-2 py-1 font-mono text-sm tabular">{said[i]!.yaw}° · {said[i]!.pitch}°</output>}
                </div>
              </section>
            );
          })}
        </div>

        <aside aria-label="Properties of the two rows" className="flex min-h-0 min-w-0 flex-col border-l border-line bg-bg-1">
          <div className="flex shrink-0 items-center justify-between gap-2 px-3.5 pt-[15px] pb-2.5 [@media(max-height:795px)]:px-3 [@media(max-height:795px)]:pt-2.5 [@media(max-height:795px)]:pb-1.5">
            <h2 className="text-md font-semibold text-text-0">Properties</h2>
            {lines.length > 0 && <button type="button" data-pair-only aria-pressed={only} title="Show differences only (D)" className={cx("flex h-[29px] items-center gap-1.5 rounded-sm px-2 text-2xs font-medium", only ? "bg-[var(--hi)] text-gold" : "bg-bg-2 text-text-1 hover:text-text-0")} onClick={() => setOnly(!only)}><ListFilter size={15} aria-hidden />{differentSaid(differ)}</button>}
          </div>
          <p className="flex shrink-0 flex-wrap gap-x-6 gap-y-1 px-[15px] pb-3 text-2xs text-text-1">
            {([0, 1] as const).map((i) => <span key={i} className="flex min-w-0 items-center gap-1.5"><i aria-hidden data-side={i} className="pair-key size-2 shrink-0" /><span className="truncate">{LETTER[i]} · {clientOf(i) ?? infos[i]?.title ?? ""}</span></span>)}
          </p>
          {problem ? (
            <p role="alert" className="px-[15px] text-xs break-words text-err">{problem}</p>
          ) : shownLines.length > 0 ? (
            <dl data-pair-lines className="flex min-h-0 flex-1 flex-col overflow-y-auto px-4 [@media(max-height:795px)]:px-[13px]">
              {shownLines.map((l) => (
                <div key={l.stat.id} data-pair-line={l.stat.id} className="flex min-h-[67px] shrink-0 flex-col justify-center border-b border-line py-[7px] leading-none [&>dd]:h-[17px] [&>dt]:h-[18px] [@media(max-height:795px)]:min-h-[60px] [@media(max-height:795px)]:py-1">
                  <dt className="flex items-baseline justify-between gap-2 text-sm font-medium text-text-0"><span className="truncate">{l.stat.label}</span>{/* Two equal numbers have no difference to show; it is still said. */}<span data-delta className={cx("shrink-0 font-mono text-2xs text-text-1 tabular", l.delta === 0 && "sr-only")}>{l.delta === 0 ? "the same" : deltaSaid(l.delta)}</span></dt>
                  {([0, 1] as const).map((i) => {
                    const v = i === 0 ? l.a : l.b;
                    return (
                      <dd key={i} className="flex items-center gap-2">
                        <span className="sr-only">{LETTER[i]}</span>
                        <span aria-hidden className="pair-track h-[5px] min-w-0 flex-1 bg-line"><i data-side={i} className="pair-bar block h-full" style={{ width: `${fillOf(v, l)}%` }} /></span>
                        <span className="min-w-[62px] shrink-0 text-right font-mono text-2xs text-text-0 tabular">{formatCount(v)}</span>
                      </dd>
                    );
                  })}
                </div>
              ))}
            </dl>
          ) : lines.length > 0 ? (
            <div data-pair-match className="m-auto flex flex-col items-center gap-1.5 px-5 text-center">
              <Equal size={22} aria-hidden className="text-text-2" />
              <b className="text-sm text-text-0">Values match</b>
              <span className="text-xs text-text-2">All compared values are equal.</span>
              <button type="button" className="mt-1 h-[27px] rounded-sm border border-line-strong px-2.5 text-sm text-text-0 hover:bg-bg-3" onClick={() => (setOnly(false), box.current?.querySelector<HTMLElement>("[data-pair-only]")?.focus())}>Show every value</button>
            </div>
          ) : (
            <p className="m-auto px-5 text-center text-xs text-text-2">{held[0] && held[1] ? "These two rows have no numbers in common to compare: their models stand side by side." : "Reading…"}</p>
          )}
          <p className="mt-auto flex shrink-0 items-center gap-1.5 border-t border-line px-[15px] py-2.5 text-2xs text-text-2"><Info size={13} aria-hidden className="shrink-0" /><span className="truncate" title="B's number less A's, as the tables hold them now: edits not saved yet are included">B minus A · Edits included</span></p>
        </aside>
      </div>

      <div className="flex min-h-0 items-stretch gap-[15px] border-t border-line-strong bg-[var(--chrome-low)] py-2.5 pl-4">
        <div className="flex w-[174px] shrink-0 flex-col justify-center gap-[9px] [@media(max-height:795px)]:gap-1.5">
          <b className="truncate text-sm font-semibold text-text-0">{kind}</b>
          {searchable(schema) && (
            <label className="flex h-[30px] items-center gap-2 rounded-sm border border-line-strong bg-bg-0 px-2.5 text-sm focus-within:border-gold/60">
              <Search size={14} aria-hidden className="shrink-0 text-text-2" />
              <input type="text" role="searchbox" aria-label="Filter model tray" placeholder="Name or ID" value={typed} onChange={(e) => setTyped(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") return void (e.preventDefault(), offered ? offered.rows[0] && put(active, offered.rows[0].index) : (entered.current = offerKey));
                  // Escape takes the words first, the page second.
                  if (e.key === "Escape" && typed !== "") (e.stopPropagation(), e.nativeEvent.stopImmediatePropagation(), setTyped(""));
                }}
                className="min-w-0 flex-1 bg-transparent text-text-0 outline-none placeholder:text-text-3" />
            </label>
          )}
          <div role="group" aria-label="The side a chosen row is loaded into" className="flex items-center gap-0.5 rounded-md border border-line bg-bg-0 p-0.5">
            {([0, 1] as const).map((i) => <button key={i} type="button" data-pair-load={i} aria-pressed={active === i} title={`Load into ${LETTER[i]}`} className={cx(seg(active === i), "h-6 flex-1 justify-center px-0 text-2xs")} onClick={() => setActive(i)}>Load {LETTER[i]}</button>)}
          </div>
        </div>
        <ul ref={strip} aria-label={`Rows to load into ${LETTER[active]}`} onKeyDown={onStripKey} onWheel={(e) => void (Math.abs(e.deltaY) > Math.abs(e.deltaX) && (e.currentTarget.scrollLeft += e.deltaY))}
          className="flex min-w-0 flex-1 items-stretch gap-[7px] overflow-x-auto py-[3px] pr-2.5 pl-1">
          {offered?.rows.map((r) => {
            const name = r.name?.trim() || r.label;
            const inA = sides[0].tableId === from.tableId && sides[0].index === r.index, inB = sides[1].tableId === from.tableId && sides[1].index === r.index;
            const here = active === 0 ? inA : inB;
            return (
              <li key={r.index} className="shrink-0">
                <button type="button" data-offer={r.index} aria-pressed={here} tabIndex={r.index === stop ? 0 : -1} onFocus={() => setCard(r.index)} title={`Load ${name} into ${LETTER[active]}, or drag it onto either model`}
                  onClick={() => dragged.current || put(active, r.index)} onPointerDown={(e) => onCardDown(e, r.index, name)} onPointerMove={onCardMove} onPointerUp={(e) => onCardUp(e)} onPointerCancel={(e) => onCardUp(e, true)}
                  className={cx("relative flex h-full min-w-[106px] touch-pan-x flex-col items-center justify-center gap-1 rounded-sm border px-[3px] pt-0.5 pb-[7px] text-center select-none", here ? "border-gold bg-[var(--hi)]" : "border-line bg-bg-1 hover:border-line-strong hover:bg-bg-2")}>
                  {inA && <b data-side={0} className="pair-badge absolute top-[5px] left-[5px] px-1 text-2xs font-semibold">A</b>}
                  {inB && <b data-side={1} className="pair-badge absolute top-[5px] right-[5px] px-1 text-2xs font-semibold">B</b>}
                  <span aria-hidden className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-bg-2 shadow-[inset_0_0_0_1px_var(--color-line-strong)]">
                    {r.icon ? <IconSprite cell={r.icon} size={32} label={name} from={fromInfo?.archiveId} quiet showInitial /> : <span className="text-base font-semibold text-text-2">{name.match(/^./u)?.[0]}</span>}
                  </span>
                  <span className="line-clamp-2 w-full max-w-[100px] text-2xs leading-tight break-words text-text-1">{name}</span>
                  {(inA || inB) && <span className="sr-only">, in {inA && inB ? "A and B" : inA ? "A" : "B"}</span>}
                </button>
              </li>
            );
          })}
          {offered && offered.rows.length === 0 && (
            <li className="m-auto flex items-center gap-2 text-xs text-text-2">
              {typed.trim() ? <>No matches<span aria-hidden>·</span><button type="button" className="text-gold underline-offset-2 hover:underline" onClick={() => (setTyped(""), box.current?.querySelector<HTMLElement>("[role=searchbox]")?.focus())}>Clear search</button></> : "This list has no rows."}
            </li>
          )}
          {offered && typed.trim() !== "" && offered.matched > offered.rows.length && <li className="flex w-[124px] shrink-0 items-center px-2 text-2xs text-text-2">{formatCount(offered.matched - offered.rows.length)} more: type more of the name</li>}
        </ul>
      </div>

      <footer className="flex min-w-0 items-center gap-2 border-t border-line bg-bg-0 px-3.5 text-2xs text-text-2">
        <MousePointer2 size={13} aria-hidden className="shrink-0" />
        <span className="truncate">Drag to orbit · Scroll to zoom · Drag a thumbnail to either model · Nothing here changes the table</span>
        <span className="min-w-0 flex-1" />
        <span className="shrink-0 whitespace-nowrap"><kbd className="font-mono">A</kbd> <kbd className="font-mono">B</kbd> choose side · <kbd className="font-mono">D</kbd> differences · <kbd className="font-mono">0</kbd> Reset view · <kbd className="font-mono">Esc</kbd> Return</span>
      </footer>
      {drag && <div aria-hidden className="pointer-events-none fixed z-50 max-w-[180px] -translate-x-1/2 -translate-y-[130%] truncate rounded-sm border border-line-strong bg-bg-2 px-2 py-1 text-2xs text-text-0 float-shadow" style={{ left: drag.x, top: drag.y }}>{drag.name}{drag.over !== null ? ` → ${LETTER[drag.over]}` : ""}</div>}
    </div>
  );
}
