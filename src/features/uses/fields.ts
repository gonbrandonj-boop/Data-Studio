// One record in two open clients, field by field (CompareFields.tsx): what is the same, what differs, what only one of
// the two tables has, and which values can be taken across. Two clients may be of other episodes (other fields), read
// their texts as other code pages, and give one number another meaning: each is said for the field it is true of, and
// such a value is never ticked without the user. Pure: types only.

/** A field of one side: its column and its value in the record's row. */
export interface Side {
  ty: string;
  kind: string;
  /** The value as the table shows and takes it. */
  text: string;
  /** What a number names in that client, when it names something. */
  label: string | null;
  absent: boolean;
  editable: boolean;
  /** What the column is called on its form, when the studio has a name for it. */
  title: string | null;
  /** Where an edit of it is written under the row; null: it is not written by itself. */
  step: string | number | null;
}

/** One side's row as it was read. `protectedFields`, `oneNumber`: the fields that say which row it is. */
export interface Row {
  fields: Record<string, Side>;
  order: string[];
  protectedFields: string[];
  oneNumber: string[];
  codePage: string;
  format: string;
  /** The episodes the client is of, as its profile names them; absent when the studio does not know. */
  episode?: string;
}

export type FieldState = "same" | "differs" | "onlyHere" | "onlyThere";

export interface Field {
  key: string;
  title: string;
  here: Side | null;
  there: Side | null;
  state: FieldState;
  /** Why the other client's value cannot be taken, or null. */
  cannot: string | null;
  /** What to look at before taking it: it can be taken, and is not ticked until the user ticks it. */
  careful: string | null;
  /** The same number names another thing in each client. */
  meansOther: boolean;
}

const NESTED = ["list", "record", "struct"];
const TEXT = ["codePage", "utf8"];

function cannotTake(key: string, here: Side | null, there: Side | null, row: Row): string | null {
  if (!there) return null; // nothing to take
  if (!here) return "This client's table has no such field";
  if (row.protectedFields.includes(key) || row.oneNumber.includes(key)) return "It says which record this is: it is never taken across";
  if (NESTED.includes(here.kind) || NESTED.includes(there.kind)) return "It holds rows of its own: only their number is compared here";
  if (there.absent) return "The other client holds no value for it";
  if (!here.editable || here.step === null) return "It cannot be edited in this client's table";
  return null;
}

function carefulOf(here: Side, there: Side, pages: [string, string]): string | null {
  if (here.absent) return "This client's row holds no value for it: its table may refuse one, and then nothing is written";
  if (here.ty !== there.ty) return `Stored as ${here.ty} here and as ${there.ty} there: a value may not fit, and is refused if it does not`;
  if (TEXT.includes(here.kind) && here.kind === "codePage" && pages[0] !== pages[1]) return `Text read as ${pages[1]} there and written as ${pages[0]} here: check the letters`;
  if ((here.label ?? "") !== (there.label ?? "") && (here.label || there.label)) return "A number that names something: what it names there may be another record here";
  return null;
}

/** The two rows' fields: this client's in its own order, then those only the other has. */
export function compareFields(here: Row, there: Row): Field[] {
  const keys = [...here.order, ...there.order.filter((k) => !(k in here.fields))];
  return keys.map((key): Field => {
    const h = here.fields[key] ?? null, t = there.fields[key] ?? null;
    const state: FieldState = !t ? "onlyHere" : !h ? "onlyThere" : h.text === t.text && h.absent === t.absent ? "same" : "differs";
    const cannot = state === "same" || state === "onlyHere" ? null : cannotTake(key, h, t, here);
    const careful = state === "differs" && !cannot && h && t ? carefulOf(h, t, [here.codePage, there.codePage]) : null;
    const meansOther = state === "same" && !!h && !!t && (h.label ?? "") !== (t.label ?? "") && !!(h.label || t.label);
    return { key, title: h?.title ?? t?.title ?? key, here: h, there: t, state, cannot, careful, meansOther };
  });
}

/** The fields whose value can be taken: they differ, and nothing forbids it. */
export const takeable = (fields: readonly Field[]): Field[] => fields.filter((f) => f.state === "differs" && !f.cannot);

/** The fields ticked at first: those that can be taken with nothing to look at first. */
export const tickedAtFirst = (fields: readonly Field[]): string[] => takeable(fields).filter((f) => !f.careful).map((f) => f.key);

