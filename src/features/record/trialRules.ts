// "Try edit" beside the game preview (Direction D v31's trial under an item's model): which fields of the row's form
// a value can be tried on, the row read with a tried value in it, and what the trial says. Pure: the trial itself is
// TryEdit.tsx, and what makes a tried value an edit is the form's own write (table/fieldWrite.ts).

import type { Step } from "../../lib/api.ts";
import type { ShownGroup } from "../table/recordForm.ts";
import { rangeOf } from "../table/numbers.ts";
import { checkField, keyOf, placesOf, readField, readPlace, writeField, type Field, type Get } from "./form.ts";

export interface TrialGroup { name: string; fields: Field[] }
type TypeOf = (path: Step[]) => string | undefined;

/** A field by its name and its first place: the form has no two of those. */
export const trialId = (f: Field): string => `${f.label}|${JSON.stringify(f.at[0])}`;

/** The fields a value is tried on: the numbers typed into a plain box that this row has, under their groups' names.
 *  A choice, a flag, a colour, a model and a text are edited where their own control is (Properties). */
export function trialFields(groups: readonly ShownGroup[], get: Get, typeOf: TypeOf): TrialGroup[] {
  return groups.flatMap((g): TrialGroup[] => {
    const fields = g.items.flatMap((i) => (i.kind === "field" && i.control === "text" && !i.field.options && readField(i.field, get) !== undefined && checkField(i.field, get, "x", typeOf) !== null ? [i.field] : []));
    return fields.length > 0 ? [{ name: g.name, fields }] : [];
  });
}

/** The field asked for by its id, or the first there is. */
export function trialField(groups: readonly TrialGroup[], id: string | undefined): Field | null {
  const all = groups.flatMap((g) => g.fields);
  return all.find((f) => trialId(f) === id) ?? all[0] ?? null;
}

/** The row read with `text` (a value the field takes) in every place of field `f`: nothing is written anywhere. */
export function tried(get: Get, f: Field, text: string): Get {
  const there = new Map(writeField(f, get, text).map((w) => [keyOf(w.path), w.text]));
  return Object.assign((path: Step[]) => there.get(keyOf(path)) ?? get(path), { own: get.own, episode8: get.episode8 });
}

/** What a tried value is beside the one the row holds. */
export function trialSaid(label: string, was: string, now: string): string {
  const a = Number(was), b = Number(now);
  if (was === now || (Number.isFinite(a) && a === b)) return `${label} stays ${was}`;
  const by = Number.isFinite(a) && Number.isFinite(b) ? ` (${Math.abs(b - a).toLocaleString("en-US")} ${b > a ? "more" : "less"})` : "";
  return `${label} ${was} would be ${now}${by}`;
}

/** Why a tried value cannot be made an edit, or null. `problem`: why the field does not take the text. */
export function makeWhy(a: { editable: boolean; readOnly?: string | null; problem: string | null; same: boolean; label: string }): string | null {
  if (a.problem !== null) return `${a.label} ${a.problem}`;
  if (a.same) return `The row holds this value already`;
  if (!a.editable) return a.readOnly ?? "This file is read-only: the value is tried, not written";
  return null;
}

// ---- The three steps over Properties (v31's `Trial11`): the scale a value is dragged on, what a value would do, and
// the rows that hold the values nearest to it.

/** Shift+E alone opens the trial and closes it (v31's key): never with another modifier, never held down, never
 *  while text is composed. Where it is taken is the caller's (the model, and the trial itself outside its boxes). */
export const isTrialKey = (e: { key: string; shiftKey: boolean; ctrlKey: boolean; altKey: boolean; metaKey: boolean; repeat?: boolean; isComposing?: boolean }): boolean =>
  e.key.toLowerCase() === "e" && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && !e.isComposing;

/** The least and the most a field's places take: the type's own limits, the game's `range` inside them, and for a
 *  number that stands on another (`over`: an item's highest attack) that number under both. The form's own check
 *  (`checkField`) is what refuses a value; this is only how far the scale reaches. */
