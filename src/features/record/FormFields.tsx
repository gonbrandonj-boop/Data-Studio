// The record editor's form: groups of fields, and the lists inside a row as small tables or as tabs with a form each.
// Nothing here writes: every control hands its text to the editor's draft (`Form`).

import { lazy, memo, Suspense, useEffect, useId, useState, type KeyboardEvent, type ReactNode } from "react";
import { ArrowUpRight, Check, ChevronDown, ChevronRight, CopyCheck, ListTree, Lock, Plus, RotateCcw, Search, TriangleAlert, X } from "lucide-react";
import type { CellView, GridView, IconCell, LabelTarget, RowView, Step } from "../../lib/api";
import { picksNames } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton, Switch, TextInput } from "../../components/ui/primitives";
import { IconSprite } from "../table/IconSprite";
import { parseInteger, rangeOf } from "../table/numbers";
import { TABLE_NAMED } from "../../lib/recordRules";
import { isLongText } from "../table/record";
import { columnAt, fieldMatches, isBound, keyOf, listGrows, removable, nameShown, otherCopy, otherFields, placesOf, readField, sameShown, smallList, typeAt, within, writeField, type Field, type Get, type Group, type Place, type Write } from "./form.ts";
import { formOf, isUnused } from "./forms.ts";
import { noted } from "./smallForms.ts";
import { NAME_COLORS } from "./item.ts";
import { SERVER } from "./monsterGroups.ts";
import { AddMaterial } from "./AddMaterial";
import type { Beside } from "./dbRow.ts";
import { modelLabel } from "./modelPick.ts";
import { ModelOpen, ModelPicker } from "./ModelPicker";
import { SkinModel } from "./SkinModel";
import { NumberChoice } from "./NumberChoice";
import { choiceLabel } from "./numberNames.ts";
import type { ModelPick } from "./useModelPick";

const GradeBag = lazy(() => import("./GradeBag"));

/** What the form asks of the editor. A path is from the row. */
export interface Form {
  /** A new object whenever what a field shows may change by anything but the draft, the typed text and the draft's
   *  answer (the row, its lists, the database, the models, the search): a field whose own values stayed is not drawn again. */
  base: object;
  tableId: number;
  /** The row's place in its list. */
  row: number;
  head: GridView;
  views: ReadonlyMap<string, GridView>;
  /** Why a list inside the row could not be read, by its path. */
  failed: ReadonlyMap<string, string>;
  editable: boolean;
  /** The text of a value with the draft in it, and as it is stored. */
  get: Get;
  stored: Get;
  cell: (path: Step[]) => CellView | undefined;
  /** The name of what a value points at, and its picture. */
  nameOf: (path: Step[]) => string | undefined;
  iconOf: (path: Step[]) => IconCell | undefined;
  /** An old client's: the value the open database has for a field, and whether it is the one shown. */
  besideOf: (f: Field) => Beside | undefined;
  /** An old client's monster: the words for a value its source does not give (monsterGroups.ts `SERVER`). */
  none?: string;
  /** Text being typed, by field: shown as typed until the field is left, and for as long as it is not valid. */
  typed: ReadonlyMap<string, { text: string }>;
  problem: (f: Field) => string | null;
  changed: (f: Field) => boolean;
  type: (f: Field, text: string) => void;
  settle: (f: Field) => void;
  reset: (f: Field) => void;
  /** Writes the shown value to every place of the field. */
  same: (f: Field) => void;
  /** Puts several values in the draft at once. */
  fill: (writes: Write[]) => void;
  /** Keeps the window on this row, and not applied, until the values this work puts in the draft are there. */
  wait: (work: Promise<void>) => Promise<void>;
  load: (path: Step[]) => void;
  pickIcon: (path: Step[]) => void;
  pickRef: (path: Step[], anchor: DOMRect) => void;
  /** Goes to the record that the number at `path` names (the record's own column, or a column of a row of one of its
   *  lists), as the table holds it: the form asks first when values in it are not applied. `key`: the number is the
   *  record's own, where the table has no rule for what the value names (a quest's later required quests). */
  goRef: (path: Step[], name: string, value: string, target: LabelTarget, key?: number) => void;
  openList: (path: Step[]) => void;
  /** Gives every other row of the list the values changed in this one. */
  copyToAll: (list: Step[], from: Step, skip: Step[]) => void;
  /** How many values are changed under a path. */
  changedUnder: (path: Step[]) => number;
  query: string;
  /** Adds a row at the end of a list inside the record, or removes one: each written at once, one undo step. Null
   *  when the file cannot be changed. */
  rows: { add: (list: Step[]) => void; remove: (list: Step[], step: Step) => void; grows: (list: Step[]) => boolean } | null;
  /** The picker of the row's model field (`control: "model"`), when the row has one. */
  models?: ModelPick;
  /** Shows another row of the same list in the editor, asking first about changes not applied. */
  showRow?: (row: number) => void;
}

