// Checkpoints: the open tables kept under one name, and put back together. A checkpoint is every snapshot of that
// name among the open tables (features/history: a snapshot is of one whole table, kept on this PC outside the
// client). What is listed, what a tick may be on, and what is said before and after. Pure: types only.
import type { Kept, SnapshotDiff } from "../history/api.ts";

/** An open table, as the page lists it. `client`: the open client it is of; null: a file of its own. */
export interface OpenTable {
  tableId: number;
  key: string;
  title: string;
  client: number | null;
  dirty: boolean;
  /** Changes since its last save; null: not counted. */
  unsaved: number | null;
  /** Counts the table's edits (TableState.revision). */
  revision: number;
  /** Why nothing can be put back into it, or null. */
  locked: string | null;
}

/** One table's snapshot in a checkpoint. */
export interface Part {
  id: string;
  table: OpenTable;
  kept: Kept;
}
export interface Checkpoint {
  name: string;
  /** When its newest snapshot was taken. */
  at: number;
  parts: Part[];
}

export const partId = (tableId: number, file: string): string => `${tableId}:${file}`;

/** The checkpoints among the open tables, the newest first: the snapshots the user named, by their name. One the
 *  studio kept by itself, and one that does not read, stay in the table's own History. */
export function checkpointsOf(open: readonly OpenTable[], kept: Readonly<Record<number, readonly Kept[] | undefined>>): Checkpoint[] {
  const by = new Map<string, Checkpoint>();
  for (const table of open)
    for (const k of kept[table.tableId] ?? []) {
      if (k.auto || k.problem) continue;
      let c = by.get(k.name);
      if (!c) by.set(k.name, (c = { name: k.name, at: 0, parts: [] }));
      c.parts.push({ id: partId(table.tableId, k.file), table, kept: k });
      c.at = Math.max(c.at, k.at);
    }
  const all = [...by.values()];
  // A table's newer snapshot of the name stands before its older one.
  for (const c of all) c.parts.sort((a, b) => open.indexOf(a.table) - open.indexOf(b.table) || b.kept.at - a.kept.at);
  return all.sort((a, b) => b.at - a.at || a.name.localeCompare(b.name));
}

/** Snapshots of the open tables that no checkpoint lists, by why. */
export function leftOut(open: readonly OpenTable[], kept: Readonly<Record<number, readonly Kept[] | undefined>>): { auto: number; unread: number } {
  const all = open.flatMap((t) => kept[t.tableId] ?? []);
  return { auto: all.filter((k) => k.auto && !k.problem).length, unread: all.filter((k) => !!k.problem).length };
}

const count = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** `3 tables · 2 clients`: the tables a checkpoint is of, and the clients they are in. */
export function checkpointSaid(c: Checkpoint): string {
  const tables = new Set(c.parts.map((p) => p.table.tableId)).size;
  const clients = new Set(c.parts.flatMap((p) => (p.table.client === null ? [] : [p.table.client]))).size;
  const files = c.parts.some((p) => p.table.client === null);
  return [count(tables, "table"), clients ? count(clients, "client") : null, files ? "files of their own" : null].filter(Boolean).join(" · ");
}

/** What was looked at for one part: what putting it back would change, or why that could not be read. */
export type Looked = { differs: SnapshotDiff[]; revision: number } | { error: string };

export type Decision = "reading" | "ready" | "same" | "locked" | "failed";
export const decisionOf = (p: Part, looked: Looked | undefined): Decision =>
  !looked ? "reading" : "error" in looked ? "failed" : looked.differs.length === 0 ? "same" : p.table.locked ? "locked" : "ready";

export const DECISION_WORD: Record<Decision, string> = { reading: "Reading…", ready: "Ready", same: "Same as now", locked: "Read-only", failed: "Not read" };

export type Filter = "all" | "ready" | "attention" | "same";
export const FILTERS: readonly { id: Filter; label: string }[] = [
  { id: "all", label: "All tables" },
  { id: "ready", label: "Ready" },
  { id: "attention", label: "Needs attention" },
  { id: "same", label: "Same as now" },
];
export const inFilter = (d: Decision, f: Filter): boolean => f === "all" || (f === "attention" ? d === "locked" || d === "failed" : d === f);

