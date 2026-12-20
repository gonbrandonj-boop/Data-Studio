// The history of a map's edits on its 3D page, as two lists: the client's map (historySteps.ts `historyOf`) and the
// server map (`tableHistory`, the table's own words for each step). In each the steps Undo would take back stand
// the newest first, and above the line "now" the ones Redo would make again. A click on a step asks the page for one
// Undo or Redo after another until the history stands there, and stops at the first that changes nothing; both lists
// wait meanwhile. The page gives the client's steps and its own Undo and Redo, which take both halves of a gesture
// of both. The steps of a save Undo can step back over stand under a line "saved". Read here: what the history
// memory holds of such saves (useHistoryHeld.ts), and the server map's steps at each of its revisions.

import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import { heldWords } from "./historyMemory";
import { HistoryMemorySetting } from "./HistoryMemorySetting";
import { historyOf, listHistory, tableHistory, walkNext, walkTo, type History, type HistoryOf, type StepsOf, type Walk } from "./historySteps";
import { STEPS_MOST, type OutlineSteps } from "./outline";
import { useHistoryHeld } from "./useHistoryHeld";

export interface HistoryPanelProps extends HistoryOf {
  /** One step back, and one made again: the page's own (MapPage's Undo and Redo buttons). Answered once the step is done or refused. */
  onUndo: () => Promise<unknown>;
  onRedo: () => Promise<unknown>;
  /** The page is in the middle of an edit (`cp.mv.busy`): no step is asked for meanwhile. */
  busy?: boolean;
  /** Where the tab keeps its edits of the client's map (`clientKey`): with it the panel reads what the studio's
   *  history memory holds of saves Undo can step back over (useHistoryHeld.ts), and says it. */
  tabKey?: string | null;
  /** The server map's table: with it, and its Undo and Redo, its own steps are listed and walked too. */
  tableId?: number;
  onServerUndo?: () => Promise<unknown>;
  onServerRedo?: () => Promise<unknown>;
  /** The list's folders and labels (useOutline): their steps, and their own Undo and Redo. */
  list?: { steps: OutlineSteps; onUndo: () => void; onRedo: () => void };
}

/** The most steps of the server map asked for: all a table keeps (session.rs `MAX_UNDO`). */
const SERVER_STEPS = 500;

interface ListProps {
  /** What the list is of, as its heading and its accessible name say it. */
  of: string;
  h: History;
  /** The row under the oldest step, and the line where a save stands. */
  before: string;
  saved: string;
  none: string;
  onUndo: () => Promise<unknown>;
  onRedo: () => Promise<unknown>;
  busy: boolean;
  /** A walk runs in the other list. */
  held: boolean;
  onWalk: (running: boolean) => void;
}