// A field's id, worked out once per place (a render asks for it many times).
const ids = new WeakMap<object, string>();
export const idOf = (f: Field): string => {
  const at = f.at[0] as object;
  let id = ids.get(at);
  if (id === undefined) ids.set(at, (id = JSON.stringify(at)));
  return id;
};
/** The path of a place's (first) value. */
export const pathOf = (p: Place): Step[] => (Array.isArray(p) ? p : [p.list, p.byte]);
/** The columns a field is stored in, for the double-clicked one to find it. */
const columnsOf = (f: Field): string => [...new Set(f.at.map((p) => (Array.isArray(p) ? p[0] : p.list)))].join(" ");
const isRows = (v: GridView) => v.kind === "tables" || v.kind === "structs";
const BOX = "studio-input rounded-sm border bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none";
const KEY = "It identifies the row: change it in the table";

/** Why a value cannot be changed here, or null. */
export function lockReason(form: Form, path: Step[]): string | null {
  const at = columnAt(form.head, form.views, path);
  if (at?.list.protectedFields.some((k) => k.toLowerCase() === at.column.key.toLowerCase()) && !at.list.oneNumber?.includes(at.column.key)) return KEY;
  return form.editable && form.cell(path)?.editable ? null : "It cannot be edited here";
}

/** A choice longer than this (letters) is cut off in a narrow column: its field then takes two of them (`--long`). */
const SHORT = 11;

/** What the number means, when the field has a name for it: a model's is its file in the catalog. */
const meaning = (form: Form, f: Field, text: string): string =>
  f.control === "model" && form.models ? modelLabel(form.models.choices, text) : choiceLabel(f.options ?? [], text);

