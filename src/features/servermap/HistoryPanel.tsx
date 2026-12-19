// The history of a map's edits on its 3D page: the steps Undo would take back, the newest first, and above the line
// "now" the ones Redo would make again (historySteps.ts). A click on a step asks the page for one Undo or Redo after
// another until the history stands there, and stops at the first that changes nothing; the list waits meanwhile. The
// page gives what it holds and its own Undo and Redo, which take both halves of a gesture of both: nothing is read here.

import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import { historyOf, walkNext, walkTo, type HistoryOf, type Walk } from "./historySteps";

export interface HistoryPanelProps extends HistoryOf {
  /** One step back, and one made again: the page's own (MapPage's Undo and Redo buttons). Answered once the step is done or refused. */
  onUndo: () => Promise<unknown>;
  onRedo: () => Promise<unknown>;
  /** The page is in the middle of an edit (`cp.mv.busy`): no step is asked for meanwhile. */
  busy?: boolean;
}

/** The step before the first: the client's map without the tab's edits. */
const BEFORE = { key: "before", words: "Before these edits", undone: false, both: false, at: 0 };

export default function HistoryPanel({ onUndo, onRedo, busy = false, ...held }: HistoryPanelProps) {
  const h = historyOf(held), rows = [...h.steps, BEFORE];
  // The walk under way, kept out of the state: a picture drawn from older state then never asks for a step twice.
  const walk = useRef<Walk | null>(null), asking = useRef(false);
  const [running, setRunning] = useState<"Undo" | "Redo" | null>(null);
  const [said, setSaid] = useState("");
  const [, setTurn] = useState(0);

  // After every picture: the walk's next step, once the last is answered and the page is not in an edit.
  useEffect(() => {
    const w = walk.current;
    if (!w || asking.current || busy) return;
    const move = walkNext(w, h.done);
    if (move !== "step") {
      walk.current = null;
      setRunning(null);
      setSaid(move === "there" ? "The map is at the step chosen." : `${w.verb} changed nothing, so it stopped here.`);
      return;
    }
    walk.current = { ...w, from: h.done };
    asking.current = true;
    Promise.resolve()
      .then(w.verb === "Undo" ? onUndo : onRedo) // also one that throws at once is answered
      .catch((e: unknown) => {
        walk.current = null;
        setRunning(null);
        setSaid(`${w.verb} stopped: ${errorMessage(e)}`);
      })
      .finally(() => {
        asking.current = false;
        setTurn((n) => n + 1);
      });
  });

  const go = (goal: number) => {
    const w = walk.current || busy ? null : walkTo(goal, h.done);
    if (!w) return;
    walk.current = w;
    setRunning(w.verb);
    setSaid("");
  };
  const waiting = running !== null || busy, redos = h.steps.length - h.done;
  const count = (n: number, what: string) => `${n} step${n === 1 ? "" : "s"} ${what}`;

  return (
    <section aria-label="History" aria-busy={running !== null} className="flex min-h-0 flex-1 flex-col text-xs">
      <header className="flex flex-col gap-1 border-b border-line p-2 text-2xs text-text-2">
        <p>The edits of the client's map, the newest first. Click a step to go to it.</p>
        {h.notes.map((n) => <p key={n}>{n}</p>)}
      </header>
      <ol aria-label="The steps of the client's map, the newest first" className="min-h-0 flex-1 overflow-y-auto">
        {rows.map((s) => {
          const now = s.at === h.done;
          const name = now ? `Now: ${s.words}` : s.undone ? `Redo up to: ${s.words}` : s.at ? `Undo back to: ${s.words}` : "Undo every step, back to before these edits";
          return (
            <li key={s.key} aria-current={now ? "step" : undefined}>
              {now && <p aria-hidden className="border-t border-gold px-2 pt-0.5 text-2xs text-gold">now</p>}
              <button
                // Not `disabled`: the step clicked keeps the focus while the walk runs.
                type="button" aria-disabled={waiting || now} aria-label={s.both ? `${name} (both halves)` : name} title={name} onClick={() => go(s.at)}
                className={cx("flex w-full items-center gap-2 px-2 py-1 text-left focus-visible:outline-offset-[-2px]", now ? "bg-gold/10 text-text-0" : s.undone ? "text-text-3" : "text-text-1", waiting ? !now && "cursor-default opacity-60" : !now && "hover:bg-bg-2")}
              >
                <span className="min-w-0 flex-1 truncate">{s.words}</span>
                {s.both && <span className="shrink-0 text-2xs text-text-3">both halves</span>}
              </button>
            </li>
          );
        })}
      </ol>
      <p role="status" className="border-t border-line p-2 text-2xs text-text-2">
        {running ? `${running}: going to the step chosen…` : said || (h.steps.length ? `${count(h.done, "done")}, ${count(redos, "to redo")}.` : "No edits of the client's map.")}
      </p>
    </section>
  );
}
