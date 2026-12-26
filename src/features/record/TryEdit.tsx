// "Try edit" (Direction D v31's trial, `Trial11`): three steps that stand over Properties while a value is tried on
// one number of the row shown. 1: the number, a value typed or dragged on a scale, what it would do in words and the
// rows nearest to it. 2: the change as it would be made, and where. 3: what became of it. Nothing is written before
// step 2's button, which writes the one field as Properties would (table/fieldWrite.ts): one change of the table that
// Undo takes back. A read-only table is tried on the same way and written nowhere. The game's tooltip with the tried
// value is drawn under the model meanwhile (GamePreview.tsx), through trialStore.ts. This file reads nothing itself.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowRight, ArrowUpRight, Boxes, ChartNoAxesCombined, Check, CircleAlert, FileText, History, Minus, PencilLine, Plus, RefreshCw, RotateCcw, ShieldCheck, ShieldHalf, SlidersHorizontal, Undo2, X } from "lucide-react";
import { useApp } from "../../stores/app";
import { notApplied } from "../table/autoSave";
import { errorMessage, type ColumnView, type IconCell, type RowView, type Step, type TableInfo } from "../../lib/api";
import { suggestedLevel } from "../home/firstEdit.ts";
import { firstEditDone } from "../home/firstDone";
import { IconSprite } from "../table/IconSprite";
import { factColumns, rowFacts } from "../table/recordRow";
import { Button, cx, IconButton } from "../../components/ui/primitives";
import { writeFieldNow } from "../table/fieldWrite";
import { fieldEdits, fieldId } from "../table/recordForm.ts";
import type { RecordForm } from "../table/useRecordForm";
import type { Run } from "../table/useChange";
import { readField } from "./form.ts";
import { hasGamePreview } from "./previewRules.ts";
import { tipDiff } from "./stripRules.ts";
import { itemTooltip } from "./tooltip.ts";
import { canUndoOwn, deltaSaid, effectSaid, GUIDED_FIELD, GUIDED_STEPS, guidedSaid, isTrialKey, limitsOf, makeWhy, nearest, placeOn, scaleOf, stepSaid, tried, trialField, trialFields, trialId, type TrialStep } from "./trialRules.ts";
import { setTried } from "./trialStore";
import { useNear } from "./useNear";

/** The field last tried on in each table, for as long as the studio runs: the next row is tried on the same one. */
const chosen = new Map<number, string>();
const WHOLE = /^\s*[+-]?\d+\s*$/;
// Two whole numbers are compared digit for digit: a 64-bit one is past what a JavaScript number tells apart.
const same = (a: string, b: string): boolean => a === b || (WHOLE.test(a) && WHOLE.test(b) ? BigInt(a.trim()) === BigInt(b.trim()) : a.trim() !== "" && b.trim() !== "" && Number(a) === Number(b));
const said = (text: string): string => (WHOLE.test(text) ? BigInt(text.trim()).toLocaleString("en-US") : text.trim() !== "" && Number.isFinite(Number(text)) ? Number(text).toLocaleString("en-US", { maximumFractionDigits: 6 }) : text);
/** A press this soon after a step came is the second of a double press on the button that stood there: it is not taken
 *  for the button that stands there now (a review skipped unread, a trial closed with its value). */
const SETTLE = 350;
const BLOCK = "trial-block border border-line-strong bg-[var(--chrome-low)]";
const ROUND = "inline-flex size-[34px] shrink-0 items-center justify-center rounded-sm border border-line bg-bg-2 text-text-1 outline-none hover:bg-[var(--hi)] hover:text-gold focus-visible:border-gold aria-disabled:opacity-45";

/** A row's picture as the list draws it: its icon, or its first letter where its table has no icons. */
function Picture(p: { icon?: IconCell | null; name: string; size: number }) {
  return (
    <span aria-hidden style={{ width: p.size, height: p.size }} className="grid shrink-0 place-items-center overflow-hidden rounded-md border border-line bg-bg-2 text-xs font-semibold text-text-2">
      {p.icon ? <IconSprite cell={p.icon} size={p.size - 2} label="" quiet /> : p.name.trim().match(/^./u)?.[0]}
    </span>
  );
}

/**
 * `form`: the row's own form, as Properties reads it. `saved`: the row's fields that are not as last saved, with what
 * they were; null where that is not known (a row added since, or still being read). `typeName`: the list's kind of
 * row. `client`: the client's name, null for a file opened by itself. `onClose`: ends the trial and gives the
 * keyboard back. `onReview`: the window's review of every change.
 */
