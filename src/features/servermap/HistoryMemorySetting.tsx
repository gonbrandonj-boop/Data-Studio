// Settings: the history memory. How many megabytes the saves of maps may hold so Undo can step back over them; the
// size typed is kept on Enter or on leaving the field, and is in force at once (with less room the oldest saves go
// now). One that is not a size the studio takes is not sent, and stays in the field with why.

import { useEffect, useId, useRef, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { mapEditApi, memoryChanged, onMemoryChanged } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";
import { DEFAULT_MB, heldWords, MOST_MB, typedMb, type Held } from "./historyMemory";

const NOT_READ = "The history memory could not be read";

/** `compact`: the field alone, for the History panel's heading, which says what is held in its own words. */
export function HistoryMemorySetting({ compact = false }: { compact?: boolean }) {
  const toast = useApp((s) => s.toast);
  const id = useId();
  const [held, setHeld] = useState<Held | null>(null);
  const [text, setText] = useState("");
  const [why, setWhy] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const live = useRef(true);
  // A size being typed is the user's until it is kept or let go: a reading that comes meanwhile (any save tells this
  // field the memory changed) shows what is held and leaves the field alone.
  const typing = useRef(false);
  const read = (over: boolean) =>
    mapEditApi.historyHeld([]).then(
      (h) => {
        if (!live.current) return;
        setHeld(h);
        // Read now: what an earlier reading said of itself is over. What was said of a size typed stays.
        setWhy((was) => (was?.startsWith(NOT_READ) ? null : was));
        if (over || !typing.current) (setText(String(h.budgetMb)), (typing.current = false));
      },
      (e: unknown) => live.current && setWhy(`${NOT_READ}: ${errorMessage(e)}`),
    );
  useEffect(() => {
    live.current = true;
    void read(true);
    // The size set in the other place it can be set (Settings, the History panel) is shown here too.
    const stop = onMemoryChanged(() => void read(false));
    return () => {
      live.current = false;
      stop();
    };
  }, []);

  const keep = async () => {
    if (busy || held === null) return;
    const typed = typedMb(text);
    if ("why" in typed) return setWhy(typed.why);
    setWhy(null);
    if (typed.mb === held.budgetMb) return void (typing.current = false);
    setBusy(true);
    try {
      await api.prefsSetHistoryMb(typed.mb);
      memoryChanged();
      await read(true);
      toast("ok", typed.mb === 0 ? "The history memory is off: no save of a map is kept for Undo." : `The history memory is ${typed.mb} MB.`);
    } catch (e) {
      if (live.current) setWhy(`Not kept: ${errorMessage(e)}`);
    } finally {
      if (live.current) setBusy(false);
    }
  };

  const range = `0 to ${MOST_MB}; the studio's own is ${DEFAULT_MB}. 0 keeps no save.`;
  const field = (
    <input
      id={id} inputMode="numeric" value={text} disabled={held === null || busy} aria-invalid={why !== null} aria-describedby={`${id}-says`}
      title={compact ? `How many megabytes the saves of maps may hold so Undo can step back over them: ${range} Enter keeps it.` : undefined}
      onChange={(x) => ((typing.current = true), setText(x.target.value))} onBlur={() => void keep()}
      onKeyDown={(x) => {
        if (x.key === "Enter") void keep();
        if (x.key === "Escape" && held) ((typing.current = false), setText(String(held.budgetMb)), setWhy(null));
      }}
      className={
        compact
          ? "h-6 w-20 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-right text-2xs text-text-0 focus:border-gold/70 focus:outline-none"
          : "h-7 w-24 rounded-sm border border-line-strong bg-bg-2 px-2 text-right text-sm text-text-0 focus:border-gold/70 focus:outline-none"
      }
    />
  );
  if (compact)
    return (
      <span className="inline-flex flex-wrap items-center gap-1.5">
        <label htmlFor={id}>History memory</label>
        {field}
        <span>MB</span>
        <span id={`${id}-says`} role={why ? "alert" : undefined} className={why ? "text-err" : "sr-only"}>{why ?? range}</span>
      </span>
    );
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <label htmlFor={id} className="text-sm text-text-1">History memory</label>
        {field}
        <span className="text-sm text-text-2">MB</span>
        <span className="text-2xs text-text-3">{range}</span>
      </div>
      <p id={`${id}-says`} className="text-2xs text-text-3">
        After a map of an old client is saved, Undo can step back over that save: the change list then holds the map as it was before it, and the save's edits are in the tab again, not saved. For that the studio keeps, in memory and until the client is closed, the copy each save took the place of.
        {held && ` ${heldWords(held)}`}
      </p>
      {why && <p role="alert" className="text-2xs text-err">{why}</p>}
    </div>
  );
}