export function limitsOf(f: Field, get: Get, typeOf: TypeOf): { min: number; max: number; integer: boolean } {
  const names = placesOf(f, get).map((p) => (Array.isArray(p) ? (typeOf(p) ?? "") : p.size === 1 ? "ubyte" : p.size === 2 ? "ushort" : "uint"));
  const types = names.map(rangeOf);
  let min = Math.max(...types.map((t) => t?.min ?? -Infinity)), max = Math.min(...types.map((t) => t?.max ?? Infinity));
  // Whole wherever a place of it is (a 64-bit number has no range here and is whole too), and no place holds a fraction.
  const integer = !types.some((t) => t && !t.integer) && names.some((n, i) => types[i]?.integer || n === "long" || n === "ulong");
  const underAt = f.over?.at.find((p) => readPlace(p, get) !== undefined);
  const under = underAt ? Number(readPlace(underAt, get)) : 0;
  if (Number.isFinite(under) && under !== 0) (min += under, max += under);
  if (f.range) (min = Math.max(min, f.range[0]), max = Math.min(max, f.range[1]));
  // The lower of two that share a sum (an item's lowest attack under its highest) reaches as far as the sum.
  if (f.holds) {
    const mine = Number(readField(f, get)), theirs = f.holds.at.map((p) => readPlace(p, get)).find((t) => t !== undefined);
    if (Number.isFinite(mine) && theirs !== undefined && Number.isFinite(Number(theirs))) max = Math.min(max, mine + Number(theirs));
  }
  // A 64-bit number has no range here: as far as a number is told apart, below 0 only where it is signed.
  const signed = names.some((n) => n === "long");
  return { min: Number.isFinite(min) ? min : signed ? -Number.MAX_SAFE_INTEGER : 0, max: Number.isFinite(max) ? max : Number.MAX_SAFE_INTEGER, integer };
}

export interface Scale { min: number; max: number; step: number }

/** The scale: from 0 (the field's least, where that is above 0; under 0 only for a number that is) up to a round
 *  number above twice the saved value, well above the one tried from and no less than the most any row of its kind
 *  holds (`most`, once those rows are read; the reference's samples have such an end written in for each number),
 *  never past what the field takes. */
export function scaleOf(a: { saved: number | null; prior: number; min: number; max: number; integer: boolean; most?: number | null }): Scale {
  const known = [a.saved, a.prior].filter((n): n is number => n !== null && Number.isFinite(n));
  const low = Math.min(0, ...known);
  const min = a.min > 0 ? a.min : Math.max(a.min, low < 0 ? low * 2 : 0);
  const upper = Math.max(1, Math.min(a.max, Math.max((a.saved ?? 0) * 2, (Number.isFinite(a.prior) ? a.prior : 0) * 1.4, 25, a.most != null && Number.isFinite(a.most) ? a.most : 0)));
  const round = Math.min(10, Math.max(1, a.max));
  const max = Math.max(min + 1, Math.min(a.max, Math.ceil(upper / round) * round));
  return { min, max, step: a.integer ? 1 : (max - min) / 200 };
}

/** Where a number stands on the scale, in hundredths of its length. */
export const placeOn = (s: Scale, n: number): number => (Number.isFinite(n) ? Math.min(100, Math.max(0, ((n - s.min) * 100) / (s.max - s.min))) : 0);

const shown = (n: number): string => n.toLocaleString("en-US", { maximumFractionDigits: 3 });

/** Beside the saved value: how far the tried one is from the one the trial began on. */
export function deltaSaid(prior: string, value: string | null): string {
  const a = Number(prior), b = value === null ? NaN : Number(value);
  if (value === null || !Number.isFinite(a) || !Number.isFinite(b)) return "Check value";
  return a === b ? "Unchanged" : `${b > a ? "+" : "−"}${shown(Math.abs(b - a))} from ${shown(a)}`;
}

/**
 * What a tried value would do, in words. `saved`: the field as last saved, null where the row has no saved value (a
 * new row). `range`: for a number bound to another (an item's lowest and highest attack), the two as they would be.
 * `lines`: how many lines of the game's tooltip would differ, where the row has one.
 */