function Control({ form, f, path, text, label }: { form: Form; f: Field; path: Step[]; text: string; label: string }) {
  const cell = form.cell(path);
  const bad = form.problem(f) !== null;
  const line = bad ? "border-err" : form.changed(f) ? "border-gold/70" : "border-line hover:border-line-strong";
  const stored = readField(f, form.stored) ?? "";
  const common = { "aria-label": label, "aria-invalid": bad || undefined, value: text };
  if (cell?.kind === "bool") return <Switch label={label} on={text.startsWith("true")} onChange={(on) => form.type(f, on ? "true" : "false")}>{text.startsWith("true") ? "Yes" : "No"}</Switch>;
  if (f.control === "flag") return <Switch label={label} on={text !== "0"} onChange={() => form.type(f, flip(text, stored))}>{text !== "0" ? "Yes" : "No"}</Switch>;

  const isText = cell?.kind === "utf8" || cell?.kind === "codePage" || cell?.kind === "numbers";
  // Chosen by the stored text: a box that changed kind while typing would lose the focus.
  if (isText && (f.control === "long" || isLongText(stored))) {
    const breaks = (stored + text).includes("\r\n"); // a text area gives back \n alone
    return <textarea {...common} rows={3} onChange={(e) => form.type(f, breaks ? e.target.value.replace(/\r?\n/g, "\r\n") : e.target.value)} className={cx(BOX, line, "min-h-16 w-full resize-y py-1")} />;
  }
  if (isText) return <input {...common} onChange={(e) => form.type(f, e.target.value)} className={cx(BOX, line, "h-7 w-full")} />;

  const place = placesOf(f, form.get)[0];
  const integer = !Array.isArray(place) || (rangeOf(typeAt(form.head, form.views, place) ?? "")?.integer ?? false);
  const onKey = (e: KeyboardEvent) => {
    const by = e.key === "ArrowUp" ? 1 : e.key === "ArrowDown" ? -1 : 0;
    const n = integer ? parseInteger(text) : null;
    if (!by || n === null || e.altKey || e.ctrlKey) return;
    e.preventDefault();
    form.type(f, String(n + by * (e.shiftKey ? 10 : 1)));
  };
  const icon = f.control === "icon" ? form.iconOf(path) : undefined;
  const refers = columnAt(form.head, form.views, path);
  return (
    <div className="flex min-w-0 items-center gap-1.5">
      {f.control === "icon" && (
        <button type="button" title="Pick an icon" aria-label="Pick an icon" onClick={() => form.pickIcon(path)} className="flex h-10 w-10 shrink-0 items-center justify-center rounded-sm border border-line-strong bg-bg-2 hover:border-gold">
          {icon ? <IconSprite cell={icon} size={32} label={`Icon ${text}`} /> : <Search size={14} className="text-text-2" />}
        </button>
      )}
      {f.options ? (
        <NumberChoice label={label} text={text} options={f.options} onType={(to) => form.type(f, to)} bad={bad} className={cx(BOX, line, "h-7")} />
      ) : (
        <input {...common} inputMode="numeric" data-bound={isBound(f) ? "" : undefined} onBlur={isBound(f) ? () => form.settle(f) : undefined} onKeyDown={onKey} onFocus={(e) => e.target.select()} onChange={(e) => form.type(f, e.target.value)} className={cx(BOX, line, "h-7 w-full min-w-10 font-mono tabular") /* never narrower than three digits: in a small table's cell the buttons beside it took it all */} />
      )}
      {f.control === "rgb" && <input type="color" aria-label={`${label}, by eye`} value={`#${(Number(text) % 0x1000000 || 0).toString(16).padStart(6, "0")}`} onChange={(e) => form.type(f, String(parseInt(e.target.value.slice(1), 16)))} className="h-7 w-10 shrink-0 cursor-pointer rounded-sm border border-line-strong bg-bg-2 p-0.5" />}
      {f.unit && <span className="shrink-0 text-xs text-text-2">{f.unit}</span>}
      {refers?.inside === 0 && picksByName(form.tableId, refers.column.refers) && <IconButton icon={Search} label={`Pick ${label} by name`} onClick={(e) => form.pickRef(path, e.currentTarget.getBoundingClientRect())} />}
      {refers?.inside === 0 && path[path.length - 1] === refers.column.key && refers.column.refers && TABLE_NAMED[refers.column.refers] && (
        <IconButton icon={ArrowUpRight} label={`Go to the record ${label} names, in ${TABLE_NAMED[refers.column.refers]}`} disabled={parseInteger(text) === null} onClick={() => form.goRef(path, label, text, refers.column.refers!)} />
      )}
    </div>
  );
}

/** Whether what a column of the open table `tableId` refers to can be picked by name. */
export function picksByName(tableId: number, refers: LabelTarget | undefined): boolean {
  const s = useApp.getState(), t = s.tables[tableId];
  return !!refers && !!t && picksNames(s, t, refers);
}

/** A flag off is 0; on again it is what the row held, else 1. */
export const flip = (text: string, stored: string): string => (text !== "0" ? "0" : stored !== "0" && stored !== "" ? stored : "1");

/** A field whose value the open database has too, or has otherwise: its box and its text. */
export const SAME = "[&_:is(input,select,textarea)]:border-ok [&_:is(input,select,textarea)]:text-ok [&_[data-selectable]]:text-ok";
export const DIFFERS = "[&_:is(input,select,textarea)]:border-err [&_:is(input,select,textarea)]:text-err [&_[data-selectable]]:text-err";
const same = (b: Beside): string => `${b.where ?? "The database"} has the same value`;

/** What a field shows, read once per render of the form: a field whose reading is the same is not drawn again. */
function shownOf(form: Form, f: Field) {
  const place = placesOf(f, form.get)[0];
  const value = place && readField(f, form.get); // the first place's text; a bound number as it is shown (form.ts `over`)
  if (!place || value === undefined) return null; // the row has no such value
  const path = pathOf(place);
  const problem = form.problem(f);
  return {
    path, value, problem,
    text: form.typed.get(idOf(f))?.text ?? value,
    stored: readField(f, form.stored) ?? "",
    locked: lockReason(form, path),
    changed: form.changed(f),
    other: otherCopy(f, form.get),
    named: f.options || f.control ? undefined : form.nameOf(path),
    kind: form.cell(path)?.kind,
    beside: problem ? undefined : form.besideOf(f), // what is refused is said instead
    warn: f.warn?.(value),
    icon: f.control === "icon" ? form.iconOf(path) : undefined,
    material: f.material && form.get(f.material),
  };
}
type Shown = NonNullable<ReturnType<typeof shownOf>>;

