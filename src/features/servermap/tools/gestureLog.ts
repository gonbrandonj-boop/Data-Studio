// The gestures of a server map's 3D page that wrote both halves: the table's step and the tab's client edits. One Undo
// on the map tab takes back both halves of the last one, and one Redo makes both again; anything done since (another
// edit of either half) ends the link, and Undo then steps one half as before. Pure but for the log kept per table.

import { keepsRedo, madeAgain, type MapDraft, type MapOp } from "../../../lib/legacy/mapEditApi.ts";

/** One gesture: `revision`, the table's revision while the gesture is the next step of its stack; `ops`, its client
 *  edits from place `from` of the tab's list, joined as one step; `redos`, once undone, how many client steps Redo
 *  could make again then: an edit made and taken back since leaves another count, and comes first. */
export interface Gesture { revision: number; from: number; ops: MapOp[]; about: string; redos?: number }
export interface Log { done: Gesture[]; undone: Gesture[] }

/** Gestures kept per table, the oldest dropped first. */
const MOST = 100;
const logs = new Map<number, Log>();

export function logOf(tableId: number): Log {
  let log = logs.get(tableId);
  if (!log) logs.set(tableId, (log = { done: [], undone: [] }));
  return log;
}

/** A new gesture: what was undone before it can no longer be redone. */
export function recorded(log: Log, g: Gesture) {
  log.done.push(g);
  if (log.done.length > MOST) log.done.shift();
  log.undone.length = 0;
}

/** Edits as they were asked: a gesture is recorded before the file's first reading fills in what each row held. */
const asked = (ops: readonly MapOp[]) => JSON.stringify(ops, (key, value: unknown) => (key === "held" ? undefined : value));
const endsWith = (d: MapDraft, g: Gesture) => d.ops.length === g.from + g.ops.length && asked(d.ops.slice(g.from)) === asked(g.ops);

/** The gesture the next Undo (or Redo) takes whole: the last one, when the table and the tab's list are as it left them. */
export function next(log: Log, verb: "Undo" | "Redo", revision: number | undefined, d: MapDraft): Gesture | null {
  const g = (verb === "Undo" ? log.done : log.undone).at(-1);
  if (!g || g.revision !== revision) return null;
  return (verb === "Undo" ? endsWith(d, g) : d.ops.length === g.from && (d.undone?.length ?? 0) === (g.redos ?? 0)) ? g : null;
}

/** `g` moved to the other stack, at the table's revision after its step; `redos`: the tab's own Redo steps then. */
export function stepped(log: Log, verb: "Undo" | "Redo", g: Gesture, revision: number, redos = 0) {
  const [from, to] = verb === "Undo" ? [log.done, log.undone] : [log.undone, log.done];
  const at = from.lastIndexOf(g);
  if (at >= 0) from.splice(at, 1);
  to.push({ ...g, revision, redos });
}

/** The tab's list without `g`'s client edits. Throws when they are not its last ones. `redo`: what Redo could make
 *  again before the gesture, put back with it when a refused gesture is taken back (it changed nothing). */
export function withoutGesture(d: MapDraft, g: Pick<Gesture, "from" | "ops">, redo?: MapOp[][]): MapDraft {
  if (!endsWith(d, { ...g, revision: 0, about: "" })) throw new Error("The client's map was edited since: its last edit is not this one");
  const ops = d.ops.slice(0, g.from), joined = (d.joined ?? []).filter((i) => i < g.from);
  const { joined: _, ...rest } = keepsRedo(redo?.length ? { ...d, undone: redo } : d);
  return joined.length ? { ...rest, ops, joined } : { ...rest, ops };
}

/** The tab's list with `g`'s client edits again, as one step. Throws when the list is not as Undo left it. */
export function withGesture(d: MapDraft, g: Pick<Gesture, "from" | "ops">): MapDraft {
  if (d.ops.length !== g.from) throw new Error("The client's map was edited since: this edit cannot be made again");
  const more = g.ops.slice(1).map((_, i) => g.from + 1 + i);
  const joined = [...(d.joined ?? []), ...more];
  return madeAgain({ ...keepsRedo(d), ops: [...d.ops, ...g.ops], ...(joined.length ? { joined } : {}) });
}
