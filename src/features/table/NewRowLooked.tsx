// What "Create new" says of the row before it is made (commands/new_row_check.rs, newRowCheck.ts).
import { checkWords, STALE, type Looked } from "./newRowCheck.ts";

/** `looked`: the answer, or null while the form cannot be sent. The region stays in the page so that what it comes to
 *  say is read out; only its first line is, the rest is there to read. An answer of the form as it was is dimmed and
 *  said to be so. `box`: the row is a random box of the form. */
export function NewRowLooked({ looked, box }: { looked: Looked | null; box: boolean }) {
  const words = looked?.check ? checkWords(looked.check, box) : null;
  const first = !looked ? "" : looked.why ? `Create would refuse this row, or it could not be looked at first: ${looked.why}` : words ? words.summary : "Looking at what it would be…";
  const old = looked !== null && looked.stale && (words !== null || looked.why !== null);
  return (
    <div role="group" aria-label="What the new row would be" className={looked ? "flex flex-col gap-1 rounded-sm border border-line bg-bg-1 p-2 text-2xs" : "sr-only"}>
      <div className={`flex flex-col gap-1 ${old ? "opacity-60" : ""}`}>
        <p role="status" className={words && !words.clean ? "text-warn" : "text-text-1"}>{first}</p>
        {words && words.found.length > 0 && (
          <ul className="list-disc pl-4 text-text-1">
            {words.found.map((line, i) => <li key={`${i} ${line}`} className="break-words">{line}</li>)}
          </ul>
        )}
        {words?.named && <p className="text-text-1">{words.named}</p>}
        {words?.notLooked.map((line, i) => <p key={`${i} ${line}`} className="break-words text-text-2">Not looked at: {line}</p>)}
      </div>
      {old && <p className="text-text-2">{STALE}</p>}
    </div>
  );
}
