// "Clone" in Quick edit, for an item: the places that hold the original and can hold the copy too, each to be ticked
// (cloneLinks.ts). A ticked place says where in it the copy goes, or why it cannot, before anything is made.
import type { Follow } from "./cloneLinks";
import type { FollowLine } from "./cloneLinksRead";
import { tableName } from "./usedRules";

export default function CloneFollow({ places, chosen, lines, others, unread, problem, reading, onChoose }: {
  places: Follow[] | null;
  chosen: ReadonlySet<number>;
  lines: Record<number, FollowLine>;
  /** A line for the places that are not followed from here. */
  others: string | null;
  /** The tables that could not be read. */
  unread: string | null;
  problem: string | null;
  reading: boolean;
  onChoose: (at: number, on: boolean) => void;
}) {
  return (
    <fieldset className="flex flex-col gap-1">
      <legend className="text-text-1">Also put the copy where the original is</legend>
      {!places && !problem && <p className="text-text-2">Reading where the original is used…</p>}
      {places?.length === 0 && <p className="text-text-2">No merchant sells the original, no quest gives it and no cash shop product holds it.</p>}
      <div className="flex max-h-44 flex-col gap-1 overflow-y-auto">
        {places?.map((f) => {
          const line = chosen.has(f.at) ? lines[f.at] : undefined;
          const said = `clone-follow-${f.at}`;
          return (
            <div key={f.at}>
              <label className="flex items-start gap-1.5">
                <input type="checkbox" className="mt-0.5" checked={chosen.has(f.at)} aria-describedby={chosen.has(f.at) ? said : undefined} onChange={(e) => onChoose(f.at, e.target.checked)} />
                <span className="min-w-0 flex-1">
                  <span className="text-text-0">{f.words}</span> <span className="text-text-2">· {tableName(f.table.title)}</span>
                </span>
              </label>
              <p id={said} className="pl-5">
                {line && ("text" in line ? <span className="text-text-1">The copy goes {line.text}.</span> : <span role="alert" className="break-words text-err">{line.why}</span>)}
                {chosen.has(f.at) && !line && reading && <span className="text-text-2">Reading its slots…</span>}
              </p>
            </div>
          );
        })}
      </div>
      {others && <p className="text-text-2">{others}</p>}
      {unread && <p className="break-words text-warn">{unread}</p>}
      {problem && <p role="alert" className="break-words text-err">{problem}</p>}
    </fieldset>
  );
}
