// The steps of a map's history as the 3D page holds them: the client's edits as gestures (an edit and those joined to
// it), and the gestures Undo took back, in the order Redo makes them again. A gesture that changed both halves
// (tools/gestureLog.ts) has its own words. The server table's own steps have no names and no count on the page's side
// (`TableState`, lib/api.ts: `canUndo`, `canRedo`, the next step's group and `unsaved` only), so what is known of them
// is said in a line and never listed. And a walk to a step, one Undo or Redo at a time. Pure.

import { formatCount } from "../../lib/format.ts";
import { opWords, type labelsOf, type MapDraft, type MapOp } from "../../lib/legacy/mapEditApi.ts";
import { next as nextGesture, type Log } from "./tools/gestureLog.ts";

/** What the page knows of the server table's own steps: a `TableState` fits. */
export interface ServerSteps {
  canUndo: boolean;
  canRedo: boolean;
  /** Undo steps since the last save. */
  unsaved?: number;
  /** Whether the table differs from its last save. */
  dirty?: boolean;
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
  /** The server map's steps are listed beside these (`tableHistory`): nothing is said of them here. */
  serverListed?: boolean;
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
  /** It is in a save of the tab's edits (`MapDraft.past`): Undo reaches it by stepping back over that save. */
  saved?: boolean;
}

/** `steps`: the newest first, those undone (the last Redo would make first) above those done, and under those the
 *  steps of the saves Undo can step back over. `done`: how many are done now, the saved ones counted. `savedAt`: how
 *  many steps were done at each of those saves, the oldest first. `notes`: what the list does not hold, in sentences. */
export interface History { steps: HistoryStep[]; done: number; savedAt: number[]; notes: string[] }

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

/** A table's own steps in words, as `table_steps` answers (lib/api.ts `TableSteps`). */
export interface StepsOf { undo: string[]; redo: string[]; undoCount: number; redoCount: number; most: number; savedAt: number | null }

/** How many gestures of both halves the page keeps to step whole (tools/gestureLog.ts `MOST`). */
export const MOST_GESTURES = 100;

/** The server map's own steps as a history, each with the words its table gives it: those Redo makes again above
 *  those done, the newest first. The line "saved" stands where the last save was. What is not listed, and where Undo
 *  stops, is said in `notes`. */
export function tableHistory(t: StepsOf): History {
  const again: HistoryStep[] = t.redo.map((words, i) => ({ key: `redo ${t.redoCount - i}`, words, undone: true, both: false, at: t.undoCount + i + 1 }));
  const done: HistoryStep[] = t.undo.map((words, i) => ({ key: `undo ${t.undoCount - i}`, words, undone: false, both: false, at: t.undoCount - i }));
  const notes: string[] = [];
  const older = t.undoCount - t.undo.length, later = t.redoCount - t.redo.length;
  if (older > 0) notes.push(`${formatCount(older)} older step${older === 1 ? " is" : "s are"} not listed; “Before these steps” still takes every one back.`);
  if (later > 0) notes.push(`${formatCount(later)} more step${later === 1 ? "" : "s"} to redo ${later === 1 ? "is" : "are"} not listed.`);
  notes.push(`The server map keeps its last ${formatCount(t.most)} steps: past that the oldest is let go, and Undo stops there.${t.undoCount >= t.most ? " It holds that many now." : ""}`);
  if (t.savedAt === null && t.undoCount + t.redoCount > 0) notes.push("No step here leads back to the map as it was last saved.");
  return { steps: [...again.reverse(), ...done], done: t.undoCount, savedAt: t.savedAt === null ? [] : [t.savedAt], notes };
}

/** The steps of the list's folders and labels (outline.ts `OutlineSteps`: `undo` the oldest first, `redo` the next
 *  last) as a history. `most`: how many the page keeps. */
