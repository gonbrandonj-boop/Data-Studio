// The History of a table: what its window says of a snapshot, of what putting it back would change, and of a name
// before it is sent. Pure: types only.
import type { Kept, SnapshotDiff } from "./api.ts";

/** The longest name, as the backend takes it (table_history.rs `NAME_MOST`). */
export const NAME_MOST = 80;

/** Why a name is not taken, or null. The backend refuses the same. */
export function nameProblem(name: string): string | null {
  const n = name.trim();
  if (!n) return "Give the snapshot a name";
  if ([...n].length > NAME_MOST) return `A name is at most ${NAME_MOST} characters`;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(n)) return "A name is one line of text";
  return null;
}

const rows = (n: number): string => `${n.toLocaleString("en-US")} row${n === 1 ? "" : "s"}`;

/** One list a snapshot holds otherwise: `items: 4,120 rows now, 4,118 in the snapshot`. */
export function diffSaid(d: SnapshotDiff): string {
  if (d.now === null || d.then === null) return `${d.field}: another value`;
  if (d.now === d.then) return `${d.field}: ${rows(d.now)}, with other values`;
  return `${d.field}: ${rows(d.now)} now, ${rows(d.then)} in the snapshot`;
}

/** What putting a snapshot back would do, before it is done. */
export function lookSaid(differs: readonly SnapshotDiff[]): string {
  if (!differs.length) return "The table holds exactly what this snapshot holds: there is nothing to put back.";
  const lists = differs.length === 1 ? "1 list" : `${differs.length} lists`;
  return `Putting it back changes ${lists} of the table, as one change. One Undo takes it back, nothing is saved by it, and the table as it is now is kept as a snapshot first.`;
}

/** A snapshot's line under its name: when, how large, and what the table held unsaved then. */
export function keptSaid(k: Kept, when: (ms: number) => string, size: (bytes: number) => string): string {
  if (k.problem) return `It does not read: ${k.problem}`;
  const unsaved = k.unsaved ? `, with ${k.unsaved.toLocaleString("en-US")} unsaved change${k.unsaved === 1 ? "" : "s"} at the time` : ", of the table as saved";
  return `${when(k.at)} · ${size(k.size)}${unsaved}`;
}

/** The user's snapshots first as they are listed (the newest first), then the studio's own. */
export function grouped(all: readonly Kept[]): { own: Kept[]; auto: Kept[] } {
  return { own: all.filter((k) => !k.auto), auto: all.filter((k) => k.auto) };
}
