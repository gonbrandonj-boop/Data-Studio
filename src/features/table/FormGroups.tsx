// The Properties panel's form (recordForm.ts): the row's own groups, each field with a control of its kind. A change is
// written at once as one change of the table that Undo takes back, to every place the field is stored in
// (`table_set_fields`, as the record editor's Apply), through the editor's `run`, queued behind a running save or change.
// The form's own changes go one after the other, and each is made from the row as the table holds it at that moment
// (`readRowNow`), never from what is drawn: so text typed in one field and a press on another right after are both
// written, to the row they were made on, also when that row is no longer the one shown. A change is refused, with what
// was typed in a message that stays, when another row stands at the row's place, when the rows' count moved, or when
// the field's value is no longer the one the typing began on. No field is switched off meanwhile: the keyboard stays.

import { lazy, Suspense, useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { flushSync } from "react-dom";
import { ArrowUpRight, ChevronDown, ChevronRight, PencilLine } from "lucide-react";
import { errorMessage, type ColumnView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import { cellAt, checkField, isBound, otherCopy, readField, type Field } from "../record/form.ts";
import { NAME_COLORS } from "../record/item.ts";
import { notApplied } from "./autoSave";
import { choiceOptions, fieldEdits, fieldId, flipped, hexOf, laidOut, oldShown, rowKeyOf, savedWords, SCRUB, scrubbed, type Item, type Laid, type ShownGroup } from "./recordForm.ts";
import { FormModel } from "./FormModel";
import { groupIcon } from "./groupIcon.ts";
import type { FieldAction } from "./RecordPanel";
import { writeFieldNow } from "./fieldWrite";
import type { Run } from "./useChange";
import type { RecordForm } from "./useRecordForm";

const GradeBag = lazy(() => import("../record/GradeBag"));

type Rows = { list: Step[]; count: number };
/** Text being typed into a field: of the row it was typed on, with what the field held when the typing began. */
interface Session { id: string; field: Field; text: string; base: string; row: RowView; form: RecordForm; rows: Rows }

interface FormGroupsProps {
  info: TableInfo;
  form: RecordForm;
  /** The form's groups as the field search leaves them; `searching`: every group that answers is open. */
  groups: ShownGroup[];
  searching: boolean;
  row: RowView;
  columns: ColumnView[];
  /** The list shown and its row count when the row was read (the panel's own object: `leftLists` knows it). */
  rows: Rows;
  run: Run;
  iconField: string | undefined;
  pick: (c: ColumnView) => void;
  /** The row's full editor: where a weapon skin's model is picked, and a picture that is not the row's own. */
  editor: (() => void) | null;
  more?: Partial<Record<string, FieldAction>>;
  onSession: (on: boolean) => void;
  announce: (t: string) => void;
  toast: (tone: "ok" | "warn" | "error", text: string, sticky?: boolean) => void;
  /** The fields that are not as last saved (recordForm.ts `fieldId`), each with its saved value: marked by a dot.
   *  `wasShown`: the head's "Edits" view, each field one to a line with its saved value and the way back; a field of
   *  the view that is as saved again stays and says so. */
  was?: ReadonlyMap<string, string>;
  wasShown?: boolean;
  /** One group alone, which the panel's head names: drawn open, without its own heading. */
  single?: boolean;
  /** Alt with a press on a group's name: that group alone (the head's menu has the way back). */
  onIsolate?: (group: string) => void;
}

const WELL = "min-h-[33px] w-full rounded-xs border border-text-0/5 bg-[var(--well)] px-2 py-[6px] text-base text-text-0 outline-none hover:border-line-strong focus:border-gold focus:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_25%,transparent)] disabled:text-text-2 disabled:hover:border-text-0/5";
const idOf = fieldId;
/** The mark of a field that is not as last saved. */
const DOT = <span aria-hidden data-form-edited className="ml-1.5 inline-block size-[6px] shrink-0 rounded-full bg-gold align-middle" />;
/** Which groups are open, by list and name, for as long as the studio runs. */
const opened = new Map<string, boolean>();
/** The list's name here: its table and its path (the panel's head opens and closes every group of it at once). */
export const groupsOf = (tableId: number, list: Step[]): string => `${tableId}|${JSON.stringify(list)}`;
export const anyGroupOpen = (kind: string, groups: readonly ShownGroup[]): boolean => groups.some((g) => opened.get(`${kind}|${g.name}`) ?? !g.folded);
export const setGroupsOpen = (kind: string, groups: readonly ShownGroup[], open: boolean): void => groups.forEach((g) => opened.set(`${kind}|${g.name}`, open));
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** The longest name a flag's button has that stands three to a line. */
const BRIEF_FLAG = 9;
/** A group's lines as lists of their own: the lines of three stand in a grid of thirds, the others in the form's
 *  own columns (a name, its box, and a second name and box where two stand beside each other). */
type Block = { three: true; at: number[] } | { three: false; at: number[]; lines: Laid[] };
function blocksOf(laid: Laid[]): Block[] {
  const out: Block[] = [];
  for (const l of laid) {
    const last = out[out.length - 1];
    const at = l.kind === "one" ? [l.at] : l.at;
    if (l.kind === "three") last?.three ? last.at.push(...at) : out.push({ three: true, at: [...at] });
    else last && !last.three ? (last.lines.push(l), last.at.push(...at)) : out.push({ three: false, at: [...at], lines: [l] });
  }
  return out;
}

export function FormGroups(p: FormGroupsProps) {
  const { info, form, row } = p;
  const uid = useId();
  const kind = groupsOf(info.tableId, p.rows.list);
  const [, redraw] = useState(0);
  const [session, setSession] = useState<Session | null>(null);
  const live = useRef(session);
  live.current = session;
  const latest = useRef(p);
  latest.current = p;
  const editable = info.editable;
  /** What a field is being changed to, until the row is read again with it: drawn meanwhile, and what typing goes on from. */
  // By the row it is of: another row shown meanwhile draws its own value, and nothing typed there starts from this one.
  // Each has its own number: a change that ends lets go of its own alone, never of a later one that holds the same text.
  const pending = useRef(new Map<string, { row: string; text: string; n: number }>()); // read by a press at once: two presses in a row each see the one before
  const held = useRef(0);
  const [, drawPending] = useState(0);
  const hold = (id: string, at: string, text: string): number => (pending.current.set(id, { row: at, text, n: ++held.current }), drawPending((n) => n + 1), held.current);
  const release = (id: string, n: number) => pending.current.get(id)?.n === n && (pending.current.delete(id), drawPending((k) => k + 1));
  const shownRow = `${kind}|${row.index}`;
  const shownAt = useRef(shownRow);
  shownAt.current = shownRow;
  const gone = useRef(false);
  /** The form's changes, one after the other: each reads the row after the one before it is in the table. */
  const turn = useRef<Promise<void>>(Promise.resolve());

  const onSession = p.onSession;
  const typing = session !== null;
  useEffect(() => {
    onSession(typing);
    return () => onSession(false);
  }, [typing, onSession]);

  /** Puts `text` in field `f` of row `r`, in its turn. `base`: what the field held when the text was typed (null for a
   *  choice or a flag, which is pressed and not typed): the change is refused when the field holds another value now. */
  const change = (f: Field, rows: Rows, r: RowView, base: string | null, text: string): Promise<void> => {
    const id = idOf(f);
    const said = `${f.label}: ${text}`;
    const at = `${info.tableId}|${JSON.stringify(rows.list)}|${r.index}`;
    const mine = hold(id, at, text);
    const job = async () => {
      const lost = (why: string) => latest.current.toast("error", `${f.label} ${why}. ${notApplied(text)}`, true);
      try {
        const done = await writeFieldNow(info.tableId, rows, r, form.get, f, base, text, said, (...a) => latest.current.run(...a));
        if (done === null) return;
        if ("lost" in done) return lost(done.lost);
        if ("refused" in done) return latest.current.toast("error", notApplied(said), true); // run has said why
        latest.current.announce(`${f.label} changed`);
        // What is drawn catches up with the table before the field shows the row's own value again.
        for (let i = 0; i < 50 && !gone.current && shownAt.current === at && (readField(f, latest.current.form.get) ?? "") !== done.value; i++) await wait(20);
      } catch (e) {
        lost(`was not written: ${errorMessage(e)}`);
      } finally {
        release(id, mine);
      }
    };
    return (turn.current = turn.current.then(job, job));
  };

  /** Ends the typing: writes the text when it is another than the field held. `leaving`: the field is left, so text
   *  that is no value of the field is said in a message that stays; else the field keeps it and says why. */
  const end = (s: Session, leaving: boolean): void => {
    if (live.current !== s) return; // ended already: an Enter and the blur after it
    if (s.text === s.base) return setSession(null);
    // A number bound to another is checked against the row as it is drawn now, not as it was when the typing began
    // (the other number may have been changed since); and while a change of the row is still on its way, not here at
    // all: its turn reads the row as the table holds it then, and says why not.
    const bound = isBound(s.field);
    const now = bound && `${info.tableId}|${JSON.stringify(s.rows.list)}|${s.row.index}` === shownAt.current ? latest.current.form : s.form;
    const check = fieldEdits(s.field, now.get, s.text, now.typeOf);
    const why = "why" in check && !(bound && pending.current.size > 0) ? check.why : null;
    if (why !== null && !leaving) return latest.current.toast("warn", `${s.field.label} ${why}`);
    live.current = null;
    setSession(null);
    if (why !== null) return latest.current.toast("error", `${s.field.label} ${why}. ${notApplied(s.text)}`, true);
    void change(s.field, s.rows, s.row, s.base, s.text);
  };
  const ending = useRef(end);
  ending.current = end;
  // Another row is selected while a field holds typed text: the text goes to the row it was typed on.
  const sessionRow = session ? `${info.tableId}|${JSON.stringify(session.rows.list)}|${session.row.index}` : shownRow;
  useEffect(() => {
    const s = live.current;
    if (s && sessionRow !== shownRow) ending.current(s, true);
  }, [sessionRow, shownRow]);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      const s = live.current; // the panel goes with text in a field: written, or said
      if (s && s.text !== s.base) ending.current(s, true);
    };
  }, []);

  /** What the field shows: what it is being changed to, else what the row holds. */
  const shown = (f: Field) => {
    const held = pending.current.get(idOf(f));
    return (held?.row === shownRow ? held.text : undefined) ?? readField(f, form.get) ?? "";
  };
  const begin = (f: Field, text?: string) => {
    // A field that went away with typed text in it (no blur came): its text is written or said, never dropped.
    const before = live.current;
    if (before && before.id !== idOf(f) && before.text !== before.base) end(before, true);
    const base = shown(f);
    setSession({ id: idOf(f), field: f, text: text ?? base, base, row, form, rows: p.rows });
  };
  /** Typing goes on in a field that holds typed text; a field that holds none begins on the row as it is drawn now. */
  const typed = (f: Field, text: string) => {
    const s = live.current;
    if (s && s.id === idOf(f) && s.text !== s.base) setSession({ ...s, text });
    else begin(f, text);
  };
  const onKey = (e: KeyboardEvent, f: Field, long: boolean) => {
    const s = live.current;
    if (e.nativeEvent.isComposing || !s || s.id !== idOf(f)) return;
    if (e.key === "Enter" && (!long || e.ctrlKey)) {
      e.preventDefault();
      end(s, false);
    } else if (e.key === "Escape" && s.text !== s.base) {
      e.preventDefault(); // the panel's own Escape (back to the grid) is for a field that holds nothing typed
      e.stopPropagation();
      setSession({ ...s, text: s.base });
    }
  };
  /** A choice or a flag: written at once. */
  const set = (f: Field, text: string) => void change(f, p.rows, row, null, text);
  const columnOf = (f: Field): ColumnView | undefined => {
    const first = f.at.find((x) => Array.isArray(x));
    return Array.isArray(first) && first.length === 1 ? p.columns.find((c) => c.key === first[0]) : undefined;
  };

  // A number's name dragged sideways moves the number: typed text until the drag ends, then one change as any typed
  // value (checked, refused with its reason, taken back by Undo). A press that does not move changes nothing.
  const scrub = useRef<{ id: string; x: number; base: number; moved: boolean } | null>(null);
  const scrubs = (item: Extract<Item, { kind: "field" }>, value: string): boolean =>
    editable && !p.wasShown && item.control === "text" && /^\d+$/.test(value) && checkField(item.field, form.get, "x", form.typeOf) !== null;
  const scrubOn = (f: Field, value: string) => ({
    onPointerDown: (e: PointerEvent<HTMLElement>) => {
      if (e.button !== 0) return;
      // From what stands in the box: text typed there and not yet written is written as the box is left by this
      // press, and the drag goes on from it. Typed text that is no whole number is left to say so; nothing is dragged.
      const typedNow = live.current?.id === idOf(f) ? live.current.text : value;
      if (!/^\d+$/.test(typedNow)) return;
      scrub.current = { id: idOf(f), x: e.clientX, base: Number(typedNow), moved: false };
      e.currentTarget.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: PointerEvent<HTMLElement>) => {
      const s = scrub.current;
      if (!s || s.id !== idOf(f)) return;
      const dx = e.clientX - s.x;
      if (!s.moved && Math.abs(dx) < SCRUB.slack) return;
      s.moved = true;
      flushSync(() => typed(f, String(scrubbed(s.base, dx, e.shiftKey))));
    },
    onPointerUp: (e: PointerEvent<HTMLElement>) => {
      const s = scrub.current;
      scrub.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      if (s?.moved && live.current?.id === idOf(f)) end(live.current, true);
    },
    onPointerCancel: () => {
      const s = scrub.current;
      scrub.current = null;
      if (s?.moved && live.current?.id === idOf(f)) setSession(null); // a drag the system took away writes nothing
    },
  });

  const control = (item: Extract<Item, { kind: "field" }>, labelId: string, how: "one" | "pair" | "cell") => {
    const f = item.field;
    const here = session?.id === idOf(f) && session.text !== session.base ? session : null; // typed text; else what the row holds
    const value = shown(f);
    if (item.control === "flag")
      return (
        <button type="button" aria-labelledby={labelId} aria-pressed={value !== "0"} disabled={!editable} onClick={() => set(f, flipped(value))} className={cx(WELL, "text-left", value !== "0" ? "text-ok" : "text-text-2")}>
          {value !== "0" ? "Yes" : "No"}
        </button>
      );
    if (item.control === "choice")
      return (
        <select aria-labelledby={labelId} value={value} disabled={!editable} onChange={(e) => set(f, e.target.value)} className={cx(WELL, "studio-input h-[33px] py-0")}>
          {choiceOptions(f, value).map(([n, name]) => <option key={n} value={n}>{name}</option>)}
        </select>
      );
    const elsewhere = () => {
      const c = columnOf(f);
      const icon = c && c.key === p.iconField;
      const go = icon ? () => p.pick(c) : p.editor;
      return (
        <button type="button" aria-labelledby={`${labelId} ${labelId}-v`} disabled={!go} onClick={go ?? undefined} title={icon ? "Pick the picture" : "Its picker is in the full editor: opens it"} className={cx(WELL, "flex items-center gap-1 text-left font-mono")}>
          <span id={`${labelId}-v`} className="min-w-0 flex-1 truncate">{value}</span>
          <ArrowUpRight size={12} aria-hidden className="shrink-0 text-text-3" />
        </button>
      );
    };
    if (item.control === "elsewhere") return elsewhere();
    // One of the ten colours of a name: pressed, it is written at once. Each says its number, and the number is shown.
    if (item.control === "color")
      return (
        <div role="group" aria-labelledby={labelId} data-picker="color" className="flex flex-wrap items-center gap-[5px] py-[3px]">
          {NAME_COLORS.map((color, n) => (
            <button key={color} type="button" data-color={n} aria-label={`Color ${n}`} title={`Color ${n}`} aria-pressed={value === String(n)} disabled={!editable} onClick={() => value !== String(n) && set(f, String(n))}
              className={cx("h-[26px] w-[26px] rounded-xs border-2 outline-none focus-visible:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_55%,transparent)] disabled:opacity-60", value === String(n) ? "border-text-0" : "border-line-strong hover:border-text-2")}
              style={{ background: color, backgroundClip: "padding-box" }} />
          ))}
          <span className="font-mono text-xs text-text-2">{NAME_COLORS[Number(value)] && /^\d+$/.test(value) ? `Color ${value}` : `${value}: none of the ten`}</span>
        </div>
      );
    const shared = {
      "aria-labelledby": labelId,
      value: here ? here.text : value,
      disabled: !editable,
      onFocus: () => live.current?.id !== idOf(f) && begin(f),
      onBlur: () => live.current?.id === idOf(f) && end(live.current, true),
    };
    if (item.control === "long")
      return <textarea {...shared} rows={4} spellCheck={false} onChange={(e) => typed(f, e.target.value)} onKeyDown={(e) => onKey(e, f, true)} title="Ctrl+Enter writes it; so does leaving the field" className={cx(WELL, "studio-input resize-y font-sans leading-snug")} />;
    const numeric = /^-?\d+$/.test(value);
    // A number stands at the right of its box (Direction D v31), its unit after it inside the box.
    const unit = item.control === "text" && f.unit ? f.unit : null;
    const input = <input {...shared} type="text" spellCheck={false} inputMode={numeric ? "numeric" : undefined} onChange={(e) => typed(f, e.target.value)} onKeyDown={(e) => onKey(e, f, false)} style={unit ? { paddingRight: `${unit.length * 6.5 + 15}px` } : undefined} className={cx(WELL, "studio-input", numeric ? "text-right font-mono tabular" : "font-sans")} />;
    // What it was saved as stands before a changed number in its own box ("19 → 20"), where both fit. The box is
    // always wrapped: one that gained a wrapper when its number changed would be drawn anew and lose the keyboard.
    const old = !p.wasShown && here === null && item.control === "text" ? oldShown(p.was?.get(idOf(f)), value, how) : null;
    const box = (
      <div className="relative min-w-0 flex-1">
        {input}
        {unit && <span aria-hidden data-form-unit className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-2xs text-text-3">{unit}</span>}
        {old !== null && <span aria-hidden data-form-old className="pointer-events-none absolute top-1/2 left-2 -translate-y-1/2 font-mono text-2xs text-text-3">{old} →</span>}
      </div>
    );
    // The model: the catalog's own picker. Its number box holds typed text as any field does (Enter or leaving writes it).
    if (item.control === "model")
      return (
        <div data-picker="model" onKeyDown={(e) => onKey(e, f, false)}>
          <FormModel
            tableId={info.tableId} archiveId={info.archiveId} list={p.rows.list} row={row.index} revision={info.state.revision} field={f} get={form.get}
            text={shared.value} typing={here !== null} editable={editable} onType={(text) => typed(f, text)} onCommit={() => live.current?.id === idOf(f) && end(live.current, true)}
            onChoose={(model) => (live.current?.id === idOf(f) && (live.current = null, setSession(null)), set(f, String(model)))} elsewhere={elsewhere()}
          />
        </div>
      );
    // A colour by its number, or by eye in the well beside it: the well's colour is typed text until it is left.
    if (item.control === "rgb")
      return (
        <div data-picker="rgb" className="flex items-center gap-[5px]">
          {box}
          <input type="color" aria-label={`${f.label}, by eye`} title="Pick it by eye: written when the well is left" disabled={!editable} value={hexOf(shared.value)} onFocus={shared.onFocus} onBlur={shared.onBlur} onKeyDown={(e) => onKey(e, f, false)}
            onChange={(e) => typed(f, String(parseInt(e.target.value.slice(1), 16)))} className="h-[33px] w-10 shrink-0 cursor-pointer rounded-xs border border-line-strong bg-[var(--well)] p-0.5 disabled:cursor-default disabled:opacity-60" />
        </div>
      );
    // A drop grade: its number, with the items that have it under it.
    if (item.control === "grade")
      return (
        <div data-picker="grade" className="flex flex-col gap-1">
          {box}
          <Suspense fallback={null}><GradeBag tableId={info.tableId} grade={value} /></Suspense>
        </div>
      );
    return box;
  };

  /** A number in a plain box with nothing said under it: it needs no line of its own (recordForm.ts `laidOut`). */
  const short = (item: Extract<Item, { kind: "field" }>): boolean => {
    const f = item.field;
    if (p.wasShown || item.control !== "text" || f.zero !== undefined || !/^-?\d+$/.test(shown(f)) || checkField(f, form.get, "x", form.typeOf) === null) return false;
    const first = f.at.find((x) => Array.isArray(x));
    const cell = Array.isArray(first) ? cellAt(p.columns, row.cells, form.views, first) : undefined;
    return !cell?.label && otherCopy(f, form.get) === null && !p.more?.[columnOf(f)?.key ?? ""];
  };
  // How a group's fields stand is settled when its row is first drawn and kept while that row is shown: a write that
  // changes what a field holds never moves the field beside it (which may hold the keyboard and typed text).
  const laidKept = useRef<{ row: string; by: Map<string, Laid[]> }>({ row: "", by: new Map() });
  const laidRow = `${rowKeyOf(info.tableId, p.rows.list, row)}|${p.wasShown ? "edits" : "all"}`;
  if (laidKept.current.row !== laidRow) laidKept.current = { row: laidRow, by: new Map() };
  const laidOf = (g: ShownGroup): Laid[] => {
    const key = `${g.name}|${g.items.map((i) => (i.kind === "flags" ? `flags ${i.set}` : idOf(i.field))).join(",")}`;
    const kept = laidKept.current.by.get(key);
    if (kept) return kept;
    const laid = laidOut(g.items, short);
    laidKept.current.by.set(key, laid);
    return laid;
  };

  return (
    <>
      {p.groups.map((g, gi) => {
        const key = `${kind}|${g.name}`;
        const open = p.single || p.searching || (opened.get(key) ?? !g.folded); // a search shows what answers it, also in a group that was closed
        const Icon = groupIcon(g.name);
        const edited = p.was?.size ? g.items.reduce((n, i) => n + (i.kind === "flags" ? i.fields : [i.field]).filter((f) => p.was!.has(idOf(f))).length, 0) : 0;
        return (
          <section key={g.name} data-form-group={g.name} className={cx("@container px-4 pb-[15px]", p.single ? "pt-3" : "border-t border-line/75")}>
            {/* Direction D v31's group head: its icon, its name, how many of its fields are not as saved, the arrow at the right. */}
            {!p.single && (
              <h3 className="sticky top-0 z-[1] bg-bg-0">
                <button type="button" aria-expanded={open} title={`${g.count} ${g.count === 1 ? "field" : "fields"}${p.onIsolate ? ". Alt with a press shows this group alone" : ""}`} className="flex h-[39px] w-full items-center gap-2 text-left text-base font-semibold tracking-tight text-text-0 outline-none focus-visible:text-gold"
                  onClick={(e) => (e.altKey && p.onIsolate ? p.onIsolate(g.name) : (opened.set(key, !open), redraw((n) => n + 1)))}>
                  <Icon size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-text-2" />
                  <span className="truncate">{g.name}</span>
                  <span aria-hidden className="flex-1" />
                  {edited > 0 && <span data-group-edits className="inline-flex shrink-0 items-center gap-1 font-mono text-2xs font-normal text-gold"><PencilLine size={11} aria-hidden />{edited}<span className="sr-only"> not as last saved</span></span>}
                  {open ? <ChevronDown size={14} aria-hidden className="shrink-0 text-text-3" /> : <ChevronRight size={14} aria-hidden className="shrink-0 text-text-3" />}
                </button>
              </h3>
            )}
            {open && g.note && <p className="mb-2 text-xs text-text-2">{g.note}</p>}
            {open && (
              <div className="flex flex-col gap-y-[9px] text-base">
                {blocksOf(laidOf(g)).map((block) => {
                  // `how`: a line of its own, one of two beside each other, or one of three on a line.
                  const field = (ii: number, how: "one" | "pair" | "cell") => {
                    const item = g.items[ii]!;
                    const labelId = `${uid}-${gi}-${ii}`; // no spaces: it is one of a list of ids
                    if (item.kind === "flags") {
                      // Short names (the six classes) stand three to a line, as the reference's class buttons do.
                      const brief = item.fields.every((f) => (f.short ?? f.label).length <= BRIEF_FLAG);
                      return (
                        <div key={`set ${item.set}`} className="col-span-4 grid grid-cols-subgrid items-start">
                          <dt id={labelId} className="truncate py-[7px] text-text-2">{item.set}</dt>
                          <dd role="group" aria-labelledby={labelId} data-flags={brief ? "brief" : "long"} data-flag-set={item.set} className={cx("col-span-3 grid min-w-0 grid-cols-2 gap-[5px]", brief && "@min-[340px]:grid-cols-3")}>
                            {item.fields.map((f) => {
                              const on = shown(f) !== "0";
                              const flagWas = p.was?.get(idOf(f));
                              return (
                                <button key={idOf(f)} type="button" data-flag={f.label} aria-label={f.short !== undefined && f.short !== f.label ? f.label : undefined} aria-pressed={on} disabled={!editable} title={flagWas !== undefined ? `${f.hint ?? f.label}. Saved: ${savedWords(f, "flag", flagWas)}` : f.hint ?? f.label} onClick={() => set(f, flipped(shown(f)))}
                                  className={cx("min-h-[29px] rounded-xs border py-1 text-xs leading-tight outline-none focus-visible:border-gold disabled:opacity-60", brief ? "truncate px-1 text-center" : "px-2 text-left break-words", on ? "border-gold/70 bg-gold/15 font-medium text-text-0" : "border-text-0/10 bg-[var(--well)] text-text-2 hover:border-line-strong")}>
                                  {f.short ?? f.label}{flagWas !== undefined && DOT}
                                </button>
                              );
                            })}
                          </dd>
                        </div>
                      );
                    }
                    const f = item.field;
                    const first = f.at.find((x) => Array.isArray(x));
                    const cell = Array.isArray(first) ? cellAt(p.columns, row.cells, form.views, first) : undefined;
                    const copy = otherCopy(f, form.get);
                    const action = p.more?.[columnOf(f)?.key ?? ""];
                    const wide = item.control === "long" || item.control === "model" || item.control === "color";
                    const value = shown(f);
                    const was = p.was?.get(idOf(f));
                    const wasSaid = was === undefined ? null : savedWords(f, item.control, was);
                    const drags = scrubs(item, value);
                    return (
                      <div key={idOf(f)} data-form-field={f.label} data-form-laid={how}
                        className={how === "cell" ? "grid min-w-0 grid-cols-[minmax(0,34%)_minmax(0,1fr)] items-start gap-x-[9px] @min-[340px]:grid-cols-[auto_minmax(0,1fr)] @min-[340px]:gap-x-[7px]" : cx("col-span-4 grid grid-cols-subgrid items-start", how === "pair" && "@min-[340px]:col-span-2")}>
                        <dt id={labelId} {...(drags ? scrubOn(f, value) : null)} data-form-scrub={drags ? "" : undefined} title={[f.hint, wasSaid !== null && `Saved: ${wasSaid}`, drags && "Drag sideways to change it; with Shift, ten at a time"].filter(Boolean).join(". ") || undefined}
                          className={cx("truncate py-[7px] text-text-2 has-[+dd:focus-within]:text-gold", wide && "col-span-4 pb-0", how === "cell" && "@min-[340px]:min-w-[30px]", f.warn?.(value) && "text-warn", drags && "cursor-ew-resize touch-none select-none")}>
                          {f.label}{f.unit && (item.control === "text" ? <span className="sr-only"> in {f.unit}</span> : <span className="ml-1 text-2xs text-text-3">{f.unit}</span>)}{wasSaid !== null && <><span className="sr-only">, not as last saved: {wasSaid}</span>{DOT}</>}
                        </dt>
                        <dd className={cx("min-w-0", how === "cell" ? null : wide ? "col-span-4" : how === "pair" ? "col-span-3 @min-[340px]:col-span-1" : "col-span-3")}>
                          {control(item, labelId, how)}
                          {value === "0" && f.zero !== undefined ? <p className="mt-0.5 text-xs text-text-3">{f.zero}</p> : item.control !== "choice" && item.control !== "model" && item.control !== "color" && cell?.label && cell.text === value && <p className="mt-0.5 truncate text-xs text-text-2" title={cell.label}>{cell.label}</p>}
                          {copy !== null && <p className="mt-0.5 text-xs text-warn">Another place of the row holds {copy}: writing here sets both.</p>}
                          {p.wasShown && (
                            // The same line and button whether the field differs or not: the keyboard stays on a button just pressed.
                            <p data-form-was className="mt-0.5 flex items-baseline gap-2 text-xs text-text-2">
                              <span className="min-w-0 truncate" title={wasSaid ?? undefined}>{was === undefined ? "As saved" : `Saved: ${wasSaid}`}</span>
                              {editable && <button type="button" data-form-back aria-disabled={was === undefined ? true : undefined} className={cx("shrink-0 focus-visible:underline", was === undefined ? "text-text-3" : "text-gold hover:underline")} title={was === undefined ? `${f.label} is as it was saved` : `Write the saved value back into ${f.label}: one change, taken back by Undo`} onClick={() => was !== undefined && set(f, was)}>Put back</button>}
                            </p>
                          )}
                          {action && editable && (
                            <button type="button" data-field-action={columnOf(f)?.key} className="mt-1 min-h-6 text-left text-xs text-gold hover:underline focus-visible:underline" title={action.title} onClick={action.run}>
                              {action.label}
                            </button>
                          )}
                        </dd>
                      </div>
                    );
                  };
                  // Three numbers under very short names on a line, where the panel has the room; else under each other.
                  if (block.three) return <dl key={`three ${block.at[0]}`} data-form-three className="grid grid-cols-1 gap-x-[9px] gap-y-[9px] @min-[340px]:grid-cols-3">{block.at.map((ii) => field(ii, "cell"))}</dl>;
                  return (
                    <dl key={`lines ${block.at[0]}`} className="grid grid-cols-[minmax(0,34%)_minmax(0,1fr)_auto_minmax(0,1fr)] items-start gap-x-[9px] gap-y-[9px]">
                      {block.lines.flatMap((l) => (l.kind === "pair" ? l.at.map((ii) => field(ii, "pair")) : l.kind === "one" ? [field(l.at, "one")] : []))}
                    </dl>
                  );
                })}
              </div>
            )}
          </section>
        );
      })}
    </>
  );
}
