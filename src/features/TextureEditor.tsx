// The texture editor: preview every mip level of an image with zoom, pan and channel views, beside the replacement built
// for it.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./media.css";
import {
  ImageIcon,
  PanelRightClose,
  PanelRightOpen,
  CircleAlert,
  Columns2,
  Download,
  ImageUp,
  Lock,
  Maximize,
  Minus,
  Plus,
  SplitSquareHorizontal,
  Square,
} from "lucide-react";
import { api, errorMessage, type TexView, type TextureInfo } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useTheme } from "../lib/useTheme.ts";
import { useApp } from "../stores/app";
import { Badge, Button, EmptyState, IconButton, cx } from "../components/ui/primitives";
import { useFront } from "../components/paneFocus";
import { OwnPicture } from "./legacy/OwnFormat";
import { fileOf, readOnly } from "./legacy/ownRules";
import { TextureFormat } from "./TextureFormat";

type Side = "current" | "replacement";
type Compare = "current" | "replacement" | "side" | "wipe";
type Background = "checker" | "black" | "white";
interface Channels {
  r: boolean;
  g: boolean;
  b: boolean;
  a: boolean;
}

/** Level pixels as fetched: tightly packed RGBA. */
interface Level {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
}

/** RGBA as shown: channels masked; one colour channel or alpha alone shows as grey; without alpha, opaque. */
function present(level: Level, ch: Channels): HTMLCanvasElement {
  const { width, height, rgba } = level;
  const out = new Uint8ClampedArray(rgba.length);
  const colours = [ch.r, ch.g, ch.b].filter(Boolean).length;
  const grey = colours === 1 && !ch.a ? (ch.r ? 0 : ch.g ? 1 : 2) : colours === 0 && ch.a ? 3 : -1;
  for (let i = 0; i < rgba.length; i += 4) {
    if (grey >= 0) {
      const v = rgba[i + grey]!;
      out[i] = v;
      out[i + 1] = v;
      out[i + 2] = v;
      out[i + 3] = 255;
    } else {
      out[i] = ch.r ? rgba[i]! : 0;
      out[i + 1] = ch.g ? rgba[i + 1]! : 0;
      out[i + 2] = ch.b ? rgba[i + 2]! : 0;
      out[i + 3] = ch.a ? rgba[i + 3]! : 255;
    }
  }
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  canvas.getContext("2d")?.putImageData(new ImageData(out, width, height), 0, 0);
  return canvas;
}

function checkerPattern(ctx: CanvasRenderingContext2D): CanvasPattern | null {
  const tile = document.createElement("canvas");
  tile.width = 16;
  tile.height = 16;
  const t = tile.getContext("2d");
  if (!t) return null;
  t.fillStyle = "#2a2a30";
  t.fillRect(0, 0, 16, 16);
  t.fillStyle = "#1d1d22";
  t.fillRect(0, 0, 8, 8);
  t.fillRect(8, 8, 8, 8);
  return ctx.createPattern(tile, "repeat");
}

/** What closing would lose, or null. */
function pendingText(i: TextureInfo): string | null {
  const made = i.replacement?.file ? `a replacement built from ${i.replacement.file}` : "this texture in another format";
  return i.replacement ? `${made} is not saved` : null;
}