export function TryEdit(p: { info: TableInfo; list: Step[]; count: number; row: RowView; columns: ColumnView[]; typeName: string; form: RecordForm; saved: ReadonlyMap<string, string> | null; client: string | null; table: string; run: Run; onClose: () => void; onReview: () => void; /** Takes the keyboard when the trial is taken away while it has it. */ home: () => void; /** The guided first edit from Home (trialStore.ts): its named steps, on the row's level, from the level chosen there. */ guided?: { seed: number | null }; /** The editor's own Undo. */ onUndo?: () => Promise<unknown> }) {
  const { info, row, form, guided } = p;
  const { get, typeOf } = form;
  const groups = useMemo(() => trialFields(form.groups, get, typeOf), [form.groups, get, typeOf]);
  /** The row's own number, as the record's head says it (table/recordRow.ts); null where its list has none. */
  const rowId = useMemo(() => rowFacts(row, factColumns(p.columns)).id, [row, p.columns]);
  // The guided edit is made on the row's level where it has one; any other trial on the number tried on last.
  const [levelId] = useState(() => { const f = guided ? groups.flatMap((g) => g.fields).find((x) => x.label === GUIDED_FIELD) : undefined; return f ? trialId(f) : undefined; });
  const [asked, setAsked] = useState(() => levelId ?? chosen.get(info.tableId));
  const field = trialField(groups, asked);
  const id = field ? trialId(field) : "";
  const current = field ? (readField(field, get) ?? "") : "";
  // The value the trial began on: the row's own when the number was chosen. The row moving under it (an edit made in
  // the grid, an undo) is said, never tried over.
  const [began, setBegan] = useState(() => ({ id, prior: current }));
  const prior = began.id === id ? began.prior : current;
  // The level chosen on Home's card is the value first tried: typed there, it is typed here.
  const [typed, setTyped] = useState<string | null>(() => (guided && guided.seed !== null && levelId !== undefined && levelId === id ? String(guided.seed) : null));
  // Text typed for one number is never offered for another: where the number tried on is gone from the row's form
  // (its kind changed under the trial) and another stands in its place, the trial starts over on that one.
  const text = began.id === id ? (typed ?? prior) : current;
  const [step, setStep] = useState<TrialStep>(0);
  useEffect(() => {
    if (began.id === id) return;
    setBegan({ id, prior: current });
    setTyped(null);
    setStep(0);
  }, [began.id, id]); // eslint-disable-line react-hooks/exhaustive-deps
  /** Who the row was when the trial began: another record at its place (rows put in another order) ends the trial. */
  const who = `${rowId ?? ""}\n${row.name}\n${row.label}`;
  const whoBegan = useRef(who);
  /** When the step shown came. */
  const since = useRef(0);
  /** The reason the forward button is off, said under it once it was pressed. */
  const [asked2, setAsked2] = useState(false);
  const [busy, setBusy] = useState(false);
  /** What was written at step 2, and what was not with its reason. */
  const [made, setMade] = useState<string | null>(null);
  /** The table's change count when the edit made here was shown: while it stands, one Undo takes that edit back. */
  const [madeAt, setMadeAt] = useState<number | null>(null);
  const [lost, setLost] = useState<string | null>(null);
  const pane = useRef<HTMLElement>(null), body = useRef<HTMLDivElement>(null), number = useRef<HTMLInputElement>(null);
  // One write at a time, known at once: `busy` is drawn a moment later, and two presses in that moment would each
  // read the row before the other wrote, and write the value twice (seen in the real window, two undo steps).
  const making = useRef(false);
  // Set on every mount: a development build mounts twice, and a flag only ever cleared stayed off there (seen in the
  // real window: the edit was written and the last step never came).
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => void (live.current = false);
  }, []);
  // Taken away while it has the keyboard (another row chosen by a command, the table closed under it): the keyboard
  // goes home, never to nowhere. Its own unmount is the last moment its boxes are still on the page.
  const home = useRef(p.home);
  home.current = p.home;
  useLayoutEffect(() => {
    const el = pane.current;
    return () => void (el?.contains(document.activeElement) && home.current());
  }, []);
  const shown = useRef(current);
  shown.current = current;

  const done = field ? fieldEdits(field, get, text, typeOf) : null;
  const problem = done && "why" in done ? done.why : null;
  const value = done && "value" in done ? done.value : null;
  const unchanged = value !== null && same(value, prior);
  // Not while this trial's own edit is being written: the row moving then is the edit.
  const moved = step < 2 && !busy && !same(current, prior);
  // A field that is not among the ones that differ from the saved row holds its saved value.
  const savedText = field && p.saved ? (p.saved.get(fieldId(field)) ?? current) : null;
  const restore = savedText !== null && value !== null && !unchanged && same(value, savedText);
  /** The edit made at step 2 put the saved value back: known when it was made, while the saved row is read anew. */
  const [restored, setRestored] = useState(false);
  const limits = useMemo(() => (field ? limitsOf(field, get, typeOf) : { min: 0, max: 1, integer: true }), [field, get, typeOf]);
  const near = useNear(info, p.list, row, p.columns, field, get, step === 0);
  // The scale reaches the most any row of its kind holds, once those are read.
  const most = useMemo(() => (near && near.length > 0 ? near.reduce((m, r) => Math.max(m, r.value), -Infinity) : null), [near]);
  const scale = useMemo(() => scaleOf({ saved: savedText === null ? null : Number(savedText), prior: Number(prior), most, ...limits }), [savedText, prior, most, limits]);
  const v = text.trim() === "" ? NaN : Number(text);
  const trying = step < 2 && field && value !== null && !unchanged && !moved ? value : null;
  // What the strip under the model draws beside the row as it is.
  useEffect(() => setTried(info.tableId, trying === null ? null : { field: id, value: trying }), [info.tableId, id, trying]);
  useEffect(() => () => setTried(info.tableId, null), [info.tableId]);
  const lines = useMemo(() => (field && trying !== null && hasGamePreview(p.typeName) ? tipDiff(itemTooltip(get), itemTooltip(tried(get, field, trying)), true).count : null), [field, trying, get, p.typeName]);
  const range = useMemo(() => {
    const bound = field?.over ?? field?.holds;
    if (!field || !bound || value === null) return null;
    const with_ = tried(get, field, value);
    const other = form.fields.find((f) => f.label === bound.name);
    const there = other && readField(other, with_);
    return there === undefined ? null : field.over ? { low: there, high: value } : { low: value, high: there };
  }, [field, value, get, form.fields]);
  const closest =useMemo(() => (near && value !== null ? nearest(near, Number(value), row.index) : []), [near, value, row.index]);

  const closing = useRef(p.onClose);
  closing.current = p.onClose;
  useEffect(() => {
    if (who !== whoBegan.current && !making.current) closing.current();
  }, [who]);
  useLayoutEffect(() => {
    since.current = performance.now();
    setAsked2(false);
    body.current?.scrollTo(0, 0);
    if (step === 0) (number.current?.focus({ preventScroll: true }), number.current?.select());
    else pane.current?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }, [step]);

  if (!field) {
    return (
      <section ref={pane} data-trial="none" aria-label="Edit preview" onKeyDown={(e) => e.key === "Escape" && (e.preventDefault(), e.stopPropagation(), p.onClose())} className="absolute inset-0 z-[3] flex flex-col bg-bg-0 p-4 text-text-0">
        <p role="status" className="mb-3 text-sm text-text-1">This row has no number to try a value on.</p>
        <Button autoFocus className="self-start" onClick={p.onClose}>Close</Button>
      </section>
    );
  }

  const readOnly = !info.editable;
  const off = busy ? "The table is busy: wait for it" : moved ? "This field changed while you were previewing it: reload its value first" : makeWhy({ editable: info.editable, readOnly: info.readOnlyReason, problem, same: unchanged, label: field.label });
  const kept = step === 2 && made !== null && same(current, made);
  const onLevel = !!guided && field.label === GUIDED_FIELD;
  /** The level the guided edit offers: the reference's 25, or 30 for an item at 25, where the field takes it. */
  const suggest = onLevel && Number.isInteger(Number(prior)) && prior.trim() !== "" ? Math.min(limits.max, Math.max(limits.min, suggestedLevel(Number(prior)))) : null;
  const own = stepSaid({ step, readOnly, restore: restored, kept, back: same(current, prior), table: p.table, saved: !info.state.dirty });
  const words = guided ? guidedSaid(own, { step, readOnly, suggest }) : own;
  const undoable = canUndoOwn({ kept, restored, canUndo: info.state.canUndo, grouped: !!info.state.undoGroup, revision: info.state.revision, madeAt, dirty: info.state.dirty });
  // "Undo this edit" goes when the edit is taken back or saved by a key (Ctrl+Z, Ctrl+S) while the keyboard is on
  // it: the keyboard then goes to the step's title, not out of the pane, where Escape would no longer close it.
  const undoHeld = useRef(false);
  useLayoutEffect(() => {
    if (undoable || !undoHeld.current) return;
    undoHeld.current = false;
    if (!pane.current?.contains(document.activeElement)) pane.current?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }, [undoable]);
  const effect = value !== null ? effectSaid({ label: field.label, saved: savedText, prior, value, range, lines }) : null;
  const choose = (to: string) => {
    const f = trialField(groups, to);
    chosen.set(info.tableId, to);
    setAsked(to);
    setBegan({ id: f ? trialId(f) : "", prior: f ? (readField(f, get) ?? "") : "" });
    setTyped(null);
    setLost(null);
    setMade(null);
    setMadeAt(null);
    setRestored(false);
    setStep(0);
    body.current?.scrollTo(0, 0);
  };
  /** "Undo this edit": the editor's own Undo, as its Ctrl+Z takes it, and only while the table's next Undo is this
   *  edit. The pane stays, and says what became of it ("Change reversed"). */
  const undoOwn = async () => {
    if (!undoable || !p.onUndo || making.current || !settled()) return;
    making.current = true;
    setBusy(true);
    try {
      await p.onUndo();
    } catch {
      // The editor says itself why a step was not taken (a save under way, a refusal): the button stays for it.
    } finally {
      making.current = false;
      // An Undo that was taken moves the table's count, which takes the button away by itself (`canUndoOwn`); one
      // that was refused leaves the edit and the button as they were, with the keyboard still on it.
      const taken = useApp.getState().tables[info.tableId]?.state.revision !== madeAt;
      if (live.current) (setBusy(false), taken && pane.current?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true }));
    }
  };
  const setValue = (x: number) => Number.isFinite(x) && (setTyped(String(Math.min(limits.max, Math.max(limits.min, limits.integer ? Math.round(x) : Number(x.toFixed(3)))))), setLost(null), setAsked2(false));
  const settled = () => performance.now() - since.current > SETTLE;
  /** While the edit is written the pane stays, whatever is pressed in it: what became of it is said here. */
  const close = () => void (making.current || p.onClose());
  const confirm = async () => {
    if (making.current || began.id !== id) return;
    if (off !== null) return setAsked2(true);
    if (step === 0) return setStep(1);
    if (step !== 1 || !settled()) return;
    making.current = true;
    setBusy(true);
    setLost(null);
    setRestored(restore);
    /** `told`: the table refused it and has said why itself. */
    let now: { lost: string; told?: boolean } | { value: string; wrote: boolean };
    const was = useApp.getState().tables[info.tableId]?.state.revision;
    try {
      const w = await writeFieldNow(info.tableId, { list: p.list, count: p.count }, { index: row.index, step: row.step }, get, field, prior, text, `${field.label}: ${text}`, p.run);
      now = w === null ? { value: value ?? text, wrote: false } : "lost" in w ? { lost: `${field.label} ${w.lost}. Nothing was written` } : "refused" in w ? { lost: `${field.label} was not written`, told: true } : { value: w.value, wrote: true };
      // What is drawn catches up with the table before the last step says what became of it.
      if ("value" in now) for (let i = 0; i < 150 && live.current && !same(shown.current, now.value); i++) await new Promise((r) => setTimeout(r, 20));
    } catch (e) {
      now = { lost: `${field.label} was not written: ${errorMessage(e)}` };
    }
    making.current = false;
    // The studio has seen its first edit: Home's first card does not come back (home/firstEdit.ts).
    if (guided && "value" in now && now.wrote) firstEditDone();
    // Where the trial is gone by now (closed from outside it while the edit waited its turn), what became of the edit
    // is said in a message: a value that was not written with its text, in one that stays, since nothing typed is
    // lost without a word; one that was written, since a closed trial reads as one given up.
    if (!live.current) {
      const of = row.name || row.label;
      if ("lost" in now) now.told || useApp.getState().toast("error", `${now.lost} (${of}). ${notApplied(text)}`, true);
      else if (now.wrote) useApp.getState().toast("info", `${field.label} of ${of} is ${said(now.value)} now: the edit was being made when the preview closed. Undo takes it back.`);
      return;
    }
    setBusy(false);
    if ("lost" in now) return setLost(now.lost);
    setMade(now.value);
    // Read from the store, not from what was drawn last: the count is the table's as the edit left it. Only where
    // that is one change past what it was before the write: with a change made by something else while the last step
    // was on its way, the table's next Undo is not known to be this edit, and it is not offered as "this edit".
    const left = useApp.getState().tables[info.tableId]?.state;
    setMadeAt(now.wrote && left && was !== undefined && left.revision === was + 1 ? left.revision : null);
    setStep(2);
  };
  const onKey = (e: KeyboardEvent<HTMLElement>) => {
    if (e.nativeEvent.isComposing) return;
    const typing = e.target instanceof HTMLElement && !!e.target.closest("input, select, textarea");
    // While the edit is being written the pane stays: what became of it is said here.
    if (e.key === "Escape") (e.preventDefault(), e.stopPropagation(), busy || (step === 1 ? setStep(0) : close()));
    else if (e.key === "Enter" && !e.repeat && e.target === number.current) (e.preventDefault(), void confirm());
    else if (isTrialKey({ ...e, isComposing: false }) && !typing) (e.preventDefault(), e.stopPropagation(), close());
  };
  const forward = step === 0 ? "Check change" : restore ? "Restore saved" : "Make the edit";
  return (
    <section ref={pane} data-trial={step} aria-label="Edit preview" tabIndex={-1} onKeyDown={onKey} style={{ ["--pad" as string]: "clamp(13px, 1.5vw, 26px)" }}
      className="@container/try absolute inset-0 z-[3] flex flex-col bg-bg-0 text-base text-text-0 outline-none trial-reveal">
      <div className="flex h-[46px] flex-none items-center gap-[9px] pr-2.5 pl-[var(--pad)] [@media(max-height:770px)]:h-[39px]">
        <SlidersHorizontal size={17} aria-hidden className="shrink-0 text-gold" />
        <b className="font-semibold">{guided ? "Guided edit" : "Preview"}</b>
        <span className="flex-1" />
        <small data-trial-step className="text-xs text-text-2 tabular">{step + 1} of 3</small>
        <IconButton icon={X} label="Close edit preview (Escape)" data-trial-close aria-disabled={busy || undefined} onClick={close} className="size-[30px]! aria-disabled:opacity-45" />
      </div>
      {guided ? (
        // The guided edit names its steps (Direction D v31 `TrialSteps13`): the one in hand, and the ones done.
        <ol data-trial-steps aria-label="Steps of the guided edit" className="flex flex-none border-b border-line">
          {GUIDED_STEPS.map((name, i) => {
            const done = i < step || (i === 2 && kept);
            return (
              <li key={name} aria-current={step === i ? "step" : undefined} data-done={done || undefined}
                className={cx("flex h-[39px] flex-1 items-center justify-center gap-1.5 border-b-2 text-xs [@media(max-height:770px)]:h-[31px]", step === i ? "border-gold text-gold" : i <= step ? "border-ok text-ok" : "border-transparent text-text-2")}>
                <b className={cx("grid size-[18px] place-items-center rounded-full text-2xs font-medium", step === i ? "bg-[var(--hi)]" : "bg-bg-2")}>{done ? <Check size={12} aria-hidden /> : i + 1}</b>
                {name}{done && <span className="sr-only">, done</span>}
              </li>
            );
          })}
        </ol>
      ) : (
        <div aria-hidden className="flex flex-none gap-1">{[0, 1, 2].map((i) => <span key={i} className={cx("h-0.5 flex-1", i <= step ? "bg-gold" : "bg-line")} />)}</div>
      )}
      <div ref={body} className="min-h-0 flex-1 overflow-auto bg-[linear-gradient(156deg,color-mix(in_srgb,var(--color-gold)_8%,transparent),transparent_32%)] p-[var(--pad)]">
        {step === 2 && (
          // The guided edit has its steps' own ticks: on a low window its disc gives its room to the receipt (v31).
          <div aria-hidden className={cx("mb-[15px] grid size-12 place-items-center rounded-full", guided && "[@media(max-height:770px)]:hidden", kept ? "bg-ok/10 text-ok" : "bg-bg-2 text-text-1")}>{kept ? <Check size={26} /> : <History size={26} />}</div>
        )}
        <h2 tabIndex={-1} data-trial-title className="mb-[7px] text-xl leading-[1.3] font-semibold tracking-[-0.04em] outline-none [@media(max-height:770px)]:text-lg">{words.title}</h2>
        <p data-trial-words className="mb-4 text-base leading-[1.48] text-pretty text-text-1 [@media(max-height:770px)]:mb-[11px]">{words.text}</p>
        {step === 0 ? (
          <div data-trial-field className={cx(BLOCK, "px-4 pt-[13px] pb-[15px] [@media(max-height:770px)]:px-[13px] [@media(max-height:770px)]:py-[9px]")}>
            <div className="flex items-center gap-[9px]">
              <select data-trial-number aria-label="The number to try a value on" value={id} onChange={(e) => choose(e.target.value)}
                className="-ml-[3px] h-[30px] min-w-0 flex-1 rounded-xs border border-transparent bg-[var(--chrome-low)] font-semibold text-text-0 outline-none hover:border-line-strong focus-visible:border-gold">
                {groups.map((g) => (
                  <optgroup key={g.name} label={g.name}>
                    {g.fields.map((f) => <option key={trialId(f)} value={trialId(f)}>{f.label}</option>)}
                  </optgroup>
                ))}
              </select>
              <IconButton icon={RotateCcw} label="Reset preview: the value the row holds" data-trial-reset aria-disabled={unchanged && !moved && problem === null ? true : undefined} onClick={() => choose(id)} className="-mr-1.5 size-[29px]! aria-disabled:opacity-45" />
            </div>
            <div className="my-2 flex items-center justify-center gap-[9px] [@media(max-height:770px)]:my-0.5">
              <button type="button" aria-label="Reduce by one" title="Reduce by one" aria-disabled={!Number.isFinite(v) || v <= limits.min ? true : undefined} onClick={() => Number.isFinite(v) && v > limits.min && setValue(v - 1)} className={ROUND}><Minus size={15} aria-hidden /></button>
              <input ref={number} data-trial-value type="text" inputMode="numeric" autoComplete="off" spellCheck={false} aria-invalid={problem !== null} aria-label={`Value to try for ${field.label}${field.unit ? ` (${field.unit})` : ""}`} value={text}
                onChange={(e) => (setTyped(e.target.value), setLost(null), setAsked2(false))}
                onKeyDown={(e) => {
                  if ((e.key !== "ArrowUp" && e.key !== "ArrowDown") || !Number.isFinite(v)) return;
                  e.preventDefault();
                  setValue(v + (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1));
                }}
                className="w-[55%] min-w-0 rounded-sm bg-transparent p-0 text-center text-[clamp(22px,10cqw,36px)] leading-[1.4] font-semibold tracking-[-0.04em] text-text-0 tabular outline-none selection:bg-[var(--hi)] selection:text-gold focus-visible:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_45%,transparent)] aria-[invalid=true]:text-err" />
              <button type="button" aria-label="Increase by one" title="Increase by one" aria-disabled={!Number.isFinite(v) || v >= limits.max ? true : undefined} onClick={() => Number.isFinite(v) && v < limits.max && setValue(v + 1)} className={ROUND}><Plus size={15} aria-hidden /></button>
            </div>
            <div className="trial-scale" style={{ ["--at" as string]: `${problem !== null ? 0 : placeOn(scale, v)}%`, ["--saved" as string]: `${savedText === null ? 0 : placeOn(scale, Number(savedText))}%` }}>
              <input data-trial-scale type="range" min={scale.min} max={scale.max} step={scale.step} value={problem !== null || !Number.isFinite(v) ? scale.min : Math.min(scale.max, Math.max(scale.min, v))} aria-label={`Drag a value for ${field.label}`} aria-valuetext={problem !== null || !Number.isFinite(v) ? "No value" : said(text)} onChange={(e) => setValue(Number(e.target.value))} />
              {savedText !== null && <u aria-hidden data-trial-saved-mark />}
            </div>
            <div className="flex items-center justify-between gap-[9px] text-xs text-text-3">
              <span data-trial-saved>{savedText !== null ? `Saved ${said(savedText)}` : `Now ${said(prior)}`}{field.unit ? ` ${field.unit}` : ""}</span>
              {/* Against a value the row no longer holds there is nothing to say: the note under says what happened. */}
              {!moved && <b data-trial-delta className="font-medium text-gold">{problem !== null ? "Check value" : deltaSaid(prior, value)}</b>}
            </div>
            {suggest !== null && (
              <button type="button" data-trial-suggest title={`Put ${suggest} in the box: nothing is written`} onClick={() => (setValue(suggest), number.current?.focus({ preventScroll: true }))}
                className="mt-[13px] flex h-[34px] w-full items-center justify-center gap-1.5 rounded-md bg-[var(--hi)] text-sm font-semibold text-gold outline-none hover:brightness-110 focus-visible:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_45%,transparent)]">
                <ArrowUpRight size={15} aria-hidden />Try level {suggest}
              </button>
            )}
          </div>
        ) : (
          <div data-trial-review className={cx(BLOCK, "px-[15px] py-[17px] [@media(max-height:770px)]:px-[13px] [@media(max-height:770px)]:py-[9px]")}>
            <div className="flex min-w-0 items-center gap-3">
              <Picture icon={row.icon} name={row.name || row.label} size={38} />
              <div className="min-w-0">
                <b className="block font-semibold break-words">{row.name || row.label}</b>
                <small className="mt-px block text-xs text-text-2">{rowId !== null ? `ID ${rowId} · ` : row.name ? `${row.label} · ` : ""}{field.label}</small>
              </div>
            </div>
            <div className="my-4 flex items-center justify-around gap-1.5 border-y border-line py-[15px] text-center [@media(max-height:770px)]:my-2.5 [@media(max-height:770px)]:py-2">
              <div className="min-w-0"><small className="text-xs text-text-2">Before</small><b data-trial-before className="block text-[clamp(17px,6.7cqw,25px)] font-semibold tracking-[-0.03em] break-words tabular">{said(prior)}</b></div>
              <ArrowRight size={16} aria-hidden className="shrink-0 text-text-3" />
              <div className="min-w-0"><small className="text-xs text-text-2">{step === 1 ? "Proposed" : "Current"}</small><b data-trial-after className="block text-[clamp(17px,6.7cqw,25px)] font-semibold tracking-[-0.03em] break-words text-gold tabular">{said(step === 1 ? (value ?? text) : current)}</b></div>
            </div>
            <div className="flex flex-col gap-[9px] text-sm break-words [&_svg]:shrink-0 [&_svg]:text-gold [&>span]:flex [&>span]:items-center [&>span]:gap-[9px]">
              {p.client !== null && <span><Boxes size={15} aria-hidden />{p.client}</span>}
              <span><FileText size={15} aria-hidden />{info.file ?? info.title}</span>
              <span data-trial-where><ShieldCheck size={15} aria-hidden className="text-ok!" />{kept && !restored ? (info.state.dirty ? "An unsaved edit of the open table" : "Saved with the table since") : info.file ? "The file is unchanged" : "The client's files are unchanged"}</span>
            </div>
          </div>
        )}
        {guided && step === 2 && (
          // The guided edit's receipt (Direction D v31 `Receipt13`): what the edit is, and the one way back.
          <div data-trial-receipt className="my-3.5 grid gap-3 [@media(max-height:770px)]:mt-[9px] [@media(max-height:770px)]:gap-1.5">
            {kept ? (
              <>
                <span className="text-sm text-text-1">{restored ? "The field is as last saved: there is nothing to save for it." : info.state.dirty ? "Nothing is written yet: the edit waits in the open table until you save it." : "The table has been saved since: the edit is part of what was saved."}</span>
                {undoable && p.onUndo && (
                  <button type="button" data-trial-undo title="Undo this edit: the row holds its value from before again" aria-disabled={busy || undefined} onClick={() => void undoOwn()}
                    onFocus={() => void (undoHeld.current = true)} onBlur={(e) => void (e.currentTarget.isConnected && (undoHeld.current = false))}
                    className="inline-flex h-[33px] items-center gap-2 justify-self-start rounded-sm border border-line-strong bg-[var(--hi)] px-3 text-sm text-gold outline-none hover:border-gold focus-visible:border-gold aria-disabled:opacity-45">
                    <Undo2 size={15} aria-hidden />Undo this edit<kbd className="font-sans text-xs text-text-2">Ctrl Z</kbd>
                  </button>
                )}
              </>
            ) : (
              <button type="button" data-trial-again title="Start over on this number: nothing is written" onClick={() => (choose(id), number.current?.focus({ preventScroll: true }))}
                className="inline-flex h-[33px] items-center gap-2 justify-self-start rounded-sm border border-line-strong bg-[var(--hi)] px-3 text-sm text-gold outline-none hover:border-gold focus-visible:border-gold">
                <PencilLine size={15} aria-hidden />Try another value
              </button>
            )}
          </div>
        )}
        {lost !== null && step < 2 && <p role="alert" data-trial-lost className="mt-3 text-sm text-err">{lost}</p>}
        {moved ? (
          <div role="alert" data-trial-moved className="trial-note mt-[15px] flex flex-wrap items-center gap-[11px] bg-err/10 px-3.5 py-[13px] text-sm text-err">
            This field changed while you were previewing it.
            {/* The button goes with its press: the keyboard goes to the value (at step 2 the step's own effect puts it there). */}
            <Button icon={RefreshCw} onClick={() => (choose(id), number.current?.focus({ preventScroll: true }))}>Reload current value</Button>
          </div>
        ) : step < 2 && (
          <div data-trial-effect={problem !== null ? "problem" : "effect"} aria-live="polite" className={cx("trial-note mt-[15px] flex items-start gap-[11px] px-3.5 py-[13px] text-sm [@media(max-height:770px)]:mt-2.5 [@media(max-height:770px)]:p-2.5", problem !== null ? "bg-err/10" : "bg-gold/[0.08]")}>
            {problem !== null ? <CircleAlert size={18} aria-hidden className="mt-px shrink-0 text-err" /> : field.label === "Required level" ? <ShieldHalf size={18} aria-hidden className="mt-px shrink-0 text-gold" /> : <ChartNoAxesCombined size={18} aria-hidden className="mt-px shrink-0 text-gold" />}
            <div className="min-w-0">
              <b className={cx("font-semibold", problem !== null && "text-err")}>{problem !== null ? "Check the value" : (effect?.title ?? "Effect on this row")}</b>
              <span className="mt-[3px] block text-text-1">{problem !== null ? `${field.label} ${problem}` : (effect?.text ?? "")}</span>
            </div>
          </div>
        )}
        {step === 0 && !guided && problem === null && closest.length > 0 && (
          <div data-trial-near className="mt-[19px] flex flex-col gap-[3px]">
            <b className="mb-1.5 text-sm font-semibold">{p.saved !== null && info.state.dirty === false ? "Closest saved values" : "Closest values"}</b>
            {closest.map((x) => (
              <button key={x.index} type="button" data-trial-near-row={x.index} title={`Try ${x.name}'s value`}
                // The row's value as it is: one this row cannot take is refused with its reason, never made another
                // number without a word. The keyboard goes to the value, since this row may leave the three.
                onClick={() => (setTyped(String(x.value)), setLost(null), setAsked2(false), number.current?.focus({ preventScroll: true }))}
                className="flex h-[37px] items-center gap-2.5 rounded-sm px-1.5 text-left outline-none hover:bg-bg-3 focus-visible:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_45%,transparent)]">
                <Picture icon={x.icon} name={x.name} size={24} />
                <span className="min-w-0 truncate text-sm text-text-1">{x.name}</span>
                <code className="ml-auto font-mono text-sm text-gold tabular">{said(String(x.value))}</code>
              </button>
            ))}
          </div>
        )}
      </div>
      {/* Pressed while it is off, the forward button says why, where a pointer's title is not read. */}
      {asked2 && off !== null && step < 2 && <p role="status" data-trial-why className="flex-none px-[var(--pad)] pb-2 text-right text-xs text-text-2">{off}</p>}
      <div className="flex flex-none items-center justify-between gap-[9px] border-t border-line px-[var(--pad)] py-3 [@media(max-height:770px)]:py-2 [&_button]:h-[34px]! [&_button]:text-base!">
        {step === 2 ? (
          <>
            <Button tone="ghost" data-trial-done onClick={() => settled() && p.onClose()}>Done</Button>
            <Button tone="primary" data-trial-review-all onClick={() => settled() && p.onReview()}>Review changes</Button>
          </>
        ) : (
          <>
            <Button tone="ghost" data-trial-back aria-disabled={busy || undefined} onClick={() => busy || !settled() || (step === 1 ? setStep(0) : p.onClose())} className="aria-disabled:opacity-45">{step === 1 ? "Back" : "Cancel"}</Button>
            {/* Off, it keeps the keyboard and says why: a disabled button would drop both. */}
            <Button tone="primary" data-trial-forward aria-disabled={off !== null ? true : undefined} aria-busy={busy || undefined} title={off ?? (step === 0 ? "Check the proposed change: nothing is written yet" : restore ? "Put the saved value back in this field" : "Make this one edit: an unsaved change of the table that Undo takes back")} onClick={() => void confirm()} className="aria-disabled:opacity-45">
              {forward}
              {step === 0 ? <ArrowRight size={15} aria-hidden /> : <Check size={15} aria-hidden />}
            </Button>
          </>
        )}
      </div>
    </section>
  );
}
