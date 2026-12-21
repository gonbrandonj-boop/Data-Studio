// The audio editor: a WAV's metadata as the game reads it, a waveform and playback, its replacement beside it, and exports.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./media.css";
import { AudioLines, PanelRightClose, PanelRightOpen, CircleAlert, Download, Lock, Pause, Play } from "lucide-react";
import { api, errorMessage, type SoundInfo, type SoundPayload, type SoundView } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useTheme } from "../lib/useTheme.ts";
import { useApp } from "../stores/app";
import { Badge, Button, EmptyState, IconButton, cx } from "../components/ui/primitives";
import { OwnSound } from "./legacy/OwnFormat";
import { SoundShape } from "./legacy/SoundShape";
import { fileOf, readOnly } from "./legacy/ownRules";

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
  const cur = info.current;
  const rep = info.replacement;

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
    const base = (info.title.split("\\").pop() ?? "sound").replace(/\.[^.]+$/, "");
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
        {info.fromStaged && <Badge tone="info" title="Opened from, or saved to, the client's change list">Changed</Badge>}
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
          {cur.playable && <Track label="Current" soundId={info.soundId} replacement={false} revision={info.revision} view={cur} />}
          {rep && <Track label="Replacement" soundId={info.soundId} replacement revision={info.revision} view={rep.view} accent />}
          {!cur.playable && !rep && !cur.error && <p className="text-sm text-text-2">Nothing to play.</p>}
          {!readOnly(info) && <SoundShape info={info} after={after} />}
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
}: {
  label: string;
  soundId: number;
  replacement: boolean;
  revision: number;
  view: SoundView;
  accent?: boolean;
}) {
  const [url, setUrl] = useState<string | null>(null);
  const [peaks, setPeaks] = useState<Float32Array | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const audio = useRef<HTMLAudioElement | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [{ width, height }, setSize] = useState({ width: 0, height: 0 });
  const [theme] = useTheme(); // redraws the waveform when the theme changes
  const duration = view.sound?.durationSeconds ?? 0;

  // Fetch the playable bytes, make a blob URL for <audio>, and decode once for the waveform.
  useEffect(() => {
    let cancelled = false;
    let made: string | null = null;
    setPeaks(null);
    setFailure(null);
    void (async () => {
      try {
        const bytes = await api.soundAudio(soundId, replacement);
        if (cancelled) return;
        made = URL.createObjectURL(new Blob([bytes], { type: view.playable ?? "application/octet-stream" }));
        setUrl(made);
        const ctx = new AudioContext();
        try {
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
        } finally {
          void ctx.close();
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
  }, [soundId, replacement, revision, view.playable]);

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
      void el.play().catch((e) => setFailure(errorMessage(e)));
    } else {
      el.pause();
    }
  }, []);

  const seek = (to: number) => {
    const el = audio.current;
    if (!el || !Number.isFinite(total) || total <= 0) return;
    el.currentTime = Math.max(0, Math.min(total, to));
    setTime(el.currentTime);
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
        <div className="flex min-w-0 flex-1 flex-col">
          <span className={cx("text-sm font-semibold", accent ? "text-gold" : "text-text-0")}>{label}</span>
          <span className="truncate font-mono text-2xs text-text-2" title={view.summary ?? undefined}>{view.summary}</span>
        </div>
        <span className="font-mono text-xs text-text-2 tabular">
          <span className="text-base text-text-0">{seconds(time)}</span> / {seconds(total)}
        </span>
      </div>
      <div ref={box} className="media-signal relative h-[clamp(90px,22vh,245px)] w-full overflow-hidden rounded-sm border border-line">
        <input
          type="range"
          className="absolute inset-0 z-10 h-full w-full cursor-ew-resize opacity-0 disabled:cursor-wait"
          aria-label={`Seek in ${label.toLowerCase()} sound`}
          aria-valuetext={`${seconds(time)} of ${seconds(total)}`}
          min={0}
          max={total || 0}
          step={0.01}
          value={Math.min(time, total)}
          disabled={!url || total <= 0}
          onChange={(event) => seek(event.currentTarget.valueAsNumber)}
        />
        <canvas ref={canvas} className="pointer-events-none absolute inset-0 h-full w-full" />
        {!peaks && !failure && <span className="absolute inset-0 flex items-center justify-center text-2xs text-text-3">Decoding…</span>}
      </div>
      <div aria-hidden="true" className="mt-1.5 grid grid-cols-4 font-mono text-2xs text-text-2 tabular">
        {[0, 1, 2, 3].map((i) => <span key={i}>{seconds(total * i / 4)}</span>)}
      </div>
      {failure && <p className="mt-2 text-xs text-err">The preview could not play this sound: {failure}</p>}
      {url && (
        <audio
          ref={audio}
          src={url}
          preload="auto"
          onPlay={() => setIsPlaying(true)}
          onPause={() => setIsPlaying(false)}
          onEnded={() => {
            setIsPlaying(false);
            setTime(0);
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
