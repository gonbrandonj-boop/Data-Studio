// Check client's words: its progress, its sums and how much of a long group shows. Pure: no React,
// no Tauri.
import type { ClientCheck, Group } from "../../lib/legacy/checkApi.ts";
import { formatCount } from "../../lib/format.ts";

/** The most files of one group listed; the rest are counted. */
export const LISTED = 200;

/** "Checking 1,234 of 48,119 files (2%)". */
export function checkProgressText(job: { done: number; total: number } | undefined): string {
  if (!job?.total) return "Reading the client's index…";
  return `Checking ${formatCount(job.done)} of ${formatCount(job.total)} files (${Math.floor((job.done / job.total) * 100)}%)`;
}

const filesIn = (groups: Group[]) => groups.reduce((n, g) => n + g.files.length, 0);

/** "48,119 files: 47,500 fine, 30 flagged, 589 not checked" (a file may be flagged for two reasons). */
export function checkSums(check: ClientCheck): string {
  return `${formatCount(check.files)} files: ${formatCount(check.fine)} fine, ${formatCount(filesIn(check.flagged))} flagged, ${formatCount(filesIn(check.notChecked))} not checked`;
}

/** "and 1,234 more", for the files of `group` past [`LISTED`]; null when all show. */
export function moreText(group: Group): string | null {
  const more = group.files.length - LISTED;
  return more > 0 ? `and ${formatCount(more)} more` : null;
}
