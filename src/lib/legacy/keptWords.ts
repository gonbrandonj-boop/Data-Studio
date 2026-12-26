// What the studio says of steps kept on disk (mesh_doc_keep.rs, step_keep.rs, kept_names.rs, docs_close.rs): a file
// one studio left for the next, and the steps a closing studio would leave or discard. Words only: nothing here
// reads or changes a file.

/** How a kept file came to be left: by a studio that stopped, by one that was closed with these steps not in the
 *  change list, or set aside after a bring-back that could not take all of it. */
export type LeftHow = "stopped" | "closed" | "aside";

/** A file of kept steps a document was told of. `damage`: which record of it is not whole and where, in words; the
 *  steps before that record are the ones counted and brought back. `why`: why none can be brought back. */
export interface KeptSteps { file: string; at: number; studio: string; steps: number; done: number; fits: boolean; why: string | null; torn: boolean; how: LeftHow; damage: string | null }

/** A document with steps the change list lacks, as a closing studio is told of it. `unkept`: why its steps are on no
 *  disk now (the studio tried once more before answering), so that a close which "keeps" them would lose them. */
export interface UnsavedSteps { what: "model" | "picture" | "clip" | "scene"; title: string; steps: number; unkept?: string | null }

const some = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** A kept file in words: how it came to be left and when, how much it holds, what is wrong with it, and why it
 *  cannot be brought back when it cannot. */
export function keptLine(k: KeptSteps, now = new Date()): string {
  const at = new Date(k.at);
  const day = at.toDateString() === now.toDateString() ? "today" : `on ${at.toLocaleDateString()}`;
  const when = `${day} at ${at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
  const steps = `${some(k.steps, "step")}${k.done < k.steps ? `, ${k.done} in effect` : ""}`;
  // A file that was not read at all says only why.
  const lead = k.at === 0
    ? "A kept file of this file was not read."
    : k.how === "closed"
      ? `The studio was closed with ${steps} of this file that were not in the change list (begun ${when}).`
      : k.how === "aside"
        ? `A kept file of this file was set aside when not all of it could be brought back: ${steps} can be read (begun ${when}). It stays as it is until you discard it.`
        : `A studio that stopped left ${steps} of this file (begun ${when}).`;
  const damage = k.damage ? ` The file is not whole. ${k.damage}` : "";
  return `${lead}${damage}${k.why ? ` They cannot be brought back: ${k.why}.` : ""}`;
}

/** What a discard of the kept file `k` does, said before it is done. */
export function discardWords(k: KeptSteps): string {
  const more = k.damage || k.how === "aside" ? " What it holds after the record that is not whole is in no other place." : "";
  return `${keptLine(k)} Discarding removes this kept file for good.${more} The client and its change list stay as they are, and no other kept file is touched.`;
}

/** `docs` named, three at most. */
function named(docs: UnsavedSteps[]): string {
  const names = docs.slice(0, 3).map((d) => d.title.split(/[\\/]/).pop() ?? d.title);
  return `${names.join(", ")}${docs.length > names.length ? ` and ${docs.length - names.length} more` : ""}`;
}

/** What closing would do with the steps of `docs`, or null when no document has any that are saved nowhere: steps
 *  of models, pictures and clips that are in no change list, and changes of scenes that are in no project file. */
export function unsavedWords(docs: UnsavedSteps[]): string | null {
  if (!docs.length) return null;
  const [scenes, files] = [docs.filter((d) => d.what === "scene"), docs.filter((d) => d.what !== "scene")];
  const steps = docs.reduce((n, d) => n + d.steps, 0);
  const of = (list: UnsavedSteps[]) => list.reduce((n, d) => n + d.steps, 0);
  const said: string[] = [];
  if (files.length) said.push(`${some(of(files), "step")} of ${files.length === 1 ? "1 model, picture or clip" : `${files.length} models, pictures or clips`} (${named(files)}) ${of(files) === 1 ? "is" : "are"} not in a change list.`);
  if (scenes.length) said.push(`${some(of(scenes), "change")} of ${some(scenes.length, "scene")} (${named(scenes)}) ${of(scenes) === 1 ? "is" : "are"} in no project file.`);
  const [it, its] = steps === 1 ? ["it", "it"] : ["them", "them"];
  const offered = scenes.length === 0 ? `each file offers ${its} when it is opened again, and says that the studio was closed with ${its}` : files.length === 0 ? `Home offers ${its} when the studio is opened again, and says that the studio was closed with ${its}` : `a file offers its steps when it is opened again and Home offers a scene's, and each says that the studio was closed with them`;
  return `${said.join(" ")} "Discard and quit" removes ${it} for good. "Keep the steps and quit" leaves ${it} on disk: ${offered}.${notOnDisk(docs)}`;
}

