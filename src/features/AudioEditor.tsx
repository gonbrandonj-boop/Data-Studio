// The audio editor: a WAV's metadata as the game reads it, a waveform and playback, its replacement beside it, and exports.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./media.css";
import { AudioLines, PanelRightClose, PanelRightOpen, CircleAlert, Download, Lock, Pause, Play, Repeat } from "lucide-react";
import { api, errorMessage, type SoundInfo, type SoundPayload, type SoundView } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useTheme } from "../lib/useTheme.ts";
import { useApp } from "../stores/app";
import { Badge, Button, EmptyState, IconButton, cx } from "../components/ui/primitives";
import { OwnSound } from "./legacy/OwnFormat";
import { SoundShape, type Range } from "./legacy/SoundShape";
import { fileOf, readOnly } from "./legacy/ownRules";
import type { Levels as Base } from "./legacy/shapeRules";
import { SpectrumView } from "./sound/SpectrumView";
import { dbText, levelsOf, type Levels } from "./sound/spectrum.ts";
import { crossed, dragged, edgeAt, left, moved, msAt, partOf, partText, resized, spanOf, typedOf, type Part } from "./sound/part.ts";

/** A timeline a part is chosen on: the part, the sound it is a part of, and where a new part goes. */
interface Choosing {
  part: Part | null;
  /** The sound a trim acts on: its length in milliseconds, its rate and its samples for each channel. */
  length: number;
  rate: number;
  frames: number;
  /** The part chosen. With `edge`, only that end's time is written: the other stays as it was typed. */
  set: (part: Part | null, edge?: "from" | "to") => void;
}

/** Whether a sound shows its spectrum, and whether it plays round: kept while the studio runs, for every sound. */
const kept = { spectrum: true, loop: false };

function pendingText(i: SoundInfo): string | null {
  const made = i.replacement?.file ? `a replacement imported from ${i.replacement.file}` : i.adpcm ? "this sound turned into PCM" : "this sound, trimmed or levelled,";
  return i.replacement ? `${made} is not saved` : null;
}

function seconds(s: number): string {
  if (!Number.isFinite(s)) return "—";
  const rounded = Math.round(s * 100) / 100;
  const m = Math.floor(rounded / 60);
  const r = rounded - m * 60;
  return `${m}:${r < 10 ? "0" : ""}${r.toFixed(2)}`;
}

function kindLabel(s: SoundPayload | null): string {
  if (!s) return "—";
  const enc = s.formatTag === 2 ? "MS-ADPCM" : `PCM ${s.bitsPerSample}-bit`;
  return `Wave ${enc}, ${s.channels === 1 ? "mono" : "stereo"}`;
}

function rateLabel(s: SoundPayload | null): string {
  if (!s) return "—";
  return `${(s.sampleRate / 1000).toFixed(s.sampleRate % 1000 ? 2 : 0)} kHz`;
}

/** The one element playing, so starting a track stops the other. */
let playing: HTMLAudioElement | null = null;

