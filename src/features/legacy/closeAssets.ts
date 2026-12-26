// What the window asks about the steps of models, pictures and clips before it closes (docs_close.rs). The page
// keeps no list of them: the backend says which documents have steps the change list lacks. What the page notes
// here is only whether any document ever said it had some, so that a studio with none closes without a question.

import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { errorMessage } from "../../lib/api";
import { meshDocApi } from "../../lib/legacy/meshDocApi";
import { clipDocApi } from "../../lib/legacy/clipDocApi";
import { paintDocApi } from "../../lib/legacy/paintDocApi";
import { notRemovedWords, quitTurns, quitWords, unknownStepsWords, unsavedWords, type UnsavedSteps } from "../../lib/legacy/keptWords";
import { useApp } from "../../stores/app";

const withSteps = new Set<string>();

/** Notes every document that says its steps are not what the change list holds. */
export function watchSteps(): Promise<UnlistenFn>[] {
  const noted = (kind: string) => (e: { docId: number; changed: boolean }) => {
    if (e.changed) withSteps.add(`${kind}:${e.docId}`);
    else withSteps.delete(`${kind}:${e.docId}`);
  };
  return [meshDocApi.onChanged(noted("model")), clipDocApi.onChanged(noted("clip")), paintDocApi.onChanged(noted("picture"))];
}

/** Notes whether a scene holds what no project file does (`key`: its own name among the documents). */
export function noteSteps(key: string, changed: boolean): void {
  if (changed) withSteps.add(key);
  else withSteps.delete(key);
}

/** Whether a document may hold steps the change list lacks. A document that closed is still counted: the backend
 *  is asked before anything is said. */
export const mayHoldSteps = () => withSteps.size > 0;

const unsaved = () => invoke<UnsavedSteps[]>("asset_docs_unsaved");
/** How long the studio is given to say which documents hold steps before the window asks without knowing. */
const ANSWER_MS = 10_000;
const discardUnsaved = () => invoke<string[]>("asset_docs_discard_unsaved");

/** Removes the steps that are being discarded, then quits; what could not be removed is said first. */
async function discardThenQuit(quit: () => void): Promise<void> {
  const failed = await discardUnsaved().catch((e: unknown) => [errorMessage(e)]);
  if (!failed.length) return quit();
  useApp.getState().askConfirm({ title: "Some kept steps could not be removed", text: notRemovedWords(failed), yes: "Quit anyway", onYes: quit, onNo: cancelQuit });
}

/** What closing the window would lose as the page knows it. `lost`: what the tables and editors would lose
 *  (losses.ts), or null. `beside`: the same without the steps, which can stay on disk. */
export interface QuitLosses {
  lost: string | null;
  beside: string | null;
}

const turns = quitTurns();

/** A Cancel in any question about closing the window: an asking still on its way closes nothing. */
export const cancelQuit = (): void => turns.cancel();

/** The documents that said they hold steps, as one text: two are equal when none began or stopped holding some. */
const holders = () => [...withSteps].sort().join("|");

/** The question before the window closes. `losses`: what the page would lose, read when the studio has answered
 *  and not before, or null when something is being changed just then, and then the window is asked `again`. With
 *  nothing to lose the window closes at once. Cancelled, nothing was changed. */
export async function askToQuit(losses: () => QuitLosses | null, quit: () => void, again: () => void): Promise<void> {
  // A backend that fails or does not answer must not keep the window open for good, and is not taken to have
  // said "none" either: the window asks, saying that it does not know.
  const late = new Promise<string>((said) => setTimeout(() => said(`no answer in ${ANSWER_MS / 1000} seconds`), ANSWER_MS));
  const before = holders();
  const said = await turns.ask(() => Promise.race([unsaved().catch((e: unknown) => errorMessage(e)), late]));
  // Another asking is on its way, or a Cancel came while this one waited: this one closes nothing.
  if (!said) return;
  // The page stayed usable while the studio was asked: what would be lost is what it holds now.
  const now = losses();
  // A document that began to hold steps meanwhile is not in the answer, and "Discard and quit" removes the steps
  // of every document: the studio is asked again, so that what is discarded is what the question named.
  if (!now || holders() !== before) return again();
  const { lost, beside } = now;
  const docs = said.answer;
  if (typeof docs === "string") return void useApp.getState().askConfirm({ ...unknownStepsWords(lost, docs), yes: "Quit anyway", onYes: quit, onNo: cancelQuit });
  const steps = unsavedWords(docs);
  if (!lost && !steps) return quit();
  useApp.getState().askConfirm({
    ...quitWords(lost, beside, steps),
    yes: "Discard and quit",
    onYes: () => void (steps ? discardThenQuit(quit) : quit()),
    also: steps ? { label: "Keep the steps and quit", onClick: quit } : undefined,
    onNo: cancelQuit,
  });
}
