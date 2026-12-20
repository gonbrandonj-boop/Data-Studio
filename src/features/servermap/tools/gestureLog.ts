// The gestures of a server map's 3D page that wrote both halves: the table's step and the tab's client edits. One Undo
// on the map tab takes back both halves of the last one, and one Redo makes both again; anything done since (another
// edit of either half) ends the link, and Undo then steps one half as before. Gestures made one right after another
// stay linked as they are stepped: with the later one undone the earlier is the next step again, and with the earlier
// one redone the later is. Pure but for the log kept per table.

import { keepsRedo, madeAgain, type MapDraft, type MapOp } from "../../../lib/legacy/mapEditApi.ts";

/** One gesture: `revision`, the table's revision while the gesture is the next step of its stack; `ops`, its client
 *  edits from place `from` of the tab's list, joined as one step; `redos`, once undone, how many client steps Redo
 *  could make again then: an edit made and taken back since leaves another count, and comes first. `follows`: it was
 *  made right after the gesture before it in the log, with no edit of either half between the two. */
export interface Gesture { revision: number; from: number; ops: MapOp[]; about: string; redos?: number; follows?: boolean }
/** `saved`: the gestures of the tab's saves Undo can step back over, the oldest save first, each with how many edits
 *  the tab's list held at that save and the save's own step (mapEditApi.ts `SavedStep.step`; `savedOver`,
 *  `steppedBackOver`). */
export interface Log { done: Gesture[]; undone: Gesture[]; saved?: { done: Gesture[]; count: number; step: number }[] }

/** Gestures kept per table, the oldest dropped first. */
const MOST = 100;
const logs = new Map<number, Log>();

export function logOf(tableId: number): Log {
  let log = logs.get(tableId);
  if (!log) logs.set(tableId, (log = { done: [], undone: [] }));
  return log;
}

/** A new gesture: what was undone before it can no longer be redone. `before`: the table's revision before its step,
 *  by which it is known to follow the last gesture (the tab's list tells the same of the client's half). */
export function recorded(log: Log, g: Gesture, before?: number) {
  const last = log.done.at(-1);
  const follows = !!last && last.revision === before && last.from + last.ops.length === g.from;
  log.done.push(follows ? { ...g, follows } : g);
  if (log.done.length > MOST) log.done.shift();
  log.undone.length = 0;
}

/** The tab's `count` edits were saved and its list is empty again (mapEditApi.ts `afterSave`, with the same `step`).
 *  The gestures done were among those edits: they leave the log, so no later edit at the same place of the list is
 *  taken for one, and are kept with the save while Undo can step back over it (`step` a number). A save that was not
 *  kept (null) ends the saves before it too. The gestures undone are made again on the saved map: they begin `count`
 *  places earlier in the list. */
export function savedOver(log: Log, count: number, step: number | null | "same") {
  const done = log.done.splice(0);
  if (typeof step === "number" && count > 0) (log.saved ??= []).push({ done, count, step });
  else if (step === null) delete log.saved;
  log.undone = log.undone.map((g) => ({ ...g, from: g.from - count }));
}

/** Undo stepped back over the tab's save `step` (mapEditApi.ts `steppedBack`): that save's edits are the tab's list
 *  again, at their own places, and so are its gestures. Saves the log holds after that one are no longer the tab's
 *  (the studio let them go): they leave with it. */
export function steppedBackOver(log: Log, step: number) {
  const at = log.saved?.findLastIndex((s) => s.step === step) ?? -1;
  if (at < 0) return;
  const [last] = log.saved!.splice(at);
  if (!last) return;
  log.done = last.done;
  log.undone = log.undone.map((g) => ({ ...g, from: g.from + last.count }));
}

/** The gesture of both halves whose client half the tab's last save holds, when the table's next Undo would take
 *  its server half: the tab has no edit of its own since that save (`d`), the gesture was the save's last edit and
 *  the table is as the gesture left it. Undo then steps back over the save first, and takes the gesture whole. */
export function nextOverSave(log: Log, revision: number | undefined, d: MapDraft): Gesture | null {
  const s = log.saved?.at(-1), g = s?.done.at(-1);
  if (!s || !g || d.ops.length > 0 || d.past?.at(-1)?.step !== s.step) return null;
  return g.revision === revision && g.from + g.ops.length === s.count ? g : null;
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
  // Both halves are now as the gesture beside this one left them (or will find them): that one is the next step again.
  const beside = verb === "Undo" ? (g.follows ? log.done.at(-1) : undefined) : log.undone.at(-1);
  if (beside && (verb === "Undo" || beside.follows)) beside.revision = revision;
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