export function TextureEditor({ tabKey, archiveId, entry }: { tabKey: string; archiveId: number; entry: number }) {
  const [info, setInfo] = useState<TextureInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const setAssetDoc = useApp((s) => s.setAssetDoc);
  const setPending = useApp((s) => s.setPending);
  const file = useApp((s) => s.tabs.find((t) => t.key === tabKey)?.file);

  useEffect(() => {
    let cancelled = false;
    (file ? invoke<TextureInfo>("texture_open_file", { path: file }) : api.textureOpen(archiveId, entry))
      .then((i) => {
        if (cancelled) {
          // The tab closed while the texture opened: its document has no tab to close it.
          if (!useApp.getState().tabs.some((t) => t.key === tabKey)) void api.textureClose(i.textureId).catch(() => undefined);
          return;
        }
        setInfo(i);
        setError(null);
        setAssetDoc(tabKey, i.textureId);
        setPending(tabKey, pendingText(i));
      })
      .catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [archiveId, entry, file, tabKey, setAssetDoc, setPending]);

  if (error)
    return (
      <EmptyState icon={CircleAlert} title="This texture cannot be opened">
        {error}
      </EmptyState>
    );
  if (!info) return <div className="p-6 text-sm text-text-2">Decoding…</div>;
  return <Editor tabKey={tabKey} info={info} setInfo={setInfo} />;
}

function Editor({ tabKey, info, setInfo }: { tabKey: string; info: TextureInfo; setInfo: (i: TextureInfo) => void }) {
  const toast = useApp((s) => s.toast);
  const [compare, setCompare] = useState<Compare>("current");
  const [level, setLevel] = useState(0);
  const [channels, setChannels] = useState<Channels>({ r: true, g: true, b: true, a: true });
  const [background, setBackground] = useState<Background>("checker");
  const [wipe, setWipe] = useState(0.5);
  const [busy, setBusy] = useState(false);
  const [inspect, setInspect] = useState(true);
  const [hover, setHover] = useState<{ side: Side; x: number; y: number; rgba: number[] } | null>(null);
  const viewRef = useRef<ViewHandle | null>(null);

  const replacement = info.replacement;
  const mode: Compare = replacement ? compare : "current";
  const shown: Side[] = mode === "current" ? ["current"] : mode === "replacement" ? ["replacement"] : ["current", "replacement"];
  const viewOf = (side: Side): TexView => (side === "replacement" && replacement ? replacement.view : info.current);
  const levelOf = (side: Side) => Math.min(level, viewOf(side).levels.length - 1);
  const primary = viewOf(shown[0]!);

  // Pixel cache: one entry per side and level, cleared whenever the texture behind it changes.
  const cache = useRef(new Map<string, Promise<Level>>());
  const fetchLevel = useCallback(
    (side: Side, n: number): Promise<Level> => {
      // Keyed on the backend's revision: any change to the document (here or from another action) misses the cache.
      const key = `${info.textureId}:${info.revision}:${side}:${n}`;
      let hit = cache.current.get(key);
      if (!hit) {
        const v = side === "replacement" && info.replacement ? info.replacement.view : info.current;
        const [width, height] = v.levels[n] ?? [v.width, v.height];
        hit = api.textureLevel(info.textureId, side === "replacement", n).then((rgba) => {
          if (rgba.length !== width * height * 4) throw new Error(`level ${n} holds ${rgba.length} bytes, expected ${width * height * 4}`);
          return { width, height, rgba };
        });
        hit.catch(() => cache.current.delete(key));
        cache.current.set(key, hit);
      }
      return hit;
    },
    [info],
  );

  // Applies an action's result; the pending state is set from it directly, so it is right even if the tab was left
  // while the action ran.
  const after = (next: TextureInfo, compareTo?: Compare) => {
    useApp.getState().setPending(tabKey, pendingText(next));
    cache.current.clear();
    setInfo(next);
    if (compareTo) setCompare(compareTo);
  };

  const exportPng = async () => {
    const side = shown.length === 1 ? shown[0]! : "current";
    const base = (info.title.split("\\").pop() ?? "texture").replace(/\.[^.]+$/, "");
    const n = levelOf(side);
    const file = await api.saveFile("Export level as PNG", `${base}${n > 0 ? `-mip${n}` : ""}.png`, ["png"], "PNG");
    if (!file) return;
    try {
      const size = await api.textureExport(info.textureId, side === "replacement", n, file);
      toast("ok", `Exported ${formatBytes(size)} to ${file}`);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  // Keyboard: 0 fit, 1 actual size, +/- zoom, R/G/B/A channels.
  const front = useFront();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!front()) return; // another tab is in front: its keys are not this picture's
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "SELECT" || t.tagName === "TEXTAREA")) return;
      if (document.querySelector("[role=dialog]") || e.ctrlKey || e.metaKey || e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === "0") viewRef.current?.fit();
      else if (k === "1") viewRef.current?.actual();
      else if (k === "+" || k === "=") viewRef.current?.zoomBy(1.25);
      else if (k === "-") viewRef.current?.zoomBy(0.8);
      else if (k === "r" || k === "g" || k === "b" || k === "a") setChannels((c) => ({ ...c, [k]: !c[k as keyof Channels] }));
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const levelCount = Math.max(...shown.map((s) => viewOf(s).levels.length));
  // Also in the title's tooltip: a narrow window hides them in the header (media.css).
  const stats: [string, string][] = [
    ["Container", info.container],
    ["Size", `${info.current.width}×${info.current.height}`],
    ["Levels", `${info.current.levels.length}${info.current.fileLevels < info.current.levels.length ? ` (${info.current.fileLevels} in file)` : ""}`],
  ];

  return (
    <div className="media-texture flex h-full min-h-0 flex-col">
      {/* Header */}
      <div className="media-header">
        <div className="media-file">
          <ImageIcon size={20} strokeWidth={1.6} />
          <div>
            <span className="text-2xs text-text-2">Texture</span>
            <span className="media-title" title={[info.title, ...stats.map((s) => s.join(": "))].join("\n")} data-selectable>{fileOf(info.title, "Texture")}</span>
          </div>
        </div>
        {stats.map(([label, value]) => (
          <div key={label} className="media-stat">
            <span className="text-2xs text-text-3">{label}</span>
            <span className="font-mono text-2xs text-text-0 tabular">{value}</span>
          </div>
        ))}
        <TextureFormat info={info} after={after} busy={busy} setBusy={setBusy} />
        {readOnly(info) && (
          <Badge tone="warn" title={info.readOnlyReason ?? ""}>
            <Lock size={10} className="mr-1" /> Read-only
          </Badge>
        )}
        {info.fromStaged && <Badge tone="info" title="Opened from, or saved to, the client's change list">Changed</Badge>}
        {replacement && <Badge tone="gold">Replacement not saved</Badge>}
        <div className="media-actions">
          <OwnPicture tabKey={tabKey} info={info} after={after} busy={busy} setBusy={setBusy} />
        </div>
      </div>

      {/* Toolbar */}
      <div className="media-tools" role="group" aria-label="Texture preview controls">
        <Segmented
          label="Level"
          value={String(Math.min(level, levelCount - 1))}
          options={Array.from({ length: levelCount }, (_, n) => {
            const [w, h] = primary.levels[n] ?? replacement?.view.levels[n] ?? [0, 0];
            return { value: String(n), label: String(n), title: `Level ${n}: ${w}×${h}` };
          })}
          onChange={(v) => setLevel(Number(v))}
        />
        <div className="mx-1 h-4 w-px bg-line-strong" />
        <div className="media-segments" role="group" aria-label="Channels">
          {(["r", "g", "b", "a"] as const).map((c) => (
            <button
              key={c}
              type="button"
              data-channel={c}
              aria-pressed={channels[c]}
              title={`${c === "a" ? "Alpha" : c === "r" ? "Red" : c === "g" ? "Green" : "Blue"} channel (${c.toUpperCase()})`}
              onClick={() => setChannels((s) => ({ ...s, [c]: !s[c] }))}
              className={cx(
                "h-6 w-6 rounded-sm border font-mono text-2xs font-semibold uppercase transition-colors",
                channels[c]
                  ? c === "r"
                    ? "border-err/60 bg-err/15 text-err"
                    : c === "g"
                      ? "border-ok/60 bg-ok/15 text-ok"
                      : c === "b"
                        ? "border-info/60 bg-info/15 text-info"
                        : "border-line-strong bg-bg-4 text-text-0"
                  : "border-line text-text-3 hover:text-text-1",
              )}
            >
              {c}
            </button>
          ))}
        </div>
        <Segmented
          label="Background"
          value={background}
          options={[
            { value: "checker", label: "Checker", title: "Transparent areas over a checkerboard" },
            { value: "black", label: "Black" },
            { value: "white", label: "White" },
          ]}
          onChange={(v) => setBackground(v as Background)}
        />
        {replacement && (
          <div className="media-compare">
            <div className="media-segments" role="group" aria-label="Compare">
              <IconButton icon={Square} label="Current" active={compare === "current"} onClick={() => setCompare("current")} />
              <IconButton icon={ImageUp} label="Replacement" active={compare === "replacement"} onClick={() => setCompare("replacement")} />
              <IconButton icon={Columns2} label="Side by side" active={compare === "side"} onClick={() => setCompare("side")} />
              <IconButton icon={SplitSquareHorizontal} label="Wipe" active={compare === "wipe"} onClick={() => setCompare("wipe")} />
            </div>
            {compare === "wipe" && (
              <input
                type="range"
                min={0}
                max={1}
                step={0.001}
                value={wipe}
                onChange={(e) => setWipe(Number(e.target.value))}
                aria-label="Wipe position"
                className="w-32"
              />
            )}
          </div>
        )}
        <div className="flex-1" />
        <div className="flex items-center gap-0.5" role="group" aria-label="Magnification">
          <IconButton icon={Minus} label="Zoom out (-)" onClick={() => viewRef.current?.zoomBy(0.8)} />
          <IconButton icon={Plus} label="Zoom in (+)" onClick={() => viewRef.current?.zoomBy(1.25)} />
          <IconButton icon={Maximize} label="Fit (0)" onClick={() => viewRef.current?.fit()} />
          <Button tone="ghost" onClick={() => viewRef.current?.actual()} title="Actual size (1)">1:1</Button>
        </div>
        <IconButton icon={inspect ? PanelRightClose : PanelRightOpen} label={inspect ? "Hide texture inspector" : "Show texture inspector"} aria-expanded={inspect} onClick={() => setInspect(!inspect)} />
      </div>

      <div className="flex min-h-0 flex-1">
        <View
          handle={viewRef}
          sides={shown}
          mode={mode}
          levelOf={levelOf}
          fetchLevel={fetchLevel}
          channels={channels}
          background={background}
          wipe={wipe}
          onWipe={setWipe}
          onHover={setHover}
        />
        {inspect && <SidePanel info={info} onExport={() => void exportPng()} level={levelOf("current")} onLevel={(n) => {
          if (mode === "replacement") setCompare("current");
          setLevel(n);
        }} />}
      </div>

      {/* Status */}
      <div className="media-readout flex min-h-8 shrink-0 flex-wrap items-center gap-x-4 gap-y-1 px-3 py-1 font-mono text-2xs text-text-2">
        {shown.map((s) => {
          const v = viewOf(s);
          const [w, h] = v.levels[levelOf(s)] ?? [0, 0];
          return (
            <span key={s}>
              {shown.length > 1 && <span className="text-text-3">{s === "current" ? "Current " : "Replacement "}</span>}
              {v.format} · level {levelOf(s)} · {w}×{h}
            </span>
          );
        })}
        <div className="flex-1" />
        {hover ? (
          <span className="flex items-center gap-2 tabular">
            <span aria-hidden="true" className="size-3.5 rounded-[3px] border border-line-strong" style={{ backgroundColor: `rgb(${hover.rgba.slice(0, 3).join(" ")})` }} />
            <span className="text-text-0">#{hover.rgba.map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase()}</span>
            {shown.length > 1 && <span className="text-text-3">{hover.side === "current" ? "current " : "replacement "}</span>}
            x {hover.x} y {hover.y} · RGBA {hover.rgba.join(" ")}
          </span>
        ) : (
          <span className="text-text-3">Drag to pan · wheel to zoom</span>
        )}
      </div>
    </div>
  );
}