export function AudioEditor({ tabKey, archiveId, entry }: { tabKey: string; archiveId: number; entry: number }) {
  const [info, setInfo] = useState<SoundInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const setAssetDoc = useApp((s) => s.setAssetDoc);
  const setPending = useApp((s) => s.setPending);

  useEffect(() => {
    let cancelled = false;
    api
      .soundOpen(archiveId, entry)
      .then((i) => {
        if (cancelled) {
          if (!useApp.getState().tabs.some((t) => t.key === tabKey)) void api.soundClose(i.soundId).catch(() => undefined);
          return;
        }
        setInfo(i);
        setError(null);
        setAssetDoc(tabKey, i.soundId);
        setPending(tabKey, pendingText(i));
      })
      .catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [archiveId, entry, tabKey, setAssetDoc, setPending]);

  // Leaving the tab stops playback.
  useEffect(
    () => () => {
      playing?.pause();
      playing = null;
    },
    [],
  );

  if (error)
    return (
      <EmptyState icon={CircleAlert} title="This sound cannot be opened">
        {error}
      </EmptyState>
    );
  if (!info) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  return <Editor tabKey={tabKey} info={info} setInfo={setInfo} />;
}

function Editor({ tabKey, info, setInfo }: { tabKey: string; info: SoundInfo; setInfo: (i: SoundInfo) => void }) {
  const toast = useApp((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const [inspect, setInspect] = useState(true);
  // Trim and level's two times, and the sound they are counted in. Held here so the part dragged on the timeline and
  // the part typed are one: a drag writes the boxes, and only Build makes anything of them.
  const [range, setRange] = useState<Range>({ from: "", to: "" });
  const [base, setBase] = useState<Base | null>(null);
  const cur = info.current;
  const rep = info.replacement;
  // The timeline that shows the sound a trim acts on is the current one's, unless a file replaced it.
  const choosing: Choosing | null =
    base && !readOnly(info) && !rep?.file
      ? {
          part: partOf(range, base.milliseconds),
          length: base.milliseconds,
          rate: base.sampleRate,
          frames: base.frames,
          set: (part, edge) => {
            const next = typedOf(part, base.milliseconds);
            setRange((was) => (edge ? { ...was, [edge]: next[edge] } : next));
          },
        }
      : null;

  const after = (next: SoundInfo) => {
    useApp.getState().setPending(tabKey, pendingText(next));
    setInfo(next);
  };

  const toPcm = async () => {
    setBusy(true);
    try {
      const next = await invoke<SoundInfo>("sound_to_pcm", { soundId: info.soundId });
      after(next);
      if (next.replacement) toast("info", `Built as 16-bit PCM: ${formatBytes(next.replacement.size)}, now ${formatBytes(next.currentBytes)}. Listen to it, then save it.`);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const exportAs = async (replacement: boolean, format: "payload" | "wav") => {
    const base = (info.title.split(/[\\/]/).pop() ?? "sound").replace(/\.[^.]+$/, "");
    const name = `${base}${replacement ? "-replacement" : ""}${format === "wav" ? "-pcm16" : ""}.wav`;
    const file = await api.saveFile(`Export ${format === "wav" ? "16-bit PCM WAV" : "the WAV"}`, name, ["wav"]);
    if (!file) return;
    try {
      const size = await api.soundExport(info.soundId, replacement, format, file);
      toast("ok", `Exported ${formatBytes(size)} to ${file}`);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Header */}
      <div className="media-header">
        <div className="media-file">
          <AudioLines size={20} strokeWidth={1.6} />
          <div>
            <span className="text-2xs text-text-2">Sound</span>
            <span className="media-title" title={info.title} data-selectable>{fileOf(info.title, "Sound")}</span>
          </div>
        </div>
        {[
          ["Container", cur.container === "refused" ? "Refused" : cur.container],
          ["Kind", kindLabel(cur.sound)],
          ["Plays at", rateLabel(cur.sound)],
          ["Duration", cur.sound ? seconds(cur.sound.durationSeconds) : "—"],
        ].map(([label, value]) => (
          <div key={label} className="media-stat">
            <span className="text-2xs text-text-3">{label}</span>
            <span className="font-mono text-2xs text-text-0 tabular">{value}</span>
          </div>
        ))}
        {readOnly(info) && (
          <Badge tone="warn" title={info.readOnlyReason ?? ""}>
            <Lock size={10} className="mr-1" /> Read-only
          </Badge>
        )}
        {info.fromStaged && <Badge tone="info" title="This is the copy in the client's change list, not yet written into the client's own files. Save on the client's page writes it there">In the change list</Badge>}
        {rep && <Badge tone="gold">Replacement not saved</Badge>}
        {info.adpcm && !rep && (
          <Button tone="ghost" icon={AudioLines} disabled={busy} onClick={() => void toPcm()} title={"Turn this ADPCM sound into 16-bit PCM, which the game plays and this editor can replace. Nothing is written until you save; Discard changes it back."}>
            Turn into PCM
          </Button>
        )}
        <OwnSound tabKey={tabKey} info={info} after={after} />
        <IconButton icon={inspect ? PanelRightClose : PanelRightOpen} label={inspect ? "Hide sound inspector" : "Show sound inspector"} aria-expanded={inspect} onClick={() => setInspect(!inspect)} />
      </div>

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-[clamp(12px,1.8vw,28px)]">
          {cur.error && (
            <div className="flex gap-2 rounded-md border border-err/40 bg-err/5 px-4 py-3 text-sm text-text-1">
              <CircleAlert size={15} className="mt-0.5 shrink-0 text-err" />
              <div>
                <div className="mb-1 font-medium text-err">The game refuses this sound</div>
                <div className="font-mono text-xs" data-selectable>
                  {cur.error}
                </div>
                {info.adpcm && <div className="mt-2 text-xs text-text-2">Turn it into PCM to fix it.</div>}
              </div>
            </div>
          )}
          {cur.playable && <Track label="Current" soundId={info.soundId} replacement={false} revision={info.revision} view={cur} choosing={choosing} />}
          {rep && <Track label="Replacement" soundId={info.soundId} replacement revision={info.revision} view={rep.view} accent />}
          {!cur.playable && !rep && !cur.error && <p className="text-sm text-text-2">Nothing to play.</p>}
          {!readOnly(info) && <SoundShape info={info} after={after} range={range} setRange={setRange} onBase={setBase} />}
        </div>
        {inspect && <SidePanel info={info} onExport={exportAs} />}
      </div>
    </div>
  );
}

/** A waveform with playback for one side. The waveform is drawn from the WebView's own decode of the same bytes. */
function Track({
  label,
  soundId,
  replacement,
  revision,
  view,
  accent = false,
  choosing = null,
}: {
  label: string;
  soundId: number;
  replacement: boolean;
  revision: number;
  view: SoundView;
  accent?: boolean;
  /** Set on the timeline a part is chosen on: a drag chooses it, and Play and Loop keep to it. */
  choosing?: Choosing | null;
}) {
  const [url, setUrl] = useState<string | null>(null);
  const [peaks, setPeaks] = useState<Float32Array | null>(null);
  // The first channel as decoded, for the spectrum, and how loud every channel is.
  const [wave, setWave] = useState<{ first: Float32Array; rate: number; channels: number; levels: Levels } | null>(null);
  const [spectrum, setSpectrum] = useState(kept.spectrum);
  const [loop, setLoop] = useState(kept.loop);
  const [failure, setFailure] = useState<string | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const audio = useRef<HTMLAudioElement | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [{ width, height }, setSize] = useState({ width: 0, height: 0 });
  const [theme] = useTheme(); // redraws the waveform when the theme changes
  const duration = view.sound?.durationSeconds ?? 0;
  const seeker = useRef<HTMLInputElement>(null);
  // The part chosen and whether it plays round, as the play head's own loop reads them.
  const part = choosing?.part ?? null;
  const chosen = useRef(part);
  chosen.current = part;
  const round = useRef(loop);
  round.current = loop;
  // A press on the timeline: where it began, what it took hold of, and whether it became a drag.
  const press = useRef<{ x0: number; hold: "new" | "from" | "to" | "move"; from: Part | null; dragged: boolean } | null>(null);
  // The part and the play head as the frame before saw them.
  const seen = useRef<{ part: Part; at: number } | null>(null);
  /**
   * With a part chosen the play head keeps to it: on reaching its end it goes back to its start, and stops there
   * unless it plays round. Only reaching the end does that: a play head put outside the part plays on from there.
   * Called each frame while playing, and by the element's own time events, which also come while the window is hidden.
   */
  const keep = useCallback(() => {
    const el = audio.current;
    const p = chosen.current;
    if (!el || !p) {
      seen.current = null;
      return;
    }
    const ms = el.currentTime * 1000;
    if (!el.paused && crossed(p, seen.current, ms)) {
      el.currentTime = p.fromMs / 1000;
      if (!round.current) el.pause();
      seen.current = null;
      return;
    }
    seen.current = { part: p, at: ms };
  }, []);

  // Fetch the playable bytes, make a blob URL for <audio>, and decode once for the waveform.
  useEffect(() => {
    let cancelled = false;
    let made: string | null = null;
    setPeaks(null);
    setWave(null);
    setFailure(null);
    void (async () => {
      try {
        const bytes = await api.soundAudio(soundId, replacement);
        if (cancelled) return;
        made = URL.createObjectURL(new Blob([bytes], { type: view.playable ?? "application/octet-stream" }));
        setUrl(made);
        // Decoded at the sound's own rate where the WebView takes it, so no sample is made up between two of the file's
        // and the spectrum ends at half that rate. An offline context opens no output device.
        const rate = view.sound?.sampleRate ?? 0;
        let ctx: BaseAudioContext;
        try {
          ctx = new OfflineAudioContext(1, 1, rate >= 8000 && rate <= 96000 ? rate : 44100);
        } catch {
          ctx = new OfflineAudioContext(1, 1, 44100);
        }
        {
          const buffer = await ctx.decodeAudioData(bytes.slice().buffer);
          if (cancelled) return;
          const buckets = 1200;
          const out = new Float32Array(buckets * 2);
          const per = Math.max(1, Math.floor(buffer.length / buckets));
          const chans = Array.from({ length: buffer.numberOfChannels }, (_, c) => buffer.getChannelData(c));
          for (let b = 0; b < buckets; b++) {
            let lo = 0;
            let hi = 0;
            const start = b * per;
            const end = Math.min(buffer.length, start + per);
            for (let i = start; i < end; i++) {
              let v = 0;
              for (const ch of chans) v += ch[i]!;
              v /= chans.length;
              if (v < lo) lo = v;
              if (v > hi) hi = v;
            }
            out[b * 2] = lo;
            out[b * 2 + 1] = hi;
          }
          setPeaks(out);
          setWave({ first: chans[0]!, rate: buffer.sampleRate, channels: chans.length, levels: levelsOf(chans) });
        }
      } catch (e) {
        if (!cancelled) setFailure(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
      if (audio.current) {
        audio.current.pause();
        if (playing === audio.current) playing = null;
      }
      if (made) URL.revokeObjectURL(made);
      setUrl(null);
      setIsPlaying(false);
      setTime(0);
    };
  }, [soundId, replacement, revision, view.playable, view.sound?.sampleRate]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ width: el.clientWidth, height: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // The playhead follows the element smoothly while playing.
  useEffect(() => {
    if (!isPlaying) return;
    let frame = 0;
    const tick = () => {
      keep();
      if (audio.current) setTime(audio.current.currentTime);
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [isPlaying]);

  const total = audio.current && Number.isFinite(audio.current.duration) ? audio.current.duration : duration;

  useEffect(() => {
    const c = canvas.current;
    if (!c || width === 0 || height === 0) return;
    const h = height;
    const dpr = window.devicePixelRatio || 1;
    if (c.width !== Math.round(width * dpr)) c.width = Math.round(width * dpr);
    if (c.height !== Math.round(h * dpr)) c.height = Math.round(h * dpr);
    const ctx = c.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, h);
    const css = getComputedStyle(document.documentElement);
    const ink = (name: string) => css.getPropertyValue(name).trim();
    const [played0, unplayed, lineColor, headColor] = [ink(accent ? "--color-gold-strong" : "--color-gold"), ink(accent ? "--color-gold" : "--color-text-3"), ink("--color-line"), ink("--color-text-0")];
    ctx.fillStyle = lineColor;
    ctx.fillRect(0, h / 2, width, 1);
    if (!peaks) return;
    const n = peaks.length / 2;
    const played = total > 0 ? (time / total) * width : 0;
    for (let x = 0; x < width; x++) {
      const b = Math.min(n - 1, Math.floor((x / width) * n));
      const lo = peaks[b * 2]!;
      const hi = peaks[b * 2 + 1]!;
      ctx.fillStyle = x < played ? played0 : unplayed;
      ctx.globalAlpha = x < played || !accent ? 1 : 0.55;
      const y0 = h / 2 - hi * (h / 2 - 2);
      const y1 = h / 2 - lo * (h / 2 - 2);
      ctx.fillRect(x, y0, 1, Math.max(1, y1 - y0));
    }
    ctx.globalAlpha = 1;
    if (played > 0) {
      ctx.fillStyle = headColor;
      ctx.fillRect(Math.min(width - 1, played), 0, 1, h);
    }
  }, [peaks, width, height, time, total, accent, theme]);

  const toggle = useCallback(() => {
    const el = audio.current;
    if (!el) return;
    if (el.paused) {
      if (playing && playing !== el) playing.pause();
      playing = el;
      // Play starts in the part chosen: from its start when the play head stands outside it.
      const p = chosen.current;
      seen.current = null;
      if (p && (el.currentTime * 1000 < p.fromMs || el.currentTime * 1000 >= p.toMs - 1)) {
        el.currentTime = p.fromMs / 1000;
        setTime(el.currentTime);
      }
      void el.play().catch((e) => setFailure(errorMessage(e)));
    } else {
      el.pause();
    }
  }, []);

  const toggleLoop = () => setLoop((kept.loop = !loop));

  const seek = (to: number) => {
    const el = audio.current;
    if (!el || !Number.isFinite(total) || total <= 0) return;
    el.currentTime = Math.max(0, Math.min(total, to));
    seen.current = null; // put there, not played there: no end of a part was reached
    setTime(el.currentTime);
  };

  // On a timeline a part is chosen on: a press near an edge of the part takes that edge, Shift inside it moves it as
  // long as it is, any other drag chooses a new part, and a press that does not move is the click that seeks.
  const xOf = (event: React.PointerEvent) => event.clientX - (box.current?.getBoundingClientRect().left ?? 0) - (box.current?.clientLeft ?? 0);
  const pressed = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!choosing || event.button !== 0 || !url) return;
    const x = xOf(event);
    const edge = part ? edgeAt(part, x, width, choosing.length) : null;
    const inside = !!part && x >= (part.fromMs / choosing.length) * width && x <= (part.toMs / choosing.length) * width;
    press.current = { x0: x, hold: edge ?? (event.shiftKey && inside ? "move" : "new"), from: part, dragged: false };
    event.currentTarget.setPointerCapture(event.pointerId);
    event.preventDefault();
    seeker.current?.focus({ preventScroll: true });
  };
  const dragging = (event: React.PointerEvent<HTMLDivElement>) => {
    const held = press.current;
    if (!held || !choosing) return;
    const x = xOf(event);
    // Until the pointer leaves the press nothing is held: the press is still the click that moves the play head.
    if (!held.dragged && !left(held.x0, x)) return;
    let next: Part | null = null;
    if (held.hold === "new") next = dragged(held.x0, x, width, choosing.length);
    else if (held.from && held.hold === "move") next = moved(held.from, width > 0 ? ((x - held.x0) / width) * choosing.length : 0, choosing.length);
    else if (held.from && held.hold !== "move") next = resized(held.from, held.hold, msAt(x, width, choosing.length), choosing.length);
    if (!next) return;
    held.dragged = true;
    // An edge writes its own time and leaves the other as it was typed; a new part or a moved one is both times.
    choosing.set(next, held.hold === "from" || held.hold === "to" ? held.hold : undefined);
  };
  const released = (event: React.PointerEvent<HTMLDivElement>) => {
    const held = press.current;
    press.current = null;
    if (held && !held.dragged && width > 0) seek((xOf(event) / width) * total);
  };
  /** I and O: the part's start or end at the play head. Only that time is written: the other stays as it was typed. */
  const edgeHere = (edge: "from" | "to") => {
    if (!choosing) return;
    const at = Math.round((audio.current?.currentTime ?? time) * 1000);
    if (part) choosing.set(resized(part, edge, at, choosing.length), edge);
    else if (edge === "from" ? at < choosing.length : at > 0) choosing.set(edge === "from" ? { fromMs: at, toMs: choosing.length } : { fromMs: 0, toMs: at }, edge);
  };

  return (
    <section className={cx("media-track shrink-0 rounded-md border p-4", accent ? "border-gold/40" : "border-line")}>
      <div className="mb-4 flex flex-wrap items-center gap-3">
        <button
          type="button"
          aria-label={isPlaying ? `Pause ${label.toLowerCase()}` : `Play ${label.toLowerCase()}`}
          disabled={!url}
          onClick={toggle}
          className={cx(
            "flex size-10 shrink-0 items-center justify-center rounded-full border transition-colors disabled:opacity-40",
            isPlaying ? "border-gold bg-gold text-gold-ink" : "border-line-strong bg-bg-2 text-text-0 hover:border-gold hover:text-gold",
          )}
        >
          {isPlaying ? <Pause size={14} /> : <Play size={14} className="ml-0.5" />}
        </button>
        <div className="flex min-w-28 flex-1 flex-col">
          <span className={cx("text-sm font-semibold", accent ? "text-gold" : "text-text-0")}>{label}</span>
          <span className="truncate font-mono text-2xs text-text-2" title={view.summary ?? undefined}>{view.summary}</span>
        </div>
        {wave && (
          <span className="font-mono text-2xs text-text-2 tabular" title="Of the decoded samples, every channel: the largest sample and the root mean square, under full scale">
            Peak <b className="font-medium text-text-0">{dbText(wave.levels.peakDb)}</b> · RMS <b className="font-medium text-text-0">{dbText(wave.levels.rmsDb)}</b>
          </span>
        )}
        <button type="button" aria-pressed={loop} title="Play it round: start again at the end (L)" disabled={!url} onClick={toggleLoop} className="sound-toggle">
          <Repeat size={13} /> Loop
        </button>
        <button type="button" aria-pressed={spectrum} title="Show or hide the spectrum of this sound" onClick={() => setSpectrum((kept.spectrum = !spectrum))} className="sound-toggle">
          <AudioLines size={13} /> Spectrum
        </button>
        <span className="font-mono text-xs text-text-2 tabular">
          <span className="text-base text-text-0">{seconds(time)}</span> / {seconds(total)}
        </span>
      </div>
      <div
        ref={box}
        className={cx("media-signal relative h-[clamp(90px,22vh,245px)] w-full overflow-hidden rounded-sm border border-line", choosing && "is-choosable")}
        title={choosing ? "Drag to choose the part to keep. A click moves the play head." : undefined}
        onPointerDown={pressed}
        onPointerMove={dragging}
        onPointerUp={released}
        onPointerCancel={() => (press.current = null)}
      >
        <input
          ref={seeker}
          type="range"
          className={cx("absolute inset-0 z-10 h-full w-full opacity-0 disabled:cursor-wait", choosing ? "pointer-events-none" : "cursor-ew-resize")}
          aria-label={`Seek in ${label.toLowerCase()} sound`}
          aria-valuetext={`${seconds(time)} of ${seconds(total)}${choosing && part ? `, part ${partText(part, choosing.rate, choosing.frames, choosing.length)}` : ""}`}
          min={0}
          max={total || 0}
          step={0.01}
          value={Math.min(time, total)}
          disabled={!url || total <= 0}
          onChange={(event) => seek(event.currentTarget.valueAsNumber)}
          onKeyDown={(event) => {
            // On the timeline: Space plays and pauses, L plays it round. The arrows seek, as a slider's do.
            if (event.ctrlKey || event.altKey || event.metaKey) return;
            if (event.key === " ") (event.preventDefault(), toggle());
            else if (event.key === "l" || event.key === "L") (event.preventDefault(), toggleLoop());
            else if (choosing && (event.key === "i" || event.key === "I")) (event.preventDefault(), edgeHere("from"));
            else if (choosing && (event.key === "o" || event.key === "O")) (event.preventDefault(), edgeHere("to"));
            // Shift with an arrow: one sample, where the arrows alone go a hundredth of a second.
            else if (event.shiftKey && (event.key === "ArrowLeft" || event.key === "ArrowRight") && view.sound) (event.preventDefault(), seek(time + (event.key === "ArrowLeft" ? -1 : 1) / view.sound.sampleRate));
          }}
        />
        <canvas ref={canvas} className="pointer-events-none absolute inset-0 h-full w-full" />
        {choosing && part && (
          <div aria-hidden="true" className="sound-part" style={{ left: `${spanOf(part, choosing.length).left * 100}%`, width: `${spanOf(part, choosing.length).width * 100}%` }}>
            <i data-edge="from" />
            <i data-edge="to" />
          </div>
        )}
        {!peaks && !failure && <span className="absolute inset-0 flex items-center justify-center text-2xs text-text-3">Decoding…</span>}
      </div>
      <div aria-hidden="true" className="mt-1.5 grid grid-cols-4 font-mono text-2xs text-text-2 tabular">
        {[0, 1, 2, 3].map((i) => <span key={i}>{seconds(total * i / 4)}</span>)}
      </div>
      {choosing && (
        <div className="mt-1.5 flex min-h-[26px] flex-wrap items-center gap-x-3 gap-y-1 text-2xs text-text-2">
          {part ? (
            <>
              <span className="sound-part-says font-mono text-text-0 tabular" data-selectable>Part {partText(part, choosing.rate, choosing.frames, choosing.length)}</span>
              <button
                type="button"
                className="sound-toggle"
                title="Choose the whole sound again: empties the two times under Trim and level"
                onClick={() => {
                  choosing.set(null);
                  seeker.current?.focus({ preventScroll: true }); // the button goes with the part: focus stays on the timeline
                }}
              >
                Whole sound
              </button>
              <span>Play and Loop keep to the part. Build, under Trim and level, makes it the replacement.</span>
            </>
          ) : (
            <span>Drag on the sound to choose the part to keep; a click moves the play head. I and O set the part&apos;s start and end at the play head.</span>
          )}
        </div>
      )}
      {spectrum && wave && <div className="mt-3"><SpectrumView samples={wave.first} rate={wave.rate} channels={wave.channels} total={total} time={time} label={label.toLowerCase()} span={choosing && part ? spanOf(part, choosing.length) : null} /></div>}
      {failure && <p className="mt-2 text-xs text-err">The preview could not play this sound: {failure}</p>}
      {url && (
        <audio
          ref={audio}
          src={url}
          loop={loop && !part /* a part plays round by the play head's own loop, back to the part's start */}
          preload="auto"
          onPlay={() => setIsPlaying(true)}
          onPause={() => setIsPlaying(false)}
          onTimeUpdate={keep}
          onEnded={(event) => {
            // A part that runs to the sound's end ends here: back to its start, and on again when it plays round.
            const p = chosen.current;
            if (p) {
              event.currentTarget.currentTime = p.fromMs / 1000;
              setTime(p.fromMs / 1000);
              if (round.current) return void event.currentTarget.play().catch((e) => setFailure(errorMessage(e)));
            } else setTime(0);
            setIsPlaying(false);
          }}
          onError={() => setFailure("the WebView could not decode it")}
          className="hidden"
        />
      )}
    </section>
  );
}

function Details({ view }: { view: SoundView }) {
  const s = view.sound;
  const rows: [string, string][] = [];
  if (s) {
    rows.push(
      ["Encoding", s.formatTag === 2 ? "MS-ADPCM" : `PCM ${s.bitsPerSample}-bit`],
      ["Channels", String(s.channels)],
      ["Sample rate", `${s.sampleRate} Hz`],
      ["Block align", `${s.blockAlign} bytes`],
      ...(s.formatTag === 2 ? ([["Samples / block", String(s.samplesPerBlock)]] as [string, string][]) : []),
      ["Frames", String(s.frameCount)],
      ["Samples", `${formatBytes(s.dataLen)} at ${s.dataOffset}`],
      ["Chunks", s.chunks.map((c) => `${c.id.trim()} (${c.size})`).join(", ")],
    );
  }
  return (
    <dl className="grid grid-cols-[110px_1fr] gap-x-2 gap-y-1 text-xs">
      {rows.map(([k, v], i) => (
        <div key={`${k}${i}`} className="contents">
          <dt className="text-text-2">{k}</dt>
          <dd className="font-mono break-words text-text-0" data-selectable>
            {v}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function SidePanel({ info, onExport }: { info: SoundInfo; onExport: (replacement: boolean, format: "payload" | "wav") => void }) {
  const cur = info.current;
  const rep = info.replacement;
  const exportsFor = (view: SoundView, replacement: boolean) => (
    <div className="flex flex-wrap gap-2">
      <Button icon={Download} onClick={() => onExport(replacement, "payload")} title="The WAV exactly as stored">
        Wave
      </Button>
      {view.sound && (
        <Button icon={Download} onClick={() => onExport(replacement, "wav")} title="Decoded to 16-bit PCM">
          PCM WAV
        </Button>
      )}
    </div>
  );
  return (
    <aside className="media-inspector" aria-label="Sound inspector">
      <div className="media-caption">Inspector <span className="font-mono text-2xs font-normal text-text-2">{formatBytes(info.currentBytes)}</span></div>
      {info.readOnlyReason && <p className="text-xs leading-relaxed text-text-2">{info.readOnlyReason}</p>}
      <section>
        <h3 className="mb-2 text-2xs font-medium text-text-3">Current</h3>
        <Details view={cur} />
        {cur.sound && <div className="mt-3">{exportsFor(cur, false)}</div>}
      </section>
      {rep && (
        <section>
          <h3 className="mb-2 text-2xs font-medium text-gold">Replacement</h3>
          <dl className="mb-2 grid grid-cols-[110px_1fr] gap-x-2 gap-y-1 text-xs">
            <dt className="text-text-2">From</dt>
            <dd className="truncate font-mono text-text-0" title={rep.file}>
              {fileOf(rep.file, "this sound")}
            </dd>
            <dt className="text-text-2">Read as</dt>
            <dd className="font-mono text-text-0">{rep.report.source}</dd>
            <dt className="text-text-2">File size</dt>
            <dd className="font-mono text-text-0">{formatBytes(rep.size)}</dd>
          </dl>
          <Details view={rep.view} />
          {rep.report.notes.map((n) => (
            <p key={n} className="mt-2 text-xs leading-relaxed text-text-2">
              {n}
            </p>
          ))}
          <div className="mt-3">{exportsFor(rep.view, true)}</div>
        </section>
      )}
      <p className="text-2xs leading-relaxed text-text-3">
        The game hands waves to XAudio2 as stored. The preview plays the same bytes through the WebView; 8-, 24- and
        32-bit and ADPCM waves are converted to 16-bit PCM for it.
      </p>
    </aside>
  );
}