/** One list of steps, with its own walk. */
function Steps({ of, h, before, saved, none, onUndo, onRedo, busy, held, onWalk }: ListProps) {
  const rows = [...h.steps, { key: "before", words: before, undone: false, both: false, at: 0 }];
  // A step that was the newest of a save: the line "saved" is drawn above it.
  const savedAt = new Set(h.savedAt);
  // The walk under way, kept out of the state: a picture drawn from older state then never asks for a step twice.
  const walk = useRef<Walk | null>(null), asking = useRef(false);
  const [running, setRunning] = useState<"Undo" | "Redo" | null>(null);
  const [said, setSaid] = useState("");
  const [, setTurn] = useState(0);
  const end = (words: string) => {
    walk.current = null;
    setRunning(null);
    setSaid(words);
    onWalk(false);
  };
  // A list taken away in the middle of its walk (its steps could not be read again) lets the other lists go on:
  // they wait while a walk runs, and this one's would never be said to have ended.
  const walkOver = useRef(onWalk);
  walkOver.current = onWalk;
  useEffect(() => () => void (walk.current && walkOver.current(false)), []);

  // After every picture: the walk's next step, once the last is answered and the page is not in an edit.
  useEffect(() => {
    const w = walk.current;
    if (!w || asking.current || busy) return;
    const move = walkNext(w, h.done);
    if (move !== "step") return end(move === "there" ? "The map is at the step chosen." : `${w.verb} changed nothing, so it stopped here.`);
    walk.current = { ...w, from: h.done };
    asking.current = true;
    Promise.resolve()
      .then(w.verb === "Undo" ? onUndo : onRedo) // also one that throws at once is answered
      .catch((e: unknown) => end(`${w.verb} stopped: ${errorMessage(e)}`))
      .finally(() => {
        asking.current = false;
        setTurn((n) => n + 1);
      });
  });

  const go = (goal: number) => {
    const w = walk.current || busy || held ? null : walkTo(goal, h.done);
    if (!w) return;
    walk.current = w;
    setRunning(w.verb);
    setSaid("");
    onWalk(true);
  };
  const waiting = running !== null || busy || held, redos = h.steps.length - h.done;
  const count = (n: number, what: string) => `${n} step${n === 1 ? "" : "s"} ${what}`;
  const steps = h.done + Math.max(0, redos);

  return (
    <section aria-label={`History of ${of}`} aria-busy={running !== null} className="flex min-h-[8rem] min-w-[15rem] flex-1 basis-[15rem] flex-col border-b border-r border-line">
      <h3 className="bg-bg-1 px-2 py-1 text-2xs font-medium uppercase tracking-wide text-text-2">{of}</h3>
      {h.notes.length > 0 && (
        <div className="flex flex-col gap-1 border-b border-line px-2 py-1 text-2xs text-text-2">
          {h.notes.map((n) => <p key={n}>{n}</p>)}
        </div>
      )}
      <ol aria-label={`The steps of ${of}, the newest first`} className="min-h-0 flex-1 overflow-y-auto">
        {rows.map((s) => {
          const now = s.at === h.done;
          const over = "saved" in s && s.saved ? ", stepping back over a save" : "";
          const name = now ? `Now: ${s.words}` : s.undone ? `Redo up to: ${s.words}` : s.at ? `Undo back to: ${s.words}${over}` : `Undo every step, back to ${before.toLowerCase()}`;
          return (
            <li key={s.key} aria-current={now ? "step" : undefined}>
              {now && <p aria-hidden className="border-t border-gold px-2 pt-0.5 text-2xs text-gold">now</p>}
              {savedAt.has(s.at) && <p className="border-t border-line px-2 pt-0.5 text-2xs text-text-3">{saved}</p>}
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
      <p role="status" className="border-t border-line px-2 py-1 text-2xs text-text-2">
        {running ? `${running}: going to the step chosen…` : said || (steps ? `${count(h.done, "done")}, ${count(Math.max(0, redos), "to redo")}.` : none)}
      </p>
    </section>
  );
}

/** The server map's steps in words, read again whenever `at` (its revision and its saved state) changes. Null until read; `why` when it failed.
 *  `stale`: the table has moved on since they were read and the new reading is on its way, so a walk waits for it
 *  rather than take the old count for a step that changed nothing. */
function useTableSteps(tableId: number | undefined, at: string): { steps: StepsOf | null; why: string | null; stale: boolean } {
  const [got, setGot] = useState<{ steps: StepsOf | null; why: string | null; at: string | null }>({ steps: null, why: null, at: null });
  useEffect(() => {
    if (tableId === undefined) return;
    let live = true;
    api.tableSteps(tableId, SERVER_STEPS).then(
      (steps) => live && setGot({ steps, why: null, at }),
      (e: unknown) => live && setGot({ steps: null, why: errorMessage(e), at }),
    );
    return () => {
      live = false;
    };
  }, [tableId, at]);
  return { steps: got.steps, why: got.why, stale: got.at !== at };
}

export default function HistoryPanel({ onUndo, onRedo, busy = false, tabKey = null, tableId, onServerUndo, onServerRedo, list, ...held }: HistoryPanelProps) {
  const listed = tableId !== undefined && !!onServerUndo && !!onServerRedo;
  const h = historyOf({ ...held, serverListed: listed });
  const { held: memory, why: heldWhy } = useHistoryHeld(tabKey !== null, tabKey, held.draft);
  // Read again at each step of the table, and at each save: a save moves no step, only the line "saved".
  const server = useTableSteps(listed ? tableId : undefined, `${held.revision}:${held.server?.dirty}:${held.server?.unsaved}`);
  // The list a walk runs in: the other waits.
  const [walking, setWalking] = useState<"client" | "server" | "list" | null>(null);

  return (
    <section aria-label="History" className="flex min-h-0 flex-1 flex-col text-xs">
      <header className="flex flex-col gap-1 border-b border-line p-2 text-2xs text-text-2">
        <p>The steps of this map, the newest first. Click a step to go to it.</p>
        {memory && <p>{heldWords(memory)}</p>}
        {/* Its size is set here, beside what it holds; Settings has it too. */}
        {memory && <HistoryMemorySetting compact />}
        {heldWhy && <p role="alert" className="text-err">What the history memory holds could not be read: {heldWhy}</p>}
      </header>
      {/* Side by side where the panel is wide (docked at the bottom), one under the other where it is narrow. */}
      <div className="flex min-h-0 flex-1 flex-wrap overflow-y-auto">
      <Steps
        of="the client's map" h={h} before="Before these edits" saved="saved: the steps below are in the change list" none="No edits of the client's map."
        onUndo={onUndo} onRedo={onRedo} busy={busy} held={walking !== null && walking !== "client"} onWalk={(on) => setWalking(on ? "client" : null)}
      />
      {listed && server.steps && (
        <Steps
          of="the server map" h={tableHistory(server.steps)} before="Before these steps" saved="saved: the map as it was last saved" none="No steps of the server map."
          onUndo={onServerUndo} onRedo={onServerRedo} busy={busy || server.stale} held={walking !== null && walking !== "server"} onWalk={(on) => setWalking(on ? "server" : null)}
        />
      )}
      {listed && server.why && <p role="alert" className="border-t border-line p-2 text-2xs text-err">The server map's steps could not be read: {server.why}</p>}
      {list && (
        <Steps
          of="the list's folders and labels" h={listHistory(list.steps, STEPS_MOST)} before="Before these changes" saved="" none="No changes of the list's folders and labels."
          onUndo={async () => list.onUndo()} onRedo={async () => list.onRedo()} busy={busy} held={walking !== null && walking !== "list"} onWalk={(on) => setWalking(on ? "list" : null)}
        />
      )}
      </div>
    </section>
  );
}