export function effectSaid(a: { label: string; saved: string | null; prior: string; value: string; range?: { low: string; high: string } | null; lines?: number | null }): { title: string; text: string } {
  const base = a.saved ?? a.prior, s = Number(base), v = Number(a.value);
  const tip = a.lines ? ` ${a.lines === 1 ? "One line" : `${a.lines} lines`} of the game's tooltip would differ.` : "";
  const from = a.saved !== null ? "saved" : "current";
  if (a.label === "Required level" && Number.isInteger(s) && Number.isInteger(v)) {
    const title = `Compared with the ${from} level ${shown(s)}`;
    if (v === s) return { title, text: `The ${from} level requirement stays the same.` };
    // A character's level starts at 1: between a requirement of 0 and of 1 nobody gains or loses the row.
    if (Math.max(1, v) === Math.max(1, s)) return { title, text: `Every character meets either requirement.${tip}` };
    if (v > s) {
      const lowest = Math.max(1, s);
      return { title, text: `${lowest >= v - 1 ? `Characters at level ${shown(v - 1)}` : s <= 1 ? `Characters below level ${shown(v)}` : `Characters at levels ${shown(lowest)}–${shown(v - 1)}`} would lose access.${tip}` };
    }
    return { title, text: `${v <= 1 ? `Every character below level ${shown(s)}` : s - v === 1 ? `Characters at level ${shown(v)}` : `Characters at levels ${shown(v)}–${shown(s - 1)}`} would meet this requirement.${tip}` };
  }
  const title = "Effect on this row";
  if (a.range) return { title, text: `${a.label === "Min attack" || a.label === "Max attack" ? "Attack" : "The range"} would be ${a.range.low}–${a.range.high}.${tip}` };
  if (!Number.isFinite(s) || !Number.isFinite(v)) return { title, text: `The ${from} value is ${base}.${tip}` };
  return { title, text: `The ${from} value is ${shown(s)}. ${v === s ? "This matches it." : `${v > s ? "Increase" : "Decrease"} by ${shown(Math.abs(v - s))}.`}${tip}` };
}

export interface Near<Icon = unknown> { index: number; name: string; value: number; /** The row's picture, where its table has one. */ icon?: Icon | null }

/** The rows whose value is nearest to `value`, the row itself left out: three of them, the nearer first, and of two
 *  as near the one higher in the list. */
export function nearest<N extends Near>(rows: readonly N[], value: number, self: number, most = 3): N[] {
  if (!Number.isFinite(value)) return [];
  return rows.filter((r) => r.index !== self && Number.isFinite(r.value)).sort((a, b) => Math.abs(a.value - value) - Math.abs(b.value - value) || a.index - b.index).slice(0, most);
}

/** The field the guided first edit is made on (Direction D v31: an item's level requirement). */
export const GUIDED_FIELD = "Required level";
/** The guided first edit's steps by name (Direction D v31 `TrialSteps13`: Preview, Check, Draft). The third is
 *  "Edit" here: what the last step makes is an unsaved edit of the open table, and the studio has no drafts. */
export const GUIDED_STEPS = ["Preview", "Check", "Edit"] as const;
/** What the guided trial says where it has words of its own: `said` is the step's own (`stepSaid`). `suggest`: the
 *  level it offers, null where the number tried is not the level. */
export function guidedSaid(said: { title: string; text: string }, a: { step: TrialStep; readOnly: boolean; suggest: number | null }): { title: string; text: string } {
  if (a.step !== 0) return said;
  return { title: "Your first edit", text: a.readOnly || a.suggest === null ? said.text : `Try level ${a.suggest} or choose your own. Check the effect before making the edit.` };
}
/** Whether the guided trial's own edit can still be taken back by one Undo: the row holds it, and the table has
 *  not been changed, undone or saved since (`revision` is the table's change count, `madeAt` what it was when the
 *  edit was shown). A step that is a part of a larger action is the table's own Undo's to take. */
export function canUndoOwn(a: { kept: boolean; restored: boolean; canUndo: boolean; grouped: boolean; revision: number; madeAt: number | null; dirty: boolean }): boolean {
  return a.kept && !a.restored && a.canUndo && !a.grouped && a.dirty && a.madeAt !== null && a.revision === a.madeAt;
}

/** The three steps, and what each is called. `kept`: at the last step, the row still holds the value that was written. */
export type TrialStep = 0 | 1 | 2;
export function stepSaid(a: { step: TrialStep; readOnly: boolean; restore: boolean; kept: boolean; back: boolean; table: string; /** The table has no unsaved edit (any more). */ saved?: boolean }): { title: string; text: string } {
  if (a.step === 0) return { title: "Try a change", text: a.readOnly ? "This table is read-only: a value can be tried here, and nothing is changed." : "Drag the scale or enter an exact value." };
  if (a.step === 1) return { title: "Check the change", text: `This changes one field of ${a.table} as it is open here. Nothing is saved: your files stay untouched.` };
  if (a.kept) return a.restore ? { title: "Saved value restored", text: "This field is as last saved again." } : a.saved ? { title: "Edit made", text: `Only this field changed, and ${a.table} has been saved since.` } : { title: "Edit made", text: `Only this field changed: an unsaved edit of ${a.table}, which Undo takes back. Review shows it beside your other edits.` };
  return a.back ? { title: "Change reversed", text: "The value from before is back. You can try another change." } : { title: "Value changed", text: "The row no longer holds the value that was tried." };
}