/** A field with its label and what there is to say about it; `bare`: a cell of a small table. */
export function FieldView({ form, f, bare }: { form: Form; f: Field; bare?: boolean }) {
  const shown = shownOf(form, f);
  return shown && <FieldBody form={form} f={f} bare={bare} shown={shown} />;
}

// A model field's picker reads more of the form than its reading holds: it is always drawn again.
const FieldBody = memo(FieldDrawn, (a, b) => a.bare === b.bare && a.form.base === b.form.base && a.f.control !== "model" && sameShown(a.shown, b.shown) && sameShown(a.f, b.f));

function FieldDrawn({ form, f, bare, shown }: { form: Form; f: Field; bare?: boolean; shown: Shown }) {
  const { path, value, text, locked, problem, changed, other, kind, beside } = shown;
  const there = path[0] === SERVER; // read only as a whole: said once, over these groups
  const name = f.options || f.control ? undefined : nameShown(f, value, shown.named);
  const isText = kind === "utf8" || kind === "codePage";
  const wide = f.control === "long" || f.control === "color" || f.control === "model" || (isText && isLongText(shown.stored));
  return (
    <div data-field={columnsOf(f)} data-bad={problem ? "" : undefined} className={cx("flex min-w-0 flex-col gap-1", beside && (beside.agrees ? SAME : DIFFERS), !bare && (wide ? "col-span-full" : isText ? "col-span-2" : f.options?.some(([, n]) => n.length > SHORT) && "[grid-column:var(--long,auto)]"))} onBlur={() => form.settle(f)}>
      {!bare && (
        <div className="flex min-h-[18px] flex-wrap items-baseline gap-x-1.5 text-xs">
          <span className={cx("min-w-0 break-words", changed ? "text-gold-strong" : "text-text-1")} title={columnsOf(f)}>{f.label}</span>
          {beside?.agrees && <Check size={11} role="img" aria-label={same(beside)} className="shrink-0 self-center text-ok" />}
          {changed && <Was f={f} form={form} />}
        </div>
      )}
      {bare && beside?.agrees && <span className="sr-only">{same(beside)}</span>}
      {locked ? (
        <div className="flex min-h-7 items-center gap-1.5 text-sm text-text-1" title={there ? undefined : locked}>
          <span data-selectable className={bare && f.control !== "long" ? "truncate" : "min-w-0 break-words whitespace-pre-wrap"}>{meaning(form, f, text) || (there ? <span className="text-xs text-text-2">{form.none}</span> : "(empty)")}</span>
          {!there && <Lock size={11} aria-label={locked} className="shrink-0 text-text-2" />}
          {f.control === "model" && form.models && <ModelOpen choices={form.models.choices} reading={form.models.reading} text={text} onOpen={form.models.open} />}
        </div>
      ) : f.control === "color" ? (
        <Colors form={form} f={f} path={path} text={text} />
      ) : f.control === "model" && form.models ? (
        <FieldModel form={form} models={form.models} f={f} text={text} changed={changed} bad={problem !== null} />
      ) : (
        <Control form={form} f={f} path={path} text={text} label={f.label} />
      )}
      {f.control === "grade" && <Suspense fallback={null}><GradeBag tableId={form.tableId} grade={text} /></Suspense>}
      {f.material && !locked && <AddMaterial form={form} f={f} from={f.material} />}
      {name && <span className={cx("text-xs", shown.warn ? "text-warn" : "text-gold", bare ? "truncate" : "break-words")} title={name}>{name}</span>}
      {problem && <span role="alert" className="text-xs text-err">{f.label} {problem}</span>}
      {bare && changed && <Was f={f} form={form} />}
      {beside && (!beside.agrees || beside.low && beside.text !== value) && (
        <span className={cx("text-xs", beside.agrees ? "text-text-2" : "text-err")}>
          {!beside.agrees && <TriangleAlert size={11} aria-hidden className="mr-1 inline align-[-1px]" />}
          {beside.where ?? "The database"} has {meaning(form, f, beside.text) || "nothing"}{beside.low && beside.text !== value && ", the file only its low byte"}.{" "}
          {!beside.agrees && !beside.low && beside.text !== "" && !locked && <button type="button" className="underline hover:text-text-0" onClick={() => form.type(f, beside.text)}>Use it</button>}
        </span>
      )}
      {other !== null && !problem && (
        <span className="text-xs text-warn">
          The game also reads a second copy, which holds {meaning(form, f, other)}.{" "}
          {!locked && <button type="button" className="underline hover:text-text-0" onClick={() => form.same(f)}>Make both {meaning(form, f, value) || "empty"}</button>}
        </span>
      )}
      {!bare && f.hint && <span className="text-2xs leading-snug text-text-2">{f.hint}</span>}
    </div>
  );
}

