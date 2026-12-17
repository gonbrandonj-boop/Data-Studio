// The words of a client's file opened outside the studio, and of a changed copy's offer back. Pure:
// no React, no Tauri.
import type { OutsideOffer, OutsideWaiting } from "../../lib/legacy/outsideApi.ts";
import { formatBytes } from "../../lib/format.ts";

/** What is said once the copy is open. */
export const openedText = (name: string, file: string): string =>
  `${name} opens outside the studio from a copy: ${file}. Save it there, then come back to the studio: a changed copy is offered as a Replace in the change list. When the studio closes, the copy goes only if it holds what the studio wrote, or what was put back and is still staged; anything else saved in its folder stays.`;

/** A kept copy is in Windows' temporary folder, which Windows may empty. */
const tempWords = (which: string): string =>
  `Windows may empty its temporary folder (Disk Cleanup, Storage Sense): put ${which} back, or save it elsewhere.`;

/** The question a changed copy asks. */
export const offerQuestion = (o: OutsideOffer): { title: string; text: string; yes: string } => ({
  title: `Put the changed ${o.name} back?`,
  text: `Its copy opened outside the studio changed (${formatBytes(o.size)}): ${o.file}. Put back, it is one Replace of ${o.name} in the change list, which Undo takes back, and goes into the client when the client is saved. Cancel changes nothing: the copy stays where it is, also when the studio closes, and is asked about again the next time the studio starts. ${tempWords("it")}`,
  yes: "Put it back",
});

/** Whether a closed offer is asked again at the next focus: another question took its place (`open`, the question shown
 *  now), not the user's Cancel. */
export const askAgain = (open: unknown): boolean => open !== null;

/** What is said, once per page, of the changed copies whose client is not open. */
export const waitingText = (w: OutsideWaiting[]): string => {
  const one = w.length === 1;
  const list = w.map((x) => `${x.name} (${x.file}, from the client in ${x.client})`).join("; ");
  return `${one ? "A file" : `${w.length} files`} changed outside the studio ${one ? "waits" : "wait"} to be put back: ${list}. Open ${one ? "its client" : "the client each came from"}, then come back to the studio: ${one ? "it is" : "each is"} asked about then. ${tempWords(one ? "it" : "each")} Delete ${one ? "the copy" : "a copy"} there if you no longer want it.`;
};