/** Said after it when the steps of some document could not be written to disk: no button keeps those, and the
 *  question must not promise it. Empty when every document's steps are on disk. */
function notOnDisk(docs: UnsavedSteps[]): string {
  const off = docs.filter((d) => d.unkept);
  if (!off.length) return "";
  const n = off.reduce((sum, d) => sum + d.steps, 0);
  return ` But ${some(n, "step")} of ${named(off)} could not be written to disk (${off[0]!.unkept}): "Keep the steps and quit" loses ${n === 1 ? "it" : "them"} too. To keep ${n === 1 ? "it" : "them"}, cancel and ${off.every((d) => d.what === "scene") ? "save the scene" : off.some((d) => d.what === "scene") ? "save the scene or add the file to the change list" : "add the file to the change list"} first.`;
}

/** Said after both when there is other unsaved work beside the steps: what "Keep the steps and quit" does not keep. */
export const ONLY_STEPS_KEPT = '"Keep the steps and quit" keeps only those steps: the unsaved edits and work named first are lost with either button.';

/** The question before the window closes. `lost`: all unsaved work of the tables and editors (losses.ts). `beside`: that
 *  of it no button keeps, which is all but the steps. `steps`: what closing would do with the steps (unsavedWords).
 *  Steps can stay on disk, so with steps nothing but `beside` is said to be discarded. */
export function quitWords(lost: string | null, beside: string | null, steps: string | null): { title: string; text: string } {
  if (!steps) return { title: "Quit and discard your work?", text: lost ?? "" };
  return { title: "Quit with unsaved work?", text: beside ? `${beside} ${steps} ${ONLY_STEPS_KEPT}` : steps };
}

/** The question before the window closes when the studio could not say which documents hold steps (`why`). `lost`:
 *  what the tables and editors would lose, as far as the page knows it. */
export function unknownStepsWords(lost: string | null, why: string): { title: string; text: string } {
  const unknown = `The studio could not say whether a model, a picture, a clip or a scene holds steps that are in no file (${why}). Steps it kept on disk stay there and are offered when it starts next; steps it could not keep on disk go with the window.`;
  return { title: "Quit without knowing what is unsaved?", text: lost ? `${lost} ${unknown}` : unknown };
}

/** The turns of the question before the window closes. The studio is asked what is unsaved, which can take
 *  seconds, and the page stays usable meanwhile: so one asking runs at a time, and an asking that a Cancel came
 *  after gives no answer. Without this a second click on the close button, or a Cancel, left an answer on its way
 *  that closed the window. */
export function quitTurns(): { ask<T>(wait: () => Promise<T>): Promise<{ answer: T } | null>; cancel(): void } {
  let waiting = false;
  let turn = 0;
  return {
    /** What `wait` answers; null when another asking is waiting, or when a Cancel came while this one waited. */
    async ask(wait) {
      if (waiting) return null;
      waiting = true;
      const mine = ++turn;
      try {
        const answer = await wait();
        return mine === turn ? { answer } : null;
      } finally {
        waiting = false;
      }
    },
    cancel() {
      turn += 1;
    },
  };
}

/** What is said when discarded steps could not be removed: `failed` holds a line a file. */
export function notRemovedWords(failed: string[]): string {
  const shown = failed.slice(0, 3).join("; ");
  const more = failed.length > 3 ? `; and ${failed.length - 3} more` : "";
  return `${some(failed.length, "kept file")} could not be removed (${shown}${more}). ${failed.length === 1 ? "It stays" : "They stay"} on disk, and the next studio offers ${failed.length === 1 ? "its" : "their"} steps as ones a studio that stopped left. Nothing else was removed in ${failed.length === 1 ? "its" : "their"} place.`;
}