/** A model field's picker: what it looks at and chooses are the field's own places, as typing in it writes them. */
function FieldModel({ form, models, f, text, changed, bad }: { form: Form; models: ModelPick; f: Field; text: string; changed: boolean; bad: boolean }) {
  const c = models.choices;
  if (c && !("why" in c) && c.skin) return <SkinModel models={models} choices={c} skin={c.skin} label={f.label} />;
  const writes = (model: number) => writeField(f, form.get, String(model)).map(({ path, text }) => ({ path, text }));
  return (
    <ModelPicker
      label={f.label} text={text} choices={models.choices} reading={models.reading} changed={changed} bad={bad} onType={(t) => form.type(f, t)} onOpen={models.open}
      onLook={(model) => models.look(model === null ? null : writes(model))}
      onChoose={(model) => (models.choose(writes(model)), form.type(f, String(model)))}
    />
  );
}

function Was({ form, f }: { form: Form; f: Field }) {
  const was = readField(f, form.stored) ?? "";
  return (
    <button type="button" title="Put it back" onClick={() => form.reset(f)} className="inline-flex min-w-0 items-center gap-1 text-xs text-text-2 hover:text-text-0">
      <span className="truncate">was {meaning(form, f, was) || "empty"}</span>
      <RotateCcw size={10} className="shrink-0" />
    </button>
  );
}

function Colors({ form, f, path, text }: { form: Form; f: Field; path: Step[]; text: string }) {
  return (
    <div className="flex flex-wrap items-center gap-1">
      {NAME_COLORS.map((color, n) => (
        <button
          key={color}
          type="button"
          aria-label={`Color ${n}`}
          aria-pressed={text === String(n)}
          title={`${n}`}
          onClick={() => form.type(f, String(n))}
          className={cx("h-7 w-7 rounded-sm border-2", text === String(n) ? "border-text-0" : "border-line-strong hover:border-text-2")}
          style={{ background: color, backgroundClip: "padding-box" }}
        />
      ))}
      <div className="w-16">
        <Control form={form} f={{ ...f, control: undefined }} path={path} text={text} label={f.label} />
      </div>
    </div>
  );
}

/** Flags of one `set`, as a row of chips. */
export function FlagSet({ form, fields }: { form: Form; fields: Field[] }) {
  const here = fields.filter((f) => readField(f, form.get) !== undefined);
  const differ = here.filter((f) => otherCopy(f, form.get) !== null);
  if (here.length === 0) return null;
  return (
    <div className="col-span-full flex flex-col gap-1">
      <span className="text-xs text-text-1">{fields[0]!.set}</span>
      <div className="flex flex-wrap gap-1.5">
        {here.map((f) => {
          const text = readField(f, form.get)!;
          const on = text !== "0";
          const locked = lockReason(form, pathOf(placesOf(f, form.get)[0]!));
          return (
            <button
              key={idOf(f)}
              type="button"
              data-field={columnsOf(f)}
              aria-pressed={on}
              disabled={locked !== null}
              title={locked ?? (form.changed(f) ? "Changed" : undefined)}
              onClick={() => form.type(f, flip(text, readField(f, form.stored) ?? ""))}
              className={cx("h-7 rounded-sm border px-2.5 text-xs", on ? "border-gold/70 bg-gold/15 text-gold-strong" : "border-line-strong bg-bg-2 text-text-2 enabled:hover:text-text-0", form.changed(f) && "outline-1 outline-offset-1 outline-gold outline-dashed")}
            >
              {f.label}
            </button>
          );
        })}
      </div>
      {differ.length > 0 && (
        <span className="text-xs text-warn">
          The game also reads a second copy, which differs for {differ.map((f) => f.label).join(", ")}.{" "}
          {form.editable && <button type="button" className="underline hover:text-text-0" onClick={() => differ.forEach(form.same)}>Make both as shown</button>}
        </span>
      )}
    </div>
  );
}