/** What is written into this client's row: the ticked values, as the other client shows them. */
export function writesOf(fields: readonly Field[], ticked: ReadonlySet<string>): { path: (string | number)[]; text: string }[] {
  return takeable(fields).flatMap((f) => (ticked.has(f.key) && f.here!.step !== null ? [{ path: [f.here!.step], text: f.there!.text }] : []));
}

export interface Counts { same: number; differs: number; onlyHere: number; onlyThere: number; cannot: number; careful: number; meansOther: number }

export function countsOf(fields: readonly Field[]): Counts {
  const of = (s: FieldState) => fields.filter((f) => f.state === s).length;
  return {
    same: of("same"),
    differs: of("differs"),
    onlyHere: of("onlyHere"),
    onlyThere: of("onlyThere"),
    cannot: fields.filter((f) => f.state === "differs" && f.cannot).length,
    careful: fields.filter((f) => f.careful).length,
    meansOther: fields.filter((f) => f.meansOther).length,
  };
}

const n = (count: number, one: string, many = `${one}s`): string => `${count.toLocaleString("en-US")} ${count === 1 ? one : many}`;

/** The comparison in a sentence, and what of the two clients differs before any value does. */
export function saidOf(c: Counts): string {
  const parts = [`${n(c.differs, "field differs", "fields differ")}`, `${c.same.toLocaleString("en-US")} ${c.same === 1 ? "is" : "are"} the same`];
  if (c.onlyHere) parts.push(`${n(c.onlyHere, "field")} only this client has`);
  if (c.onlyThere) parts.push(`${n(c.onlyThere, "field")} only the other has`);
  return `${parts.join(", ")}.`;
}

/** What differs between the two tables themselves, each as its own line; none when they are of one kind. */
export function tablesSaid(here: Row, there: Row, c: Counts): string[] {
  const out: string[] = [];
  if (here.episode && there.episode && here.episode !== there.episode) out.push(`The two clients are of other episodes (${here.episode} here, ${there.episode} there): the fields are matched by name, and a value one episode's game reads may mean nothing to the other's. Look at each value before you take it.`);
  if (here.format !== there.format) out.push(`The two tables are of other formats (${here.format} here, ${there.format} there): a field only one of them has cannot be taken across.`);
  else if (c.onlyHere || c.onlyThere) out.push("The two tables do not have the same fields: a field only one of them has cannot be taken across.");
  if (here.codePage !== there.codePage) out.push(`Their texts are read as other code pages (${here.codePage} here, ${there.codePage} there): a text taken across is written in this client's, and letters it does not have are refused.`);
  if (c.meansOther) out.push(`${n(c.meansOther, "field holds", "fields hold")} the same number, which names another thing in each client.`);
  return out;
}

/** Said when the other client's table changed between the read that is shown and the transfer. */
export const SOURCE_CHANGED = "the other client's table changed since its values were read here. They are read again: look at them, then take them.";

/** What a side's value shows: its text, and what a number names. */
export const sideSaid = (s: Side | null): string => (!s ? "no such field" : s.absent ? "no value" : s.label ? `${s.text} (${s.label})` : s.text === "" ? "empty" : s.text);

const NUMBER = /^-?\d+(\.\d+)?$/;

/** What taking the other client's number changes here, for two amounts that differ: the step and, where this client's
 *  is not 0, its share of it ("−55 · −78.6%"). Null for texts, for a number that names something, and for the same. */
export function deltaSaid(here: Side | null, there: Side | null): string | null {
  if (!here || !there || here.absent || there.absent || here.label || there.label) return null;
  if (TEXT.includes(here.kind) || TEXT.includes(there.kind) || !NUMBER.test(here.text) || !NUMBER.test(there.text)) return null;
  const from = Number(here.text), step = Number(there.text) - from;
  if (step === 0) return null;
  const sign = step > 0 ? "+" : "\u2212";
  const size = `${sign}${Math.abs(step).toLocaleString("en-US", { maximumFractionDigits: 2 })}`;
  return from === 0 ? size : `${size} · ${sign}${(Math.abs(step / from) * 100).toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 })}%`;
}

/** The fields whose title or own name holds the words typed, in any case; every one with nothing typed. */
export function fieldsFound(fields: readonly Field[], words: string): Field[] {
  const w = words.trim().toLowerCase();
  return w ? fields.filter((f) => f.title.toLowerCase().includes(w) || f.key.toLowerCase().includes(w)) : [...fields];
}
