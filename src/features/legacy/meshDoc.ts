// What an item mesh's document says in words, and what its panel does with a key: no React here, so it is tested alone.

import type { MeshDocView } from "../../lib/legacy/meshDocApi";
import { NO_RESHAPE, reshapeOf, type Reshape, type ReshapeTexts } from "./mlxRules.ts";

const count = (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n.toLocaleString("en-US")} ${many}`);

/** The one part of the file, and what names its vertices and triangles. */
export function partLine(v: MeshDocView): string {
  const frames = v.frames ? `, ${count(v.frames, "vertex frame that moves", "vertex frames that move")} with them` : "";
  const size = `One part: ${count(v.vertices, "vertex", "vertices")}, ${count(v.triangles, "triangle", "triangles")}`;
  const anew = "an edit that adds or takes away points or faces writes the file anew";
  // A character mesh is never turned or replaced whole: its points belong to bones.
  if (v.kind === "character") return `${size}, ${count(v.bones, "bone", "bones")}. Each is named by its place in the file: moving points changes none of them; ${anew}.`;
  return `${size}${frames}. Each is named by its place in the file: a turn, a move or a UV step changes none of them; ${anew}, and a mesh taken from a model file brings its own.`;
}

/** Where the steps are: only shown, in the change list, or unable to go there. */
export function stateLine(v: MeshDocView): string {
  if (v.stale && v.steps.length)
    return "The change list has another file here than the one these steps were made on, so they cannot be added to it. Save as still gives them as a new file; Start over reads the file as it is now.";
  if (!v.steps.length) return v.kind === "character" ? "No step yet. Edit its points and faces: each edit is a step here." : "No step yet. Type an edit to see it on the model, then make it a step.";
  const undone = v.steps.length - v.done;
  // Every step undone: the model is the file again, which the change list has unless a step was added to it before.
  if (!v.done) return `No step in effect (${count(undone, "is undone", "are undone")})${v.changed ? ": the client's change list still has the model with steps that are undone here." : "."}`;
  const made = count(v.done, "step", "steps");
  const back = undone ? ` (${count(undone, "more is undone", "more are undone")})` : "";
  return v.changed ? `${made} in effect${back}, not in the client's change list yet.` : `${made} in effect${back}: the client's change list has the model so.`;
}

/** The preview, said as what it is. */
export const previewLine = (v: MeshDocView): string | null => (v.preview ? `Shown and not made: ${v.preview}. A preview is never saved.` : null);

/** Every step with whether it is in effect, the newest last. */
export const history = (v: MeshDocView): { words: string; made: boolean }[] => v.steps.map((words, i) => ({ words, made: i < v.done }));

export const canUndo = (v: MeshDocView | null) => !!v && v.done > 0;
export const canRedo = (v: MeshDocView | null) => !!v && v.done < v.steps.length;

/** What a key does to the document: Ctrl+Z, and Ctrl+Y or Ctrl+Shift+Z. Never while a box is typed in: the box has
 *  its own undo. */
export function keyAct(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }, typing: boolean): "undo" | "redo" | null {
  if (typing || e.altKey || !(e.ctrlKey || e.metaKey)) return null;
  const key = e.key.toLowerCase();
  if (key === "z") return e.shiftKey ? "redo" : "undo";
  return key === "y" && !e.shiftKey ? "redo" : null;
}

/** What the boxes ask the document to show: an edit, nothing (every box as it changes nothing), or no answer while a
 *  box holds what is no number: the document then keeps what it shows. */
export function previewOf(t: ReshapeTexts): { edit: Reshape | null } | { why: string } {
  const typed = reshapeOf(t);
  if ("edit" in typed) return typed;
  return nothingTyped(t) ? { edit: null } : typed;
}

/** Every box holds the number that changes nothing, or none. */
export function nothingTyped(t: ReshapeTexts): boolean {
  const all = (texts: string[], nothing: number) => texts.every((x) => x.trim() === "" || Number(x.trim()) === nothing);
  return !t.flipU && !t.flipV && all(t.turned, 0) && all(t.moved, 0) && all(t.uvMoved, 0) && all(t.uvScaled, 1);
}

/** The files of a row's parts a document is made for: its item and character meshes, each once, in the row's order. */
export function editableFiles(parts: { mesh: string; reader: string }[]): string[] {
  const seen = new Set<string>();
  return parts.filter((p) => (p.reader === "item" || p.reader === "character") && !seen.has(p.mesh.toLowerCase()) && !!seen.add(p.mesh.toLowerCase())).map((p) => p.mesh);
}

/** The meshes of a row's view that are the file `path`: an assembled part is named by its file. */
export function meshesOf(names: string[], path: string): number[] {
  const wanted = path.toLowerCase();
  return names.flatMap((name, i) => (name.toLowerCase().endsWith(wanted) ? [i] : []));
}

/** The revision of each document as each open view last drew it, by `view:document`. */
const drawnAt = new Map<string, number>();
/** The most of them remembered: past it all are forgotten, and each view draws once more. */
const MOST_DRAWN = 2000;

/** Whether the view `view` draws the document `docId` anew at `revision`, which it is noted to have drawn then: true
 *  unless it drew that revision last. A view that never drew the document draws it once: what it was opened on may
 *  have been a step or a preview that is gone since. `kept`: where it is noted, the studio's own unless a test gives one. */
export function drawsAnew(view: number, docId: number, revision: number, kept: Map<string, number> = drawnAt): boolean {
  const key = `${view}:${docId}`;
  if (kept.get(key) === revision) return false;
  if (kept.size >= MOST_DRAWN) kept.clear();
  kept.set(key, revision);
  return true;
}

/** `run`, one at a time: asked while it runs, it runs once more when that is done, however often it was asked. So a
 *  view is never left on an earlier drawing by one that ended late. */
export function latestOnly(run: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let again = false;
  return () => {
    if (running) {
      again = true;
      return running;
    }
    const all = (async () => {
      try {
        do {
          again = false;
          await run();
        } while (again);
      } finally {
        running = null;
      }
    })();
    running = all;
    return all;
  };
}

/** Whether a key pressed on `target` is typed into a box: a text box has its own undo, a tick box or a slider none. */
export const TYPING = "input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=button]), textarea, [contenteditable]";

export { NO_RESHAPE };
