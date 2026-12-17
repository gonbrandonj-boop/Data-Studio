// An old client's file opened in Windows' own program or with Open with, from a copy in the
// studio's temporary folder; when the window has the focus again, each changed copy is offered back, one question at a
// time. A changed copy left from before (a reload, a restart) is asked about at the page's first look. Imported by the
// client's view, and at start through a dynamic import, so the startup chunk does not carry it.
import { errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { outsideApi, type OutsideHow, type OutsideOffer } from "../../lib/legacy/outsideApi";
import { FORMS, useApp } from "../../stores/app";
import { valueBeingEdited } from "../table/autoSave";
import { askAgain, offerQuestion, openedText, waitingText } from "./outside";

let watching = false;
/** The page's first look is still to come: it asks again about every changed copy, and names those that wait. */
let fresh = true;
let asking = false;

/** Looks for changed copies now and whenever the window has the focus again; once per page. */
export function watchOutside(): void {
  if (watching) return;
  watching = true;
  window.addEventListener("focus", () => void offerBack());
  void offerBack();
}

/** Opens entry `entry` (named `name`) of the client open as `archiveId`, whose view shows the index `seen`, outside the
 *  studio from a new copy; from then on a changed copy is offered back when the window has the focus again. */
export async function openOutside(archiveId: number, seen: string, entry: number, name: string, how: OutsideHow): Promise<void> {
  const { toast } = useApp.getState();
  try {
    const file = await outsideApi.open(archiveId, seen, entry, how);
    toast("info", openedText(name, file), "message");
    watchOutside();
  } catch (e) {
    toast("error", `${name} was not opened: ${errorMessage(e)}`, "message");
  }
}

/** Asks about each changed copy in turn. While a value is typed, or a form or a question is open, the offers wait for the
 *  next focus. */
async function offerBack(): Promise<void> {
  if (asking || valueBeingEdited(useApp.getState().pending) || document.querySelector(FORMS)) return;
  asking = true;
  try {
    const { offers, waiting } = await outsideApi.offers(fresh);
    if (fresh && waiting.length) useApp.getState().toast("warn", waitingText(waiting), "message");
    fresh = false;
    for (const [i, offer] of offers.entries()) {
      // A put-back may ask its own question (Show the new …?): that one is answered first.
      if ((await ask(offer)) && !askAgain(useApp.getState().confirm)) continue;
      // Another question took its place, or waits: the rest are asked at the next focus too.
      for (const rest of offers.slice(i + 1)) await outsideApi.decline(rest.n, rest.sha256, true);
      break;
    }
  } catch (e) {
    useApp.getState().toast("error", `The copies opened outside the studio could not be looked at: ${errorMessage(e)}`, "message");
  } finally {
    asking = false;
  }
}

/** One offer's question, answered; false when another question took its place. */
function ask(offer: OutsideOffer): Promise<boolean> {
  const { askConfirm, toast } = useApp.getState();
  const failed = (what: string) => (e: unknown) => toast("error", `${offer.name} ${what}: ${errorMessage(e)}`, "message");
  return new Promise((done) =>
    askConfirm({
      ...offerQuestion(offer),
      onYes: () =>
        void outsideApi
          .take(offer.n, offer.sha256)
          .then(keepChanges, failed("was not put back"))
          .finally(() => done(true)),
      onNo: () => {
        const again = askAgain(useApp.getState().confirm);
        void outsideApi
          .decline(offer.n, offer.sha256, again)
          .catch(failed("was not answered"))
          .finally(() => done(!again));
      },
    }),
  );
}