/** Whether a field answers the search; a list answers with its own name or with a field of its rows. */
function shows(form: Form, f: Field): boolean {
  if (!form.query || fieldMatches(f, form.query)) return true;
  const view = f.control === "list" ? form.views.get(keyOf(f.at[0] as Step[])) : undefined;
  return !!view && isRows(view) && rowGroups(view, () => undefined).some((g) => g.fields.some((x) => fieldMatches(x, form.query)));
}

/** The form of a row of `view`, then the columns it leaves out. */
export function rowGroups(view: GridView, get: Get): Group[] {
  const groups = formOf(view.typeName, get);
  const rest = otherFields(groups, view.columns);
  if (rest.length === 0) return groups;
  // A row type with a form: what it leaves out is what no form names, each with what is known of it. A type without
  // one (a table of another layout): its columns under their own names, and nothing said of them.
  return groups.length ? [...groups, { name: "Other values", fields: noted(view.typeName, rest), folded: true }] : [{ name: "Values", fields: rest, folded: false }];
}

export function Groups({ form, groups, opened, level = 3 }: { form: Form; groups: Group[]; opened?: string; level?: 3 | 4 }) {
  return groups.map((g) => <GroupView key={g.name} form={form} group={g} opened={opened} level={level} />);
}

function GroupView({ form, group, opened, level }: { form: Form; group: Group; opened?: string; level: 3 | 4 }) {
  // A fold opens for the column that was double-clicked, and while a search looks inside it.
  const [fold, setFold] = useState(() => !!group.folded && !group.fields.some((f) => opened && columnsOf(f).split(" ").includes(opened)));
  const fields = group.fields.filter((f) => shows(form, f) && (f.control === "list" || readField(f, form.get) !== undefined));
  if (fields.length === 0) return null;
  const open = !fold || form.query !== "";
  const Heading = `h${level}` as "h3" | "h4";
  const out: ReactNode[] = [];
  for (let i = 0; i < fields.length; i++) {
    const f = fields[i]!;
    if (f.control === "list") out.push(<NestedList key={idOf(f)} form={form} f={f} alone={fields.length === 1 && f.label === group.name} />);
    else if (f.set) {
      const set = fields.filter((x) => x.set === f.set);
      if (set[0] === f) out.push(<FlagSet key={f.set} form={form} fields={set} />);
    } else out.push(<FieldView key={idOf(f)} form={form} f={f} />);
  }
  return (
    <section data-group={level === 3 ? group.name : undefined} className="scroll-mt-2 border-b border-line py-4 last:border-b-0">
      <Heading className={cx("font-semibold text-text-0", level === 3 ? "text-md tracking-tight" : "text-sm", open && "mb-3")}>
        {group.folded ? (
          <button type="button" aria-expanded={open} onClick={() => setFold((x) => !x)} className="inline-flex min-h-6 items-center gap-1 hover:text-gold-strong">
            {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
            {group.name}
            <span className="font-normal text-text-2">({fields.length})</span>
          </button>
        ) : (
          group.name
        )}
      </Heading>
      {open && group.note && <p className="-mt-2 mb-3 max-w-[78ch] text-xs text-text-2">{group.note}</p>}
      {open && <div className="grid grid-cols-[repeat(auto-fill,minmax(var(--field,200px),1fr))] gap-x-4 gap-y-3.5">{out}</div>}
    </section>
  );
}

/** A list, record or struct inside the row. A list's rows are added and removed here (`Form.rows`), or in the table. */
function NestedList({ form, f, alone }: { form: Form; f: Field; alone: boolean }) {
  const path = f.at[0] as Step[];
  const key = keyOf(path);
  const view = form.views.get(key);
  const failed = form.failed.get(key);
  const cell = form.cell(path);
  const { load } = form;
  useEffect(() => {
    if (!view && failed === undefined && cell) load(path);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, view, failed, load]);
  if (!cell) return null;
  const small = view && smallList(view);
  const grows = !!view && changesRows(form, path, view);
  return (
    <div data-field={columnsOf(f)} className="col-span-full flex min-w-0 flex-col gap-2">
      <div className="flex items-center gap-3 text-xs">
        {!alone && <span className="text-text-1">{f.label}</span>}
        {view && view.count > 0 && isRows(view) && <span className="text-text-2">{view.count > view.rows.length ? `the first ${view.rows.length} of ${view.count}` : `${view.count} ${view.count === 1 ? "row" : "rows"}`}</span>}
        {grows && (
          <Button tone="ghost" icon={Plus} className="ml-auto h-6 text-xs" onClick={() => form.rows!.add(path)} title="A new row at the end of this list (Undo takes it back)">
            Add
          </Button>
        )}
        <button type="button" title="This list in the table" onClick={() => form.openList(path)} className={cx("inline-flex items-center gap-1 text-text-2 hover:text-gold-strong", !grows && "ml-auto")}>
          <ListTree size={12} />
          Open in the table
        </button>
      </div>
      {f.hint && <p className="text-2xs text-text-2">{f.hint}</p>}
      {failed !== undefined ? <p className="text-xs text-text-2">{failed}</p> : !view ? <p className="text-xs text-text-2">Loading…</p> : view.rows.length === 0 ? <p className="text-xs text-text-2">{grows ? "Empty. Add adds a row." : "Empty."}</p> : small ? <SmallTable form={form} path={path} view={view} /> : <RowTabs form={form} path={path} view={view} />}
    </div>
  );
}

function SmallTable({ form, path, view }: { form: Form; path: Step[]; view: GridView }) {
  if (!isRows(view))
    return (
      <div className="grid grid-cols-[repeat(auto-fill,minmax(110px,1fr))] gap-x-3 gap-y-2">
        {view.rows.map((r, i) => (
          <div key={r.label} className="flex min-w-0 items-end gap-1">
            <div className="min-w-0 flex-1">
              <FieldView form={form} f={{ label: typeof r.step === "number" ? `${r.step + 1}` : r.label, at: [[...path, r.step]] }} />
            </div>
            <RemoveRow form={form} path={path} view={view} step={r.step} n={i + 1} />
          </div>
        ))}
      </div>
    );
  const fields = rowGroups(view, () => undefined).flatMap((g) => g.fields);
  const drop = (r: RowView, i: number) => <RemoveRow form={form} path={path} view={view} step={r.step} n={i + 1} />;
  const cells = (r: RowView, i: number) => fields.map((f) => within([...path, r.step], { ...f, label: `${f.label} ${i + 1}` }));
  // Slots of numbers (goods, set pieces) go side by side; a list with texts is a table.
  if (view.columns.every((c) => c.kind === "integer"))
    return (
      <>
        <p className="text-xs text-text-2">In each: {fields.map((f) => f.label.toLowerCase()).join(", ")}</p>
        <ol className="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-x-5 gap-y-2.5">
          {view.rows.map((r, i) => (
            <li key={r.label + i} className="flex min-w-0 gap-1.5">
              <span className="w-5 shrink-0 pt-1.5 text-right text-xs text-text-2 tabular">{i + 1}</span>
              {cells(r, i).map((f) => (
                <div key={idOf(f)} className="min-w-0 flex-1 last:flex-[1.6]">
                  <FieldView form={form} f={f} bare />
                </div>
              ))}
              {drop(r, i)}
            </li>
          ))}
        </ol>
      </>
    );
  return (
    <table className="w-full border-collapse text-xs">
      <thead>
        <tr className="text-left text-text-2">
          <th className="w-10 pb-1 font-normal"><span className="sr-only">Row</span></th>
          {fields.map((f) => (
            <th key={idOf(f)} title={f.hint} className="pb-1 font-normal">{f.label}</th>
          ))}
          <th className="w-7 pb-1"><span className="sr-only">Remove</span></th>
        </tr>
      </thead>
      <tbody>
        {view.rows.map((r, i) => (
          <tr key={r.label + i} className="border-t border-line align-top">
            <th scope="row" className="py-2.5 pr-2 text-right font-normal text-text-2 tabular">{i + 1}</th>
            {cells(r, i).map((f) => (
              <td key={idOf(f)} className="min-w-14 py-1 pr-3">{/* wide enough for a number where the column's name is short ("STR") */}
                <FieldView form={form} f={f} bare />
              </td>
            ))}
            <td className="py-1">{drop(r, i)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Whether this list's rows are added and removed in the form: a list of rows or of plain values that may grow. */
const changesRows = (form: Form, path: Step[], view: GridView): boolean => !!form.rows && listGrows(view) && form.rows.grows(path);

/** Removes row `n` (`step`) of a list inside the record (`Form.rows`); nothing where the list cannot shrink. */
function RemoveRow({ form, path, view, step, n }: { form: Form; path: Step[]; view: GridView; step: Step; n: number }) {
  if (!changesRows(form, path, view) || !removable(view, step)) return null;
  return <IconButton icon={X} label={`Remove row ${n}`} className="h-7 w-7 shrink-0 text-text-2 hover:text-err" onClick={() => form.rows!.remove(path, step)} />;
}

/** Rows with a form of their own (a skill's levels, a quest's rewards): one at a time, by number. */
function RowTabs({ form, path, view }: { form: Form; path: Step[]; view: GridView }) {
  const [at, setAt] = useState(0);
  const id = useId();
  const row = view.rows[at] ?? view.rows[0]!;
  const getOf = (step: Step): Get => Object.assign((p: Step[]) => form.get([...path, step, ...p]), { episode8: form.get.episode8 });
  const unused = view.rows.filter((r) => isUnused(view.typeName, getOf(r.step))).map((r) => r.step);
  const prefix = [...path, row.step];
  const groups = rowGroups(view, getOf(row.step)).map((g) => ({ ...g, fields: g.fields.map((f) => within(prefix, f)) }));
  const changes = form.changedUnder(prefix);
  return (
    <div>
      <div className="sticky top-0 z-[1] flex flex-wrap items-center gap-1 bg-bg-0 py-1.5">
        {view.rows.map((r, i) => (
          <button
            key={i}
            type="button"
            aria-pressed={r === row}
            aria-controls={id}
            aria-label={`Row ${i + 1}${unused.includes(r.step) ? ", not used" : ""}`}
            title={unused.includes(r.step) ? "Not used" : undefined}
            onClick={() => setAt(i)}
            className={cx("relative h-7 min-w-8 rounded-sm border px-1.5 font-mono text-xs", r === row ? "border-gold bg-gold/15 text-gold-strong" : "border-line-strong bg-bg-2 hover:text-text-0", r !== row && (unused.includes(r.step) ? "text-text-3" : "text-text-1"))}
          >
            {i + 1}
            {form.changedUnder([...path, r.step]) > 0 && <span aria-label="changed" className="absolute -top-0.5 -right-0.5 h-1.5 w-1.5 rounded-full bg-gold" />}
          </button>
        ))}
        <RemoveRow form={form} path={path} view={view} step={row.step} n={view.rows.indexOf(row) + 1} />
        {changes > 0 && view.rows.length > 1 && (
          <Button tone="ghost" icon={CopyCheck} className="ml-auto h-7 text-xs" title="Rows that are not used are left alone" onClick={() => form.copyToAll(path, row.step, unused)}>
            {view.count > view.rows.length ? `Copy these changes to the first ${view.rows.length} rows` : "Copy these changes to every row"}
          </Button>
        )}
      </div>
      <div id={id} key={String(row.step)}>
        <Groups form={form} groups={groups} level={4} />
      </div>
    </div>
  );
}

/** The search box over the form. */
export function FieldSearch({ value, onChange }: { value: string; onChange: (q: string) => void }) {
  return (
    <div className="relative flex min-w-32 flex-1 items-center">
      <Search size={14} className="pointer-events-none absolute left-2 text-text-2" />
      <TextInput value={value} onChange={(e) => onChange(e.target.value)} placeholder="Find a value" aria-label="Find a value" className="w-full pr-7 pl-7"
        onKeyDown={(e) => {
          if (e.key === "Escape" && value && !e.nativeEvent.isComposing) { e.preventDefault(); onChange(""); }
        }}
      />
      {value && <button type="button" aria-label="Clear value search" className="absolute right-0 grid size-7 place-items-center rounded-sm text-text-2 hover:text-text-0" onClick={() => onChange("")}><X size={14} /></button>}
    </div>
  );
}