/** Ticks a part, or takes its tick away. A table takes one snapshot back at a time: a tick on one of its snapshots
 *  takes the tick off its others. */
export function tickOne(ticked: ReadonlySet<string>, parts: readonly Part[], id: string, on: boolean): Set<string> {
  const next = new Set(ticked);
  if (!on) return next.delete(id), next;
  const own = parts.find((p) => p.id === id);
  if (!own) return next;
  for (const p of parts) if (p.table.tableId === own.table.tableId) next.delete(p.id);
  return next.add(id);
}

/** "Tick the ready ones": of each table, its newest snapshot that would change something. */
export function readyTicks(parts: readonly Part[], decision: (p: Part) => Decision): Set<string> {
  const seen = new Set<number>();
  const out = new Set<string>();
  for (const p of parts) {
    if (decision(p) !== "ready" || seen.has(p.table.tableId)) continue;
    seen.add(p.table.tableId);
    out.add(p.id);
  }
  return out;
}

/** The ticks that still stand: of parts that are still listed and still ready. */
export const standing = (ticked: ReadonlySet<string>, parts: readonly Part[], decision: (p: Part) => Decision): Part[] => parts.filter((p) => ticked.has(p.id) && decision(p) === "ready");

/** What putting the ticked back does, before it is done. */
export function confirmSaid(n: number): string {
  return `${count(n, "table is", "tables are")} changed, each as one change of its table that one Undo takes back. Nothing is saved by it and nothing is written to a client. Each table as it is now is kept as a snapshot first.`;
}

/** What crash recovery holds of one table's steps since its last save, in MiB (table_journal.rs `MOST`). */
export const RECOVERY_MOST_MB = 64;
/** A put-back is a step as large as its table. `bytes`: the largest table ticked, since the limit is each table's own.
 *  Said before large ones: past what crash recovery holds, the table's
 *  later steps are not recovered after a crash until it is saved (the table says so itself then). Null: small. */
export function recoveryNote(bytes: number): string | null {
  if (bytes < (RECOVERY_MOST_MB << 20) / 4) return null;
  return `A large table is among them. Crash recovery holds ${RECOVERY_MOST_MB} MiB of a table's steps since its last save, and a put-back is a step as large as its table: after one or two, a table says that recovery holds its steps up to there only. Saving the table starts it again.`;
}

/** The tables ticked for a new checkpoint at first: the ones that hold unsaved changes. */
export const keptAtFirst = (open: readonly OpenTable[]): number[] => open.filter((t) => t.dirty).map((t) => t.tableId);

/** `2 unsaved changes` / `as saved`: what a snapshot of the table as it is now would hold. */
export const holdsSaid = (t: OpenTable): string => (!t.dirty ? "as saved" : t.unsaved ? count(t.unsaved, "unsaved change") : "unsaved changes");

/** What one call did for one table. */
export interface Outcome {
  title: string;
  /** Why it was not done; null: done. */
  error: string | null;
}
/** What keeping, putting back or removing said, over all its tables. `verb`: "kept", "put back", "removed". */
export function doneSaid(verb: string, name: string, outcomes: readonly Outcome[]): string {
  const bad = outcomes.filter((o) => o.error !== null);
  const good = outcomes.length - bad.length;
  if (!bad.length) return `${count(good, "table")} ${verb} ${verb === "kept" ? "as" : "from"} “${name}”.`;
  return `${good.toLocaleString("en-US")} of ${count(outcomes.length, "table")} ${verb}. Not ${verb}: ${bad.map((o) => `${o.title} (${o.error})`).join("; ")}`;
}

/** What the page says under its head while a checkpoint is shown. */
export function headSaid(c: Checkpoint, when: (ms: number) => string): string {
  return `Kept ${when(c.at)} · ${checkpointSaid(c)}`;
}
