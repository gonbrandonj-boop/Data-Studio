// One drag out of the window, from the press to its end. The files are written first: when they are ready while the
// button is still down the drag starts by itself, else they wait as "Drag these files". No React, no Tauri.
import { create } from "zustand";
import type { JobFinished } from "../../lib/api.ts";
import type { Prepare, Preparing } from "../../lib/dragOut.ts";
import { followPointer } from "../table/pointerDrag.ts";

export type Ended = "dropped" | "notTaken" | "cancelled" | "notHeld";

export type Shown =
  /** `slow`: it takes long enough to be told. */
  | { at: "preparing"; slow: boolean; run: Preparing | null }
  /** `words`: what went wrong with some of the files. */
  | { at: "ready"; run: Preparing; words: string | null }
  | { at: "dragging"; run: Preparing; words: string | null };

interface Doors {
  finished: (jobId: number) => Promise<JobFinished>;
  start: (run: number) => Promise<Ended>;
  copy: (run: number) => Promise<void>;
  forget: (run: number) => Promise<void>;
  tell: (tone: "ok" | "warn" | "error", text: string) => void;
  words: (e: unknown) => string;
}

type Press = { pointerId: number; clientX: number; clientY: number };

/** Files ready sooner than this are not announced. */
const SLOW_MS = 300;
/** A pointer this far from the press drags; less is a click. */
const far = (dx: number, dy: number) => Math.hypot(dx, dy) >= 6;

export function dragsOut(doors: Doors) {
  const shown = create<Shown | null>(() => null);
  const show = (s: Shown | null) => shown.setState(s, true);
  /** Counts what was begun: an answer to anything but the last is not heard. */
  let turn = 0;
  let unfollow: (() => void) | undefined;
  const fail = (e: unknown) => doors.tell("error", doors.words(e));
  const forget = (run: Preparing) => void doors.forget(run.run).catch(fail);

  /** Gives up what is being written or waits; a drag under way ends by itself. */
  const close = () => {
    const now = shown.getState();
    if (!now || now.at === "dragging") return;
    turn++;
    show(null);
    if (now.run) forget(now.run);
  };

  const prepare = async (take: Prepare): Promise<{ run: Preparing; words: string | null } | null> => {
    const mine = ++turn;
    show({ at: "preparing", slow: false, run: null });
    const slow = setTimeout(() => mine === turn && tellSlow(), SLOW_MS);
    try {
      const run = await take();
      if (mine !== turn) return (forget(run), null);
      const now = shown.getState();
      show({ at: "preparing", slow: now?.at === "preparing" && now.slow, run });
      const f = await doors.finished(run.jobId);
      if (mine !== turn) return null;
      if (f.extracted) return { run, words: f.ok ? null : f.message };
      show(null);
      if (!f.cancelled) doors.tell("error", f.message);
    } catch (e) {
      if (mine === turn) (show(null), fail(e));
    } finally {
      clearTimeout(slow);
    }
    return null;
  };
  const tellSlow = () => {
    const now = shown.getState();
    if (now?.at === "preparing") show({ ...now, slow: true });
  };

  /** `waits`: they were waiting as "Drag these files", and do again unless they were dropped. */
  const drag = async (run: Preparing, words: string | null, waits: boolean) => {
    show({ at: "dragging", run, words });
    try {
      const ended = await doors.start(run.run);
      if (ended === "notHeld" || (waits && ended !== "dropped")) return show({ at: "ready", run, words });
      show(null);
      if (ended === "cancelled") forget(run);
    } catch (e) {
      show(null);
      fail(e);
    }
  };

  /** A press on a row: moving from there drags what `take` gives. */
  const press = (at: Press, take: () => Prepare) => {
    unfollow?.();
    if (shown.getState()?.at === "dragging") return;
    let held = true;
    let dropped = false;
    let mine: number | null = null;
    const go = async () => {
      const ready = prepare(take());
      mine = turn;
      const got = await ready;
      if (!got) return;
      if (!held || got.words) return show({ at: "ready", ...got });
      unfollow?.();
      await drag(got.run, null, false);
    };
    unfollow = followPointer(at, {
      far,
      move: () => void (mine === null && go()),
      drop: () => {
        dropped = true;
        tellSlow();
      },
      end: () => {
        held = false;
        // Escape, or the window lost the pointer: `drop` would have come by now.
        queueMicrotask(() => !dropped && mine === turn && shown.getState()?.at === "preparing" && close());
      },
    });
  };

  /** A press on "Drag these files". */
  const grab = (at: Press) => {
    unfollow?.();
    unfollow = followPointer(at, {
      far,
      move: () => {
        const now = shown.getState();
        if (now?.at !== "ready") return;
        unfollow?.();
        void drag(now.run, now.words, true);
      },
      drop: () => undefined,
      end: () => undefined,
    });
  };

  const copy = async (take: Prepare) => {
    if (shown.getState()?.at === "dragging") return;
    const got = await prepare(take);
    if (!got) return;
    show(null);
    try {
      await doors.copy(got.run.run);
      if (got.words) doors.tell("warn", `Copied what could be written, to paste in Explorer. ${got.words}`);
      else doors.tell("ok", `${got.run.files === 1 ? "1 file is" : `${got.run.files} files are`} copied: paste in Explorer`);
    } catch (e) {
      forget(got.run);
      fail(e);
    }
  };

  return { shown, press, grab, copy, close };
}