function Segmented({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: { value: string; label: string; title?: string }[];
  onChange: (v: string) => void;
}) {
  return (
    <div className="flex items-center gap-1.5">
      {options.length <= 5 && <span className="text-2xs text-text-2">{label}</span>}
      {options.length > 5 ? (
        <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value)} className="h-8 rounded-sm border border-line-strong bg-bg-2 px-2 font-mono text-xs">
          {options.map((o) => <option key={o.value} value={o.value}>{o.title ?? o.label}</option>)}
        </select>
      ) : (
        <div className="media-segments" role="group" aria-label={label}>
          {options.map((o) => (
            <button
              key={o.value}
              type="button"
              title={o.title}
              aria-pressed={o.value === value}
              onClick={() => onChange(o.value)}
              className={cx(
                "h-6 min-w-6 rounded-xs px-2 text-xs tabular transition-colors",
                o.value === value ? "bg-bg-4 text-gold" : "text-text-2 hover:text-text-0",
              )}
            >
              {o.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function SidePanel({ info, onExport, level, onLevel }: { info: TextureInfo; level: number; onLevel: (n: number) => void; onExport: () => void }) {
  const r = info.replacement;
  return (
    <aside className="media-inspector" aria-label="Texture inspector">
      <div className="media-caption">Inspector <span className="font-mono text-2xs font-normal text-text-2">{info.container}</span></div>
      {info.readOnlyReason && <p className="text-xs leading-relaxed text-text-2">{info.readOnlyReason}</p>}
      <section>
        <h3 className="mb-2 text-2xs font-medium text-text-3">Current</h3>
        <dl className="grid grid-cols-[110px_1fr] gap-x-2 gap-y-1 text-xs">
          <dt className="text-text-2">Container</dt>
          <dd className="font-mono text-text-0">{info.container}</dd>
          <dt className="text-text-2">Format</dt>
          <dd className="font-mono text-text-0">{info.current.format}</dd>
          <dt className="text-text-2">Size</dt>
          <dd className="font-mono text-text-0 tabular">
            {info.current.width}×{info.current.height}
          </dd>
          <dt className="text-text-2">File size</dt>
          <dd className="font-mono text-text-0 tabular">{formatBytes(info.currentBytes)}</dd>
        </dl>
        <table className="mt-3 w-full font-mono text-2xs text-text-1">
          <thead>
            <tr className="text-text-3">
              <th className="text-left font-normal">Level</th>
              <th className="text-right font-normal">Size</th>
              <th className="text-right font-normal">Source</th>
            </tr>
          </thead>
          <tbody>
            {info.current.levels.map(([w, h], n) => (
              <tr key={n} className={cx("relative tabular hover:bg-bg-3", n === level && "bg-gold/10 text-gold")}>
                <td>
                  <button type="button" className="h-7 w-full cursor-pointer rounded-xs pl-2 text-left hover:underline after:absolute after:inset-0" aria-label={`Preview current level ${n}, ${w} by ${h}`} aria-pressed={n === level} onClick={() => onLevel(n)}>
                    {n}
                  </button>
                </td>
                <td className="text-right">{w}×{h}</td>
                <td className="text-right text-text-3">{n < info.current.fileLevels ? "file" : "generated"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      {r && (
        <section>
          <h3 className="mb-2 text-2xs font-medium text-gold">Replacement</h3>
          <dl className="grid grid-cols-[110px_1fr] gap-x-2 gap-y-1 text-xs">
            <dt className="text-text-2">From</dt>
            <dd className="truncate font-mono text-text-0" title={r.file}>
              {fileOf(r.file, "this texture")}
            </dd>
            <dt className="text-text-2">Source</dt>
            <dd className="font-mono text-text-0">{r.report.source}</dd>
            <dt className="text-text-2">Stored as</dt>
            <dd className="font-mono text-text-0">{r.report.format}</dd>
            <dt className="text-text-2">Size</dt>
            <dd className="font-mono text-text-0 tabular">
              {r.report.width}×{r.report.height}, {r.report.levels} levels
            </dd>
            <dt className="text-text-2">File size</dt>
            <dd className="font-mono text-text-0 tabular">
              {formatBytes(r.report.size)} (now {formatBytes(info.currentBytes)})
            </dd>
            <dt className="text-text-2">Level-0 PSNR</dt>
            <dd className="font-mono text-text-0 tabular">{r.report.psnr === null ? "—" : `${r.report.psnr.toFixed(2)} dB`}</dd>
          </dl>
          <p className="mt-2 text-xs leading-relaxed text-text-2">{r.report.reason}.</p>
          {info.warnings.map((w) => (
            <p key={w} className="mt-2 flex gap-1.5 rounded-sm border border-warn/30 bg-warn/5 p-2 text-xs leading-relaxed text-text-1">
              <CircleAlert size={13} className="mt-0.5 shrink-0 text-warn" />
              {w}
            </p>
          ))}
        </section>
      )}

      <section>
        <h3 className="mb-2 text-2xs font-medium text-text-3">Export</h3>
        <div className="flex flex-wrap gap-2">
          <Button icon={Download} onClick={() => onExport()} title="The level shown, decoded to RGBA">
            PNG
          </Button>
        </div>
        <p className="mt-2 text-2xs leading-relaxed text-text-3">
          {r ? "When both are shown, the current texture is exported. Show the replacement alone to export it." : "PNG exports the selected level."}
        </p>
      </section>
    </aside>
  );
}

// ---- the viewport ------------------------------------------------------------------------------------------------

interface ViewHandle {
  fit: () => void;
  actual: () => void;
  zoomBy: (f: number) => void;
}

function View({
  handle,
  sides,
  mode,
  levelOf,
  fetchLevel,
  channels,
  background,
  wipe,
  onWipe,
  onHover,
}: {
  handle: React.RefObject<ViewHandle | null>;
  sides: Side[];
  mode: Compare;
  levelOf: (s: Side) => number;
  fetchLevel: (s: Side, n: number) => Promise<Level>;
  channels: Channels;
  background: Background;
  wipe: number;
  onWipe: (position: number) => void;
  onHover: (h: { side: Side; x: number; y: number; rgba: number[] } | null) => void;
}) {
  const boxRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [theme] = useTheme(); // the divider lines are drawn in theme colours
  const [levels, setLevels] = useState<Partial<Record<Side, Level>>>({});
  const [loading, setLoading] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  // Zoom (screen pixels per texel of the first side) and pan (screen offset of the image centre from the pane centre).
  const [zoom, setZoom] = useState<number | null>(null);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const drag = useRef<{ x: number; y: number; px: number; py: number } | null>(null);

  const sidesKey = sides.join(",");
  const levelKey = sides.map((s) => `${s}:${levelOf(s)}`).join("|");
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    void Promise.all(sides.map((s) => fetchLevel(s, levelOf(s)).then((l) => [s, l] as const)))
      .then((pairs) => {
        if (cancelled) return;
        setLevels(Object.fromEntries(pairs));
        setFailure(null);
      })
      .catch((e) => {
        if (cancelled) return;
        setLevels({});
        setFailure(errorMessage(e));
      })
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [levelKey, fetchLevel]);

  const presented = useMemo(() => {
    const out: Partial<Record<Side, HTMLCanvasElement>> = {};
    for (const s of sides) {
      const l = levels[s];
      if (l) out[s] = present(l, channels);
    }
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [levels, channels, sidesKey]);

  useEffect(() => {
    const el = boxRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const panes = mode === "side" ? 2 : 1;
  const paneW = panes === 2 ? (size.w - 1) / 2 : size.w;
  const first = levels[sides[0]!];
  const fitZoom = first ? Math.min(16, (Math.min(paneW / first.width, size.h / first.height) || 1) * 0.92) : 1;
  const z = zoom ?? fitZoom;

  handle.current = {
    fit: () => {
      setZoom(null);
      setPan({ x: 0, y: 0 });
    },
    actual: () => setZoom(1),
    zoomBy: (f) => setZoom(Math.max(1 / 64, Math.min(64, z * f))),
  };

  // The rectangle a side is drawn in, in canvas CSS pixels.
  const rectOf = useCallback(
    (s: Side, pane: number) => {
      const l = levels[s];
      if (!l || !first) return null;
      // In wipe and side-by-side modes both sides are drawn at the first side's displayed size, so they line up.
      const w = first.width * z;
      const h = first.height * z;
      const ox = pane * (paneW + 1);
      return { x: ox + paneW / 2 - w / 2 + pan.x, y: size.h / 2 - h / 2 + pan.y, w, h, sx: l.width / w, sy: l.height / h, ox };
    },
    [levels, first, z, paneW, pan, size.h],
  );

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || size.w === 0) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(size.w * dpr);
    canvas.height = Math.round(size.h * dpr);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, size.w, size.h);
    const css = getComputedStyle(document.documentElement);
    const pattern = background === "checker" ? checkerPattern(ctx) : null;
    const drawSide = (s: Side, pane: number, clip?: (c: CanvasRenderingContext2D) => void) => {
      const r = rectOf(s, pane);
      const img = presented[s];
      if (!r || !img) return;
      ctx.save();
      ctx.beginPath();
      ctx.rect(r.ox, 0, paneW, size.h);
      ctx.clip();
      clip?.(ctx);
      ctx.fillStyle = background === "black" ? "#000" : background === "white" ? "#fff" : (pattern ?? "#222");
      ctx.fillRect(r.x, r.y, r.w, r.h);
      ctx.imageSmoothingEnabled = r.w < img.width;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(img, r.x, r.y, r.w, r.h);
      ctx.restore();
    };
    if (mode === "side") {
      drawSide("current", 0);
      drawSide("replacement", 1);
      ctx.fillStyle = css.getPropertyValue("--color-text-3").trim();
      ctx.fillRect(paneW, 0, 1, size.h);
    } else if (mode === "wipe") {
      const cut = wipe * size.w;
      drawSide("current", 0, (c) => {
        c.beginPath();
        c.rect(0, 0, cut, size.h);
        c.clip();
      });
      drawSide("replacement", 0, (c) => {
        c.beginPath();
        c.rect(cut, 0, size.w - cut, size.h);
        c.clip();
      });
      ctx.fillStyle = css.getPropertyValue("--color-gold-strong").trim();
      ctx.fillRect(cut - 0.5, 0, 1, size.h);
    } else {
      drawSide(sides[0]!, 0);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [presented, rectOf, size, background, mode, wipe, paneW, sidesKey, theme]);

  const sideAt = (x: number): { side: Side; pane: number } | null => {
    if (mode === "side") return x < paneW ? { side: "current", pane: 0 } : { side: "replacement", pane: 1 };
    if (mode === "wipe") return x < wipe * size.w ? { side: "current", pane: 0 } : { side: "replacement", pane: 0 };
    return { side: sides[0]!, pane: 0 };
  };

  const onMove = (e: React.PointerEvent) => {
    const box = boxRef.current?.getBoundingClientRect();
    if (!box) return;
    const x = e.clientX - box.left;
    const y = e.clientY - box.top;
    if (drag.current) {
      setPan({ x: drag.current.px + (e.clientX - drag.current.x), y: drag.current.py + (e.clientY - drag.current.y) });
      return;
    }
    const at = sideAt(x);
    const r = at && rectOf(at.side, at.pane);
    const l = at && levels[at.side];
    if (!at || !r || !l) return onHover(null);
    const tx = Math.floor((x - r.x) * r.sx);
    const ty = Math.floor((y - r.y) * r.sy);
    if (tx < 0 || ty < 0 || tx >= l.width || ty >= l.height) return onHover(null);
    const i = (ty * l.width + tx) * 4;
    onHover({ side: at.side, x: tx, y: ty, rgba: [l.rgba[i]!, l.rgba[i + 1]!, l.rgba[i + 2]!, l.rgba[i + 3]!] });
  };

  const onWheel = (e: React.WheelEvent) => {
    const box = boxRef.current?.getBoundingClientRect();
    if (!box) return;
    const f = e.deltaY < 0 ? 1.15 : 1 / 1.15;
    const next = Math.max(1 / 64, Math.min(64, z * f));
    // Keep the point under the cursor still.
    const at = sideAt(e.clientX - box.left);
    const pane = at?.pane ?? 0;
    const cx = e.clientX - box.left - (pane * (paneW + 1) + paneW / 2);
    const cy = e.clientY - box.top - size.h / 2;
    const k = next / z;
    setPan((p) => ({ x: cx - (cx - p.x) * k, y: cy - (cy - p.y) * k }));
    setZoom(next);
  };

  return (
    <div
      ref={boxRef}
      className="texture-field relative min-w-0 flex-1 cursor-grab overflow-hidden active:cursor-grabbing"
      onPointerDown={(e) => {
        (e.target as HTMLElement).setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y };
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onPointerMove={onMove}
      onPointerLeave={() => onHover(null)}
      onWheel={onWheel}
      onDoubleClick={() => handle.current?.fit()}
    >
      <canvas ref={canvasRef} className="absolute inset-0 h-full w-full" />
      {failure && (
        <div className="absolute inset-0 flex items-center justify-center p-6">
          <div className="max-w-md rounded-md border border-err/40 bg-bg-1 px-4 py-3 text-sm text-text-1">
            <div className="mb-1 font-medium text-err">This level could not be decoded</div>
            {failure}
          </div>
        </div>
      )}
      {mode === "side" && (
        <>
          <span className="pointer-events-none absolute top-2 left-2 rounded-sm bg-bg-1/80 px-1.5 py-0.5 text-2xs text-text-2">Current</span>
          <span className="pointer-events-none absolute top-2 rounded-sm bg-bg-1/80 px-1.5 py-0.5 text-2xs text-gold" style={{ left: paneW + 9 }}>
            Replacement
          </span>
        </>
      )}
      {mode === "wipe" && (
        <>
          <div
            aria-hidden="true"
            title="Drag to compare. Double-click to centre."
            className="absolute inset-y-0 flex w-5 touch-none items-center justify-center cursor-ew-resize"
            style={{ left: `clamp(0px, calc(${wipe * 100}% - 10px), 100% - 20px)` }}
            onPointerDown={(e) => {
              e.stopPropagation();
              onHover(null);
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => {
              e.stopPropagation();
              if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
              const box = boxRef.current?.getBoundingClientRect();
              if (box?.width) onWipe(Math.min(1, Math.max(0, (e.clientX - box.left) / box.width)));
            }}
            onDoubleClick={(e) => { e.stopPropagation(); onWipe(0.5); }}
          >
            <span className="studio-hud pointer-events-none flex h-10 w-5 items-center justify-center rounded-sm text-gold">
              <SplitSquareHorizontal size={14} />
            </span>
          </div>
          <span className="pointer-events-none absolute top-2 left-2 rounded-sm bg-bg-1/80 px-1.5 py-0.5 text-2xs text-text-2">Current</span>
          <span className="pointer-events-none absolute top-2 right-2 rounded-sm bg-bg-1/80 px-1.5 py-0.5 text-2xs text-gold">Replacement</span>
        </>
      )}
      <span className="studio-hud pointer-events-none absolute right-3 bottom-3 rounded-sm px-2 py-1 font-mono text-2xs text-text-1 tabular">
        {loading ? "decoding…" : `${Math.round(z * 1000) / 10}%`}
      </span>
    </div>
  );
}
