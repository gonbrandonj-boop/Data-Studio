// Pure helpers of the import and export dialogs (Node-tested: erasable syntax, types only from the api).
import { formatCount } from "../../lib/format.ts";
import type { ColumnView, ImportPlan, Step, TableFormat, TableInfo } from "../../lib/api";

const TYPED = ["integer", "float", "bool", "utf8", "codePage", "numbers"];

/** What an import column can go to: `#`, the key field, then every other typed column that is editable or one of
 *  `keys` (those are compared with the row, never written), in schema order. */
export function importTargets(columns: ColumnView[], identityField: string | null, keys: string[]): { value: string; label: string }[] {
  const typed = columns.filter((c) => (c.editable || keys.includes(c.key)) && TYPED.includes(c.kind) && c.key !== identityField);
  return [
    { value: "#", label: "# (row number)" },
    ...(identityField ? [{ value: identityField, label: `${identityField} (matches rows)` }] : []),
    ...typed.map((c) => ({ value: c.key, label: c.key })),
  ];
}

/** `<file>-<path joined by "." or "root">.<format>`. */
export function exportName(title: string, path: Step[], format: TableFormat): string {
  return `${title.split(/[\\/]/).pop() ?? "table"}-${path.join(".") || "root"}.${format}`;
}

/** An Episode 8 language file (`DBItemText_GER.SData`): its texts find their rows and columns without any choice. */
export function isLanguageFile(file: string): boolean {
  return /\.sdata$/i.test(file);
}

/** What else the texts of a language file reach: the text file a save writes. */
export function textsGoTo(info: Pick<TableInfo, "file" | "format">): string | null {
  const beside = info.file && /texts from (.+)$/.exec(info.format)?.[1];
  return beside ? `Saving writes them into ${beside}.` : null;
}

/** The import choices as one comparable string: a plan is current only for the key it was made for. */
export function planKey(c: { format: TableFormat; header: boolean | null; mapping: (string | null)[] | null; add: boolean }): string {
  return JSON.stringify([c.format, c.header, c.mapping, c.add]);
}

/** The code page a language file was read in, in words; a guess is said as one, with what to do. Null for a file of
 *  rows, which has no page of its own. */
export function importPage(plan: Pick<ImportPlan, "codePage" | "pageUnsure">): { words: string; guess: boolean } | null {
  if (plan.codePage === null) return null;
  return plan.pageUnsure
    ? { guess: true, words: `The code page of this file is not certain: its texts are read as ${plan.codePage}, and either nothing settles that or they look written in another page. Look at the texts below: if they read wrong, do not import. Open that file as a table, choose its code page there, then import again.` }
    : { guess: false, words: `The file's texts are read as ${plan.codePage}.` };
}

/** What an import did, for its toast. */
export function importDone(changes: number, added: number): string {
  const cells = `${formatCount(changes)} changed ${changes === 1 ? "cell" : "cells"}`;
  const rows = `${formatCount(added)} new ${added === 1 ? "row" : "rows"}`;
  return `Imported ${!added ? cells : !changes ? rows : `${cells} and ${rows}`} (one undo step)`;
}

/** Why Apply is off, in words; null when it is on. It needs a plan made for exactly the choices on screen: clean, with
 *  changes, not refused, no `error` of a newer one, nothing running. */
export function whyNotApply(a: { plan: ImportPlan | null; planKey: string | null; choicesKey: string; error: string | null; busy: boolean; refused: boolean }): string | null {
  if (a.error) return a.error;
  if (a.busy) return "Waiting for the last change to finish…";
  if (!a.plan || a.planKey !== a.choicesKey || a.refused) return "Reading the file…";
  const { problems, moreProblems, changes, added, skipped } = a.plan;
  if (problems[0]) {
    const more = problems.length - 1 + moreProblems;
    return problems[0].message + (more > 0 ? ` (and ${formatCount(more)} more, listed above)` : "");
  }
  if (changes + added === 0) return skipped?.length ? "Nothing to apply: no row of the file changes the table." : "Nothing to apply: the table has these values already.";
  return null;
}
