// The words of the list of unsaved changes (ChangedFields.tsx), and where a click on one goes. Pure: no React.
import type { Step, TableChange, TableState } from "../../lib/api";
import type { TableFocus } from "../../stores/app";
import { fieldTitle } from "../record/names.ts";
import { words } from "../record/form.ts";
import { formatCount } from "../../lib/format.ts";

/** How many changes one page shows; the list says which of them they are. */
export const CHANGES_PAGE = 200;

/** `12 · Long Sword`, and the ID the row had when saved, when that was another one. */
export const rowText = (c: TableChange): string =>
  [c.id === null ? "The table" : c.name ? `${c.id} · ${c.name}` : c.id, c.idWas !== null && `(was ${c.idWas})`].filter(Boolean).join(" ");

/** Where inside the table's row it is, and the field: `Levels 2 › Damage`. */
export function fieldText(c: TableChange): string {
  // The steps after the row of the table's own list, or all of them where it has none.
  const steps = c.path.slice(c.id === null ? 0 : 2, c.kind === "cell" ? -1 : undefined);
  const places = steps.flatMap((s, i) => (typeof s === "number" ? [] : [typeof steps[i + 1] === "number" ? `${words(s)} ${steps[i + 1]}` : words(s)]));
  return [...places, ...(c.kind === "cell" ? [fieldTitle(c.typeName, c.field, c.partOf, c.itemType)] : [])].join(" › ");
}

/** A line of the comparison with another file; `twin`: the column that says the same and is taken with it, when it does not (session/changes.rs). */
type Difference = TableChange & { twin?: { field: string; was: string; now: string } | null };

/** What the line says of one side: both columns' values when they are not the same. */
export function sideText(c: Difference, side: "was" | "now"): string {
  const { twin } = c;
  return twin ? `${c[side] || "empty"} · ${fieldTitle(c.typeName, twin.field, null, c.itemType)}: ${twin[side] || "empty"}` : c[side];
}

/** What is said beside the comparison; `codePage`: what the file's texts are read as, when it cannot be told. */
export const besideNote = (codePage: string | null | undefined): string =>
  `That file is not changed.${codePage ? ` Its texts are read as ${codePage}, as this table's: the file does not say which code page it was written in.` : ""}`;

export const changeName = (c: TableChange): string => [rowText(c), fieldText(c)].filter(Boolean).join(", ");

/** The list a change is in, and its row to select there; a removed row has none. */
export function changeFocus(c: TableChange, valid: () => boolean): { path: Step[]; focus: TableFocus | null } {
  if (c.row === null || c.kind === "removed") return { path: c.list, focus: null };
  const quoted = (key: string) => (/^\w+$/.test(key) ? key : `"${key.replaceAll('"', '""')}"`);
  const key = c.list.length === 1 && c.key !== null ? quoted(c.key) : c.row;
  return { path: c.list, focus: { path: c.list, key, row: c.row, valid } };
}

/** `1 to 200 of 4,120 changes since the last save`, or differences from the file `other`; one page names only their number. */
export function pageText(offset: number, shown: number, total: number, other?: string): string {
  const all = `${formatCount(total)} ${other ? "difference" : "change"}${total === 1 ? "" : "s"} ${other ? `from ${other}` : "since the last save"}`;
  return shown === total ? all : `${formatCount(offset + 1)} to ${formatCount(offset + shown)} of ${all}`;
}

/** The first change of the page to show: the last page when the one shown has none left. */
export const pageAt = (offset: number, total: number): number => Math.max(0, Math.min(offset, Math.ceil(total / CHANGES_PAGE - 1) * CHANGES_PAGE));

/** A list read at `revision` is about the table as it is now. */
export const isCurrent = (revision: number, state: TableState | undefined): boolean => state?.revision === revision;
