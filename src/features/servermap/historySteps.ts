// The steps of a map's history as the 3D page holds them: the client's edits as gestures (an edit and those joined to
// it), and the gestures Undo took back, in the order Redo makes them again. A gesture that changed both halves
// (tools/gestureLog.ts) has its own words. The server table's own steps have no names and no count on the page's side
// (`TableState`, lib/api.ts: `canUndo`, `canRedo`, the next step's group and `unsaved` only), so what is known of them
// is said in a line and never listed. And a walk to a step, one Undo or Redo at a time. Pure.

import { formatCount } from "../../lib/format.ts";
import { opWords, type labelsOf, type MapDraft, type MapOp } from "../../lib/legacy/mapEditApi.ts";
import type { Log } from "./tools/gestureLog.ts";

/** What the page knows of the server table's own steps: a `TableState` fits. */
export interface ServerSteps {
  canUndo: boolean;
  canRedo: boolean;
  /** Undo steps since the last save. */
  unsaved?: number;
  undoGroup?: { name: string } | null;
  redoGroup?: { name: string } | null;
}

export interface HistoryOf {
  /** The tab's edits of the client's map (`cp.draft`); null: none are kept. */
  draft: MapDraft | null;
  /** The gestures of both halves (`logOf(tableId)`); without it none is named or stepped whole. */
  log?: Log;
  /** The server table's revision now (`tables[tableId].state.revision`): a gesture of both halves steps whole only at its own. */
  revision?: number;
  /** The server table's state (`tables[tableId].state`); absent: not known. */
  server?: ServerSteps | null;
  /** How the client's lists and columns are named (`labelsOf(view)`); by their keys without. */
  labels?: ReturnType<typeof labelsOf>;
}

export interface HistoryStep {
  key: string;
  words: string;
  /** Undo took it back: Redo makes it again. */
  undone: boolean;
  /** A gesture of both halves, by the gesture log. */
  both: boolean;
  /** How many steps are done once the history stands at this one: what a click on it asks for. */
  at: number;
}

/** `steps`: the newest first, those undone (the last Redo would make first) above those done. `done`: how many are done
 *  now. `notes`: what the list does not hold, in sentences. */
export interface History { steps: HistoryStep[]; done: number; notes: string[] }

/** Edits as they were asked, as gestureLog.ts:31 compares them: what a row held is filled in by a later reading. */
const asked = (ops: readonly MapOp[]) => JSON.stringify(ops, (key, value: unknown) => (key === "held" ? undefined : value));

const wordsOf = (ops: readonly MapOp[], labels: HistoryOf["labels"]) =>
  ops.length === 1 ? opWords(ops[0]!, labels) : `${opWords(ops[0]!, labels)}, and ${formatCount(ops.length - 1)} more with it`;

function serverNotes(server: ServerSteps | null | undefined): string[] {
  if (!server) return ["The server map's own steps are not listed: this page is not told of them."];
  const next = (g: { name: string } | null | undefined) => (g ? ` The next is “${g.name}”.` : "");
  const notes: string[] = [];
  if (server.canUndo) notes.push(`The server map has steps to undo${server.unsaved ? ` (${formatCount(server.unsaved)} since its last save)` : ""}. They have no names here, so they are not listed.${next(server.undoGroup)}`);
  if (server.canRedo) notes.push(`The server map has steps to redo, not listed either.${next(server.redoGroup)}`);
  return notes.length ? notes : ["The server map has no steps of its own to undo or redo."];
}

export function historyOf({ draft, log, revision, server, labels }: HistoryOf): History {
  const ops = draft?.ops ?? [], joined = new Set(draft?.joined ?? []), undone = draft?.undone ?? [];
  const notes = serverNotes(server);

  // Done: a gesture of both halves is its log's edits; any other is cut where Undo cuts (mapEditApi.ts:115).
  const done: HistoryStep[] = [];
  let top: Log["done"][number] | undefined;
  for (let from = 0; from < ops.length; ) {
    const start = from;
    const g = log?.done.findLast((x) => x.from === start && x.ops.length > 0 && asked(ops.slice(start, start + x.ops.length)) === asked(x.ops));
    let to = from + (g?.ops.length ?? 1);
    if (!g) while (to < ops.length && joined.has(to)) to++;
    done.push({ key: `done ${from}`, words: g?.about ?? wordsOf(ops.slice(from, to), labels), undone: false, both: !!g, at: done.length + 1 });
    top = g;
    from = to;
  }
  // gestureLog.ts:35 (`next`): Undo takes both halves only of the log's last gesture, at the table's revision.
  if (top && (top !== log?.done.at(-1) || top.revision !== revision)) notes.push("The newest step changed both halves, but the two are no longer in step: Undo takes back its client half only.");

  // Undone, in Redo's order (MapPage's: a gesture of both halves first when it is the next, gestureLog.ts:38; else the
  // client's last). After a gesture of both the table's revision is its own to say, so the ones behind it are taken as linked.
  const again: HistoryStep[] = [], redo = log?.undone ?? [];
  let length = ops.length, left = undone.length, behind = redo.length - 1, known = true;
  for (;;) {
    const g = redo[behind], at = done.length + again.length + 1;
    if (g && g.from === length && (g.redos ?? 0) === left && (!known || g.revision === revision)) {
      again.push({ key: `both ${behind}`, words: g.about, undone: true, both: true, at });
      length += g.ops.length;
      behind--;
      known = false;
    } else if (left > 0) {
      const mine = undone[--left]!;
      again.push({ key: `undone ${left}`, words: wordsOf(mine, labels), undone: true, both: false, at });
      length += mine.length;
    } else break;
  }
  return { steps: [...again.reverse(), ...done.reverse()], done: done.length, notes };
}

/** A walk to the step where `goal` steps are done, one Undo or Redo at a time. `from`: how many were done when the last
 *  step was asked for; null before the first. */
export interface Walk { goal: number; verb: "Undo" | "Redo"; from: number | null }

/** The walk from `done` steps to `goal`; null when the history stands there. */
export const walkTo = (goal: number, done: number): Walk | null => (goal === done ? null : { goal, verb: goal < done ? "Undo" : "Redo", from: null });

/** What a walk does with `done` steps done: "step", one more; "there"; "stuck", the last step asked for did not bring it
 *  nearer, so no other is asked. It only ever goes one way and never past its goal, so it ends. */
export function walkNext(w: Walk, done: number): "step" | "there" | "stuck" {
  const undo = w.verb === "Undo";
  if (undo ? done <= w.goal : done >= w.goal) return "there";
  if (w.from !== null && (undo ? done >= w.from : done <= w.from)) return "stuck";
  return "step";
}
