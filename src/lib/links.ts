// The words of Check links, Check files and Check tables, and where a click on a line goes. Pure: no React, no Tauri.
import type { Step } from "./api.ts";
import { formatCount } from "./format.ts";
import type { NpcWrong } from "./npcNumbers.ts";

/** A table with broken links: open, or an archive's entry. */
export interface LinkTable {
  title: string;
  tableId: number | null;
  archiveId: number | null;
  entry: number;
  /** All of its lines; the list holds the first of them. */
  found: number;
}

export interface BrokenLink {
  /** In the check's tables. */
  table: number;
  path: Step[];
  /** What finds its row in the list; null: the row's number. */
  key: string | null;
  /** Without a key, what the row held: its number says nothing once rows moved. */
  held: string | null;
  name: string | null;
  why: string;
  /** Check files: the first of the files a costume or an item lacks, for the line that stands for them. */
  files: string[];
  filesFound: number;
  /** The line is no link but what is wrong with the numbers of the NPCs of type `kind`, which the NPC window repairs. */
  npc?: { kind: number; wrong: NpcWrong } | null;
  /** Check tables: "error" when the client refuses the table for it, else "warning". */
  severity?: "error" | "warning" | null;
}

/** The three checks of a client's tables: links that lead nowhere, files that are not there, and the client's own
 *  rules for a table (a number two rows have, a row it cannot reach, a list of the wrong length). */
export type CheckKind = "links" | "files" | "rules";
export const CHECK_KINDS: readonly CheckKind[] = ["rules", "links", "files"];
export const CHECK_LABEL: Record<CheckKind, string> = { links: "Check links", files: "Check files", rules: "Check tables" };
/** The command that starts each as a job. */
export const CHECK_COMMAND: Record<CheckKind, string> = { links: "links_check_client", files: "files_check_client", rules: "rules_check_client" };

/** A file of a model folder that no table names. */
interface UnusedFile {
  archiveId: number;
  entry: number;
  name: string;
  size: number;
}

export interface LinkCheck {
  tables: LinkTable[];
  checked: number;
  /** All that lead nowhere; `broken` holds the first of them. */
  found: number;
  broken: BrokenLink[];
  /** NPCs with a wrong number and gaps in the numbers, in the list too. */
  npcNumbers?: number;
  /** Check files: the lines that stand for a costume, and for an item that lacks many files. */
  costumes: number;
  items: number;
  notChecked: { target: string; links: number }[];
  unread: { title: string; why: string }[];
  /** Check files: all that no table names; `unused` holds the first of them. */
  unusedFound: number;
  unused: UnusedFile[];
  /** Check files: all that are not there and that only rows nothing draws name; `idle` holds the first of them. */
  idleFound: number;
  idle: { name: string; list: string }[];
  /** Check tables: those of `found` the client refuses a table for. */
  errors?: number;
}

/** That nothing was found; null when something was, or nothing was looked up. It claims no more than was looked at. */
export function allThere(check: LinkCheck, kind: CheckKind | boolean): string | null {
  if (check.found > 0 || check.npcNumbers || check.checked === 0) return null;
  const all = check.notChecked.length + check.unread.length === 0;
  const files = kind === true || kind === "files";
  if (kind === "rules") return all ? "The client would accept every table as it is." : "The client would accept every table that could be checked.";
  if (files) return all ? "Every model and file that was looked up is there." : "Every model and file of the tables that could be read is there.";
  return all ? "Every link that was looked up finds its row." : "Every link that could be checked finds its row.";
}

/** A word for a file that seems to be used by nothing while tables could not be read; null when all were. */
export function perhapsUsed(check: LinkCheck): string | null {
  const n = check.unread.length;
  if (n === 0) return null;
  return n === 1 ? "One thing was not checked (below), so it may use some of these." : `${formatCount(n)} things were not checked (below), so they may use some of these.`;
}

/** "71,207 links looked up, 66 lead nowhere" */
export function linkSums(check: LinkCheck): string {
  const one = check.found === 1;
  return `${formatCount(check.checked)} links looked up, ${formatCount(check.found)} ${one ? "leads" : "lead"} nowhere${check.npcNumbers ? `, ${formatCount(check.npcNumbers)} NPC ${check.npcNumbers === 1 ? "number is" : "numbers are"} wrong or missing` : ""}`;
}

/** "13 tables checked, 2 errors, 40 warnings" */
export function ruleSums(check: LinkCheck): string {
  const errors = check.errors ?? 0, warnings = check.found - errors;
  const count = (n: number, one: string) => `${formatCount(n)} ${one}${n === 1 ? "" : "s"}`;
  return `${count(check.checked, "table")} checked, ${count(errors, "error")}, ${count(warnings, "warning")}`;
}
/** The check's own sentence, by its kind. */
export const sumsOf = (check: LinkCheck, kind: CheckKind): string => (kind === "files" ? fileSums(check) : kind === "rules" ? ruleSums(check) : linkSums(check));

/** The lines of a check that are in the table `entry` of the client `archiveId`, as the list holds them. */
export function linesIn(check: LinkCheck, archiveId: number, entry: number): { table: LinkTable; links: BrokenLink[] } | null {
  const at = check.tables.findIndex((t) => t.archiveId === archiveId && t.entry === entry);
  const table = check.tables[at];
  return table ? { table, links: check.broken.filter((b) => b.table === at) } : null;
}

const lines = (check: LinkCheck) => check.tables.reduce((n, t) => n + t.found, 0);

/** "41,200 models and files looked up, 17,055 are not there, in 154 lines: 111 costumes and 43 other models and files" */
export function fileSums(check: LinkCheck): string {
  const { checked, found, costumes, items } = check;
  const sums = `${formatCount(checked)} models and files looked up, ${formatCount(found)} ${found === 1 ? "is" : "are"} not there`;
  const count = (n: number, one: string, many = `${one}s`) => (n === 0 ? [] : [`${formatCount(n)} ${n === 1 ? one : many}`]);
  const parts = [...count(costumes, "costume"), ...count(items, "item"), ...count(lines(check) - costumes - items, "other model or file", "other models and files")];
  if (costumes + items === 0) return sums;
  return `${sums}, in ${count(lines(check), "line")[0]}: ${parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}` : parts[0]}`;
}

/** That not all are listed; null when they are. */
export function linkRest(check: LinkCheck): string | null {
  const { broken } = check, found = lines(check);
  return found > broken.length ? `${formatCount(broken.length)} of ${formatCount(found)} are listed. Repair some, then check again.` : null;
}

/** The broken links by table, in the order they were found. */
export function byTable(check: LinkCheck): { table: LinkTable; links: BrokenLink[] }[] {
  return check.tables.map((table, i) => ({ table, links: check.broken.filter((b) => b.table === i) }));
}

/** "quests, row 1,125, results 2, reward_items 1, type_id": a row by its place, which is the grid's #. */
export function linkPlace(path: Step[]): string {
  const parts: string[] = [];
  path.forEach((step, i) => {
    if (typeof step === "string") parts.push(step);
    else if (i === 1) parts.push(`row ${formatCount(step)}`);
    else parts[parts.length - 1] += ` ${formatCount(step)}`;
  });
  return parts.join(", ");
}

/** The row to show for a link, and its field in that row (a list inside the row is its field); undefined for a link
 *  outside a list. */
export function linkFocus(link: BrokenLink): { path: Step[]; key: string | number; row: number; field?: string } | undefined {
  const [list, row, field] = link.path;
  if (typeof list !== "string" || typeof row !== "number") return undefined;
  return { path: [list], key: link.key ?? row, row, ...(typeof field === "string" ? { field } : {}) };
}
