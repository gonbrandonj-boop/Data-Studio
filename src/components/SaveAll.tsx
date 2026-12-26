// What is unsaved and Save all, in the top row, and its shortcut Ctrl+Shift+S: the open documents with unsaved work, each saved by its own
// editor's save. The run and its summary load on first use (features/saveAll).
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { useShellAsked } from "./shellAsk";
import { CircleAlert, CircleCheck, SaveAll as SaveAllIcon } from "lucide-react";
import { unsavedTabs, untabbed } from "../features/saveAll/documents";
import { takeOnly } from "../features/reviewAll/ask";
import { runningWrites, stillWorking, useApp } from "../stores/app";
import { WithReason } from "./ui/primitives";

const load = () => import("../features/saveAll/SaveAllDialog");
const SaveAllDialog = lazy(load);

export default function SaveAll() {
  const count = useApp((s) => unsavedTabs(s).length + untabbed(s).length);
  const project = useApp((s) => s.project);
  const unsavedTables = useApp((s) => Object.values(s.tables).filter((t) => t.state.dirty).length + Object.keys(s.pending).length);
  const [open, setOpen] = useState(false);
  const [only, setOnly] = useState<string[] | null>(null);
  const starting = useRef(false);
  // Review all's ticks, for one run alone: the run that is starting when they come, or the one they start.
  const ticks = useRef<string[] | null>(null);

  const start = async () => {
    const ticked = takeOnly();
    if (ticked) ticks.current = ticked;
    if (starting.current) return;
    starting.current = true;
    try {
      // A click here ends a cell's editing: its value is in, or back in its editor, before anything is decided.
      await Promise.allSettled([...stillWorking(Object.values(useApp.getState().tables)), ...runningWrites()]);
      const [{ notNow }] = await Promise.all([load(), new Promise((r) => setTimeout(r, 50))]);
      const s = useApp.getState();
      const wait = notNow(s.pending, !!document.querySelector('[role="dialog"]'));
      // A run that does not start leaves no ticks behind for a later one: the choice is made again in Review all.
      if (wait) s.toast("warn", ticks.current ? `${wait} Nothing was saved, and what you ticked is not kept: choose again in Review all.` : wait);
      else if (!unsavedTabs(s).length && !untabbed(s).length) s.toast("info", "Nothing is unsaved");
      else (setOnly(ticks.current), setOpen(true));
    } catch {
      useApp.getState().toast("error", "Save all did not start. Nothing was saved; save each document in its own tab.");
    } finally {
      ticks.current = null;
      starting.current = false;
    }
  };
  const latest = useRef(start);
  latest.current = start;
  useShellAsked("saveAll", () => void latest.current());
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || !e.shiftKey || e.altKey || e.key.toLowerCase() !== "s") return;
      e.preventDefault();
      if (!e.repeat) void latest.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <>
      {project &&
        (unsavedTables > 0 ? (
          <span
            className="inline-flex h-full shrink-0 items-center gap-1 px-2 text-2xs text-gold"
            title="Save in each editor writes your changes"
            data-drag
          >
            <CircleAlert size={11} />
            {`${unsavedTables} editor${unsavedTables === 1 ? "" : "s"} with unsaved work`}
          </span>
        ) : (
          <span className="inline-flex h-full shrink-0 items-center gap-1 px-2 text-2xs text-text-3" title="No staged edits" data-drag>
            <CircleCheck size={11} className="text-ok" /> No unsaved changes
          </span>
        ))}
      <WithReason reason={count ? null : "Nothing is unsaved"}>
        <button
          type="button"
          aria-label={count ? `Save all: ${count} document${count === 1 ? "" : "s"} with unsaved work` : "Save all"}
          title="Save every open document with unsaved work, one after another (Ctrl+Shift+S)"
          disabled={!count}
          onClick={() => void start()}
          className="title-button w-[29px] justify-center"
        >
          {/* Quiet: the window's lit button is Review all, which shows every change before this saves it. */}
          <SaveAllIcon size={15} strokeWidth={1.7} />
        </button>
      </WithReason>
      {open && (
        <Suspense fallback={null}>
          <SaveAllDialog only={only} onClose={() => setOpen(false)} />
        </Suspense>
      )}
    </>
  );
}
