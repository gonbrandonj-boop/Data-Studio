// What becomes of each field of a record in a change of format, as the backend counts it (`episode_fields.rs`), in the
// words the review shows. Pure: FieldsFared.tsx draws it.

/** `table_format.rs` `FieldFared`: one field, the rows of the table and those whose value is not kept. */
export type FieldFared = { what: string; fate: Fate; unit: string; rows: number; changed: number };
export type Fate = "dropped" | "cut" | "filled" | "mapped" | "moved" | "copied";

/** The fates, the worst first: the order the backend sends them in and the review lists them in. */
export const FATES: readonly Fate[] = ["dropped", "cut", "filled", "mapped", "moved", "copied"];

const WORDS: Record<Fate, { one: string; hint: string }> = {
  dropped: { one: "No place", hint: "The new format has no place for it: a row's value there is not kept" },
  cut: { one: "Cut short", hint: "The new format holds fewer of its bytes: a value that needs the others is not kept" },
  filled: { one: "Filled in", hint: "The table has none: every row gets the value the list above says" },
  mapped: { one: "By column", hint: "Episode 8's files hold it as a column: the value goes by the field, not by its place" },
  moved: { one: "Moved", hint: "The same bytes, at another place of the record" },
  copied: { one: "Copied", hint: "The same bytes, at the same place of the record" },
};

export const fateWord = (fate: Fate): string => WORDS[fate].one;
export const fateHint = (fate: Fate): string => WORDS[fate].hint;

const count = (n: number, one: string) => `${n.toLocaleString("en-US")} ${one}${n === 1 ? "" : "s"}`;

/** How many fields each fate has, the worst first, without those that have none: "2 no place, 1 filled in, 48 moved". */
export function faredSummary(fields: readonly FieldFared[]): string {
  const parts = FATES.map((fate) => [fate, fields.filter((f) => f.fate === fate).length] as const).filter(([, n]) => n > 0);
  return parts.map(([fate, n]) => `${n} ${fateWord(fate).toLowerCase()}`).join(", ");
}

/** What a field's rows are told as: how many lose their value, of how many. */
export function faredRows(f: FieldFared): string {
  const unit = f.unit;
  if (f.fate === "dropped" || f.fate === "cut") return f.changed === 0 ? `No ${unit} has a value there` : `${count(f.changed, unit)} of ${f.rows.toLocaleString("en-US")} lose${f.changed === 1 ? "s" : ""} the value`;
  return `All ${count(f.rows, unit)}`;
}

/** Whether a field is one the user has to look at: a value of some row is not kept. */
export const faredLoses = (f: FieldFared): boolean => (f.fate === "dropped" || f.fate === "cut") && f.changed > 0;
