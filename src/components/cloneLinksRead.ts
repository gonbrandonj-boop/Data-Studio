// "Clone" in Quick edit: the places chosen for the copy, read from their tables as they are now, as the parts of the
// copy made there (cloneLinks.ts decides each). A table is opened behind as "Where it is used" opens one; nothing is
// written here.
import { api, errorMessage, type CloneLinked, type GridView } from "../lib/api";
import { openTableBehind } from "../stores/app";
import { MOST_GOODS, noneTaken, partFor, type Follow, type Part, type Slot, type Taken } from "./cloneLinks";
import { tableName } from "./usedRules";

/** What was found for one place: where the copy goes, or why it cannot. */
export type FollowLine = { text: string } | { why: string };

export interface Planned {
  /** The parts by table, as `table_clone` takes them. */
  linked: CloneLinked[];
  /** One line a place, by its `Follow.at`. */
  lines: Record<number, FollowLine>;
  /** The tables that got a tab for this read: the form closes those it leaves unchanged. */
  opened: number[];
}

const slotsOf = (view: GridView): Slot[] =>
  view.rows.map((r) => ({ step: r.step, values: Object.fromEntries(view.columns.map((c, i) => [c.key, r.cells[i]?.text ?? ""])) }));

/** The parts that put the copy `copy` where the original `original` is, for the places `chosen`. A place that cannot
 *  take it is said in its line and left out; a table read at two revisions is not written at all. */
export async function planFollows(archiveId: number, chosen: Follow[], original: number, copy: number): Promise<Planned> {
  const lines: Record<number, FollowLine> = {};
  const linked: CloneLinked[] = [];
  const opened: number[] = [];
  const entries = [...new Set(chosen.map((f) => f.table.entry))];
  for (const entry of entries) {
    const here = chosen.filter((f) => f.table.entry === entry);
    const say = (why: string) => here.forEach((f) => (lines[f.at] = { why }));
    try {
      const { info, added } = await openTableBehind(archiveId, entry);
      if (added) opened.push(info.tableId);
      if (!info.editable) {
        say(`${tableName(here[0]!.table.title)} is read only${info.readOnlyReason ? `: ${info.readOnlyReason}` : ""}.`);
        continue;
      }
      const parts: Part[] = [];
      const taken = new Map<string, Taken>();
      let revision: number | null = null;
      let moved = false;
      for (const f of here) {
        const view = await api.tableView(info.tableId, f.list, 0, MOST_GOODS + 1, "", []);
        revision ??= view.tableRevision;
        moved ||= view.tableRevision !== revision;
        const of = JSON.stringify(f.list);
        const held = taken.get(of) ?? noneTaken();
        taken.set(of, held);
        const found = partFor(f, slotsOf(view), view.count, held, original, copy);
        if ("part" in found) parts.push(found.part);
        lines[f.at] = "part" in found ? { text: found.text } : found;
      }
      if (moved) say(`${tableName(here[0]!.table.title)} changed while its places were read: look at the copy again.`);
      else if (parts.length && revision !== null) linked.push({ tableId: info.tableId, revision, parts });
    } catch (e) {
      say(errorMessage(e));
    }
  }
  return { linked, lines, opened };
}

/** Whether two plans say the same of every place: what Create is about to write is what the form shows. */
export const sameLines = (a: Record<number, FollowLine>, b: Record<number, FollowLine>, places: Follow[]): boolean =>
  places.every((f) => JSON.stringify(a[f.at] ?? null) === JSON.stringify(b[f.at] ?? null));