export function listHistory(s: { undo: readonly { about: string }[]; redo: readonly { about: string }[] }, most: number): History {
  const again: HistoryStep[] = s.redo.map((x, j) => ({ key: `redo ${j}`, words: x.about, undone: true, both: false, at: s.undo.length + (s.redo.length - j) }));
  const done: HistoryStep[] = s.undo.map((x, k) => ({ key: `undo ${k}`, words: x.about, undone: false, both: false, at: k + 1 }));
  const notes = [`Kept in the studio's own folder for the map at each change, never in the game's files: there is nothing to save. The last ${formatCount(most)} steps made since the map was shown are kept; Undo stops there.`];
  return { steps: [...again, ...done.reverse()], done: s.undo.length, savedAt: [], notes };
}

export function historyOf({ draft, log, revision, server, labels, serverListed }: HistoryOf): History {
  const ops = draft?.ops ?? [], joined = new Set(draft?.joined ?? []), undone = draft?.undone ?? [];
  const notes = serverListed ? [] : serverNotes(server);

  // The saves Undo can step back over, the oldest first: each one's edits cut into gestures where Undo will cut them
  // once they are the tab's own again. A gesture of both halves is not told from the others there: the log's places
  // are those of the tab's list now.
  const done: HistoryStep[] = [], savedAt: number[] = [];
  (draft?.past ?? []).forEach((save, n) => {
    const with_ = new Set(save.joined ?? []);
    for (let from = 0; from < save.ops.length; ) {
      let to = from + 1;
      while (to < save.ops.length && with_.has(to)) to++;
      done.push({ key: `saved ${n} ${from}`, words: wordsOf(save.ops.slice(from, to), labels), undone: false, both: false, at: done.length + 1, saved: true });
      from = to;
    }
    savedAt.push(done.length);
  });

  // Done: a gesture of both halves is its log's edits; any other is cut where Undo cuts (mapEditApi.ts:115).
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
  if (savedAt.length) notes.push("Steps under a “saved” line are in a save: Undo steps back over that save first (the change list holds the map as it was before it, and its edits are in this tab again, not saved).");
  // The caps, in words: the tab's own edits have none; a gesture of both halves is stepped whole while the page keeps it.
  if ((log?.done.length ?? 0) + (log?.undone.length ?? 0) >= MOST_GESTURES) notes.push(`Of the gestures that changed both halves the last ${formatCount(MOST_GESTURES)} are stepped whole; an older one steps each half alone.`);
  return { steps: [...again.reverse(), ...done.reverse()], done: done.length, savedAt, notes };
}

/** What the next Undo of the client's map takes back and the next Redo makes again, in the steps' own words (those
 *  the History panel lists); absent when there is none. `overSave`: that Undo steps back over a save first.
 *  `bothUndo`, `bothRedo`: the step is a gesture of both halves, taken whole whichever half is stepped. Worked
 *  out from the ends of the tab's lists alone: the page asks at every picture, for its buttons' titles. */
export function nextWords({ draft, log, revision, labels }: HistoryOf): { undo?: string; redo?: string; overSave: boolean; bothUndo?: true; bothRedo?: true } {
  const d = draft ?? { base: null, seen: null, ops: [], list: null };
  /** The last gesture of `ops`: the edit Undo drops, with those joined to it (mapEditApi.ts `undoStep`). */
  const last = (ops: readonly MapOp[], joined: readonly number[] | undefined) => {
    const with_ = new Set(joined ?? []);
    let from = ops.length - 1;
    while (from > 0 && with_.has(from)) from--;
    return wordsOf(ops.slice(from), labels);
  };
  const save = d.ops.length ? undefined : d.past?.at(-1);
  // A gesture of both halves is one step whichever half the page steps: its own words name it.
  const whole = { undo: (d.ops.length && log && nextGesture(log, "Undo", revision, d)?.about) || undefined, redo: (log && nextGesture(log, "Redo", revision, d)?.about) || undefined };
  const undo = d.ops.length ? whole.undo || last(d.ops, d.joined) : save?.ops.length ? last(save.ops, save.joined) : undefined;
  const again = d.undone?.at(-1);
  const redo = whole.redo || (again?.length ? wordsOf(again, labels) : undefined);
  return { ...(undo ? { undo } : {}), ...(redo ? { redo } : {}), overSave: !!save && !!undo, ...(whole.undo ? { bothUndo: true } : {}), ...(whole.redo ? { bothRedo: true } : {}) };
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
