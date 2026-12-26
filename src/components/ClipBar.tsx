// Play, one frame back or on, a slider and the speed: the one bar of everything that moves in a viewer (an old client's
// row models, clips and vertex-frame models, and the model viewer's).

import { useEffect, useRef, useState } from "react";
import { Pause, Play, SkipBack, StepBack, StepForward } from "lucide-react";
import { errorMessage } from "../lib/api";
import { FRAME, SPEEDS, elapsedOf, played, stepped } from "./clipTime.ts";
import { IconButton } from "./ui/primitives";

const seconds = (at: number, length: number) => `${at.toFixed(2)} / ${length.toFixed(2)} s`;

/** `of`: the clip; another one starts at its first frame, still. `draw`: shows the clip at a time and answers its length,
 *  both in seconds; the next draw waits for it, and a long one may stop once `live` says nobody does. `frame`: one step. `words`: where the clip is, in words.
 *  `drawn`: moves when the clip itself was changed: its time is drawn again. `starts`: another clip starts playing
 *  instead of standing still on its first frame. */
export function ClipBar({ of, draw, frame = FRAME, words = seconds, drawn, starts = false }: { of: string; draw: (at: number, live: () => boolean) => Promise<number>; frame?: number; words?: (at: number, length: number) => string; drawn?: unknown; starts?: boolean }) {
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [at, setAt] = useState(0);
  const [length, setLength] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asked, setAsked] = useState(0); // moves with every time set by hand
  const now = useRef(0); // where the clip is
  const show = useRef(draw);
  show.current = draw;
  // The last draw asked for: the next waits for it, so an older clip's frame never lands after a newer one's.
  const queue = useRef<Promise<void>>(Promise.resolve());
  const go = (to: number) => (now.current = to, setAt(to), setAsked((n) => n + 1));

  useEffect(() => void (now.current = 0, setAt(0), setLength(null), setPlaying(starts)), [of]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    let live = true;
    let next = 0;
    let last = performance.now();
    // The next frame is asked for only once the last one is drawn: a slow draw never piles up.
    const step = (to: number) => {
      queue.current = queue.current.then(async () => {
        if (!live) return;
        try {
          const long = await show.current(to, () => live);
          if (!live) return;
          // A clip made shorter under the bar: the time shown is its new end, drawn again.
          if (to > long) return step(long);
          now.current = to;
          setAt(to);
          setLength(long);
          setError(null);
          if (playing)
            next = requestAnimationFrame((time) => {
              const elapsed = elapsedOf(last, time);
              last = time;
              step(played(to, elapsed, speed, long));
            });
        } catch (e) {
          if (live) (setError(errorMessage(e)), setPlaying(false));
        }
      });
    };
    step(now.current);
    return () => {
      live = false;
      cancelAnimationFrame(next);
    };
  }, [of, playing, speed, asked, drawn]);

  const still = !length; // nothing read yet, or a clip of one frame
  const move = (by: 1 | -1) => (setPlaying(false), go(stepped(now.current, by, length ?? 0, frame)));
  return (
    <div role="group" aria-label="Playback" className="studio-timeline flex min-w-0 flex-wrap items-center gap-1 rounded-sm border border-line bg-bg-1 px-1 py-0.5 text-xs text-text-1">
      <IconButton icon={SkipBack} label="Back to the start" disabled={still} onClick={() => go(0)} />
      <IconButton icon={StepBack} label="One frame back" disabled={still} onClick={() => move(-1)} />
      <IconButton icon={playing ? Pause : Play} label={playing ? "Pause" : "Play"} active={playing} disabled={still && !playing} onClick={() => setPlaying((p) => !p)} />
      <IconButton icon={StepForward} label="One frame on" disabled={still} onClick={() => move(1)} />
      <input type="range" aria-label="Time" aria-valuetext={length === null ? undefined : words(at, length)} className="mx-1 w-[clamp(116px,14vw,240px)] min-w-0" min={0} max={length ?? 0} step={frame} value={at} disabled={still} onChange={(e) => go(Number(e.target.value))} />
      <select aria-label="Speed" title="Speed" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-1 text-xs text-text-0 focus:border-gold/70 focus:outline-none" value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
        {SPEEDS.map((s) => (
          <option key={s} value={s}>
            {s}×
          </option>
        ))}
      </select>
      {length !== null && <span className="mr-2 whitespace-nowrap font-mono text-2xs tabular">{words(at, length)}</span>}
      {error && <span role="status" className="min-w-0 truncate text-warn" title={error}>{error}</span>}
    </div>
  );
}
