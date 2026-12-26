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
  Layers2,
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
import { HistogramPanel, LevelList, PixelInspector } from "./texture/PixelInspector";
import { hexOf, levelName, moved as movedPin } from "./texture/pixels";
import { BaseRead, WipeHandle } from "./texture/BaseCompare";
import { baseShown } from "./texture/baseRules.ts";
import { AtlasCell } from "./texture/AtlasCell";
import { cellAt, cellFile, cellShare, gridOf, levelRect, type Cell } from "./texture/atlasRules.ts";
import { greyOf, planeSuffix, planeWords, planesOf, type Channels } from "./texture/planeRules.ts";

/** "base" is the current picture's level 0, shown beside one of its lower levels (v31 TEX-003). */
type Side = "current" | "replacement" | "base";
/** A pixel that is read: of one side, in that side's level on screen. */
type Read = { side: Side; x: number; y: number };
type Compare = "current" | "replacement" | "side" | "wipe" | "base";
/** The two pictures a divider stands between, left and right. */
const DIVIDED: Partial<Record<Compare, readonly [Side, Side]>> = { wipe: ["current", "replacement"], base: ["base", "current"] };
/** What stands behind the picture where it is clear: "canvas" is the page's own surface, with nothing drawn. */
type Background = "checker" | "canvas" | "black" | "white";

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
  const grey = greyOf(ch);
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

/** What an export's message adds when not all four channels were shown. */
const said = (ch: Channels): string => (planeWords(ch) ? `, ${planeWords(ch)}` : "");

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
  // A pixel kept while the pointer moves (a click on the picture, or P): the inspector reads it and not the pointer.
  const [pin, setPin] = useState<Read | null>(null);
  const viewRef = useRef<ViewHandle | null>(null);

  const replacement = info.replacement;
  // Against the base, the current picture's base level stands beside the lower level chosen; the base itself has
  // nothing to stand against.
  const mode: Compare = compare === "base" ? (baseShown(true, level) ? "base" : "current") : replacement ? compare : "current";
  // A pinned pixel is of one level of one picture: another level, another comparison or a changed texture lets it go.
  useEffect(() => setPin(null), [level, mode, info.revision]);
  // So is what the pointer last read: its numbers are of the level and side it was over.
  useEffect(() => setHover(null), [level, mode, info.revision]);
  const shown: Side[] = mode === "current" ? ["current"] : mode === "replacement" ? ["replacement"] : mode === "base" ? ["base", "current"] : ["current", "replacement"];
  const viewOf = (side: Side): TexView => (side === "replacement" && replacement ? replacement.view : info.current);
  const levelOf = (side: Side) => (side === "base" ? 0 : Math.min(level, viewOf(side).levels.length - 1));
  /** A side's name where two are shown. */
  const nameOf = (side: Side): string => (side === "base" ? "Base" : side === "replacement" ? "Replacement" : mode === "base" ? levelName(levelOf("current")) : "Current");
  // Choosing the base ends a comparison with it; a level chosen while the replacement alone is shown is the current's.
  const pickLevel = (n: number) => {
    if (compare === "base" ? n === 0 : mode === "replacement") setCompare("current");
    setLevel(n);
  };
  const primary = viewOf(shown[0]!);

  // Pixel cache: one entry per side and level, cleared whenever the texture behind it changes.
  const cache = useRef(new Map<string, Promise<Level>>());
  const fetchLevel = useCallback(
    (side: Side, n: number): Promise<Level> => {
      // Keyed on the backend's revision: any change to the document (here or from another action) misses the cache.
      // The base is a level of the current picture: one entry, whichever side asks for it.
      const key = `${info.textureId}:${info.revision}:${side === "base" ? "current" : side}:${n}`;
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

  // The levels on screen, for the inspector and the histogram: the same pixels the view draws (one cache).
  const [data, setData] = useState<Partial<Record<Side, Level>>>({});
  const shownKey = shown.map((s) => `${s}:${levelOf(s)}`).join("|");
  useEffect(() => {
    let live = true;
    void Promise.all(shown.map((s) => fetchLevel(s, levelOf(s)).then((l) => [s, l] as const))).then(
      (pairs) => live && setData(Object.fromEntries(pairs)),
      () => live && setData({}), // the view says why a level does not decode
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shownKey, fetchLevel]);
  const read: Read | null = pin ?? (hover ? { side: hover.side, x: hover.x, y: hover.y } : null);
  const readSide = read?.side ?? shown[0]!;
  const fetchCurrent = useCallback((n: number) => fetchLevel("current", n), [fetchLevel]);

  // An icon sheet's cells (v31 TEX-007): how the game cuts the sheet is the engine's word (`atlasColumns`), never
  // read from the picture. A cell is read while the current picture stands alone, from the pixel read.
  const { width: baseW, height: baseH } = info.current;
  const grid = useMemo(() => gridOf(info.atlasColumns, { width: baseW, height: baseH }), [info.atlasColumns, baseW, baseH]);
  const [levelW, levelH] = info.current.levels[levelOf("current")] ?? [baseW, baseH];
  const cell = grid && mode === "current" && read ? cellAt(grid, { width: baseW, height: baseH }, { width: levelW, height: levelH }, read.x, read.y) : null;
  const cellIndex = cell?.index ?? null;
  const mark = useMemo(() => (grid && cell ? cellShare(grid, cell) : null), [grid, cellIndex]); // eslint-disable-line react-hooks/exhaustive-deps
  const saveCell = async (c: Cell) => {
    const n = levelOf("current");
    const part = grid && levelRect(grid, { width: levelW, height: levelH }, c);
    if (!part) return;
    // The channels are those shown when the save was asked for, as the level and the cell are.
    const ch = channels;
    try {
      // The file window is asked inside the try: one that cannot open is said, not passed over.
      const file = await api.saveFile(`Save cell ${c.index} as a PNG`, cellFile(info.title, c, n).replace(/\.png$/, `${planeSuffix(ch)}.png`), ["png"], "PNG");
      if (!file) return;
      const size = await api.textureExport(info.textureId, false, n, file, part, planesOf(ch));
      toast("ok", `Saved cell ${c.index}, ${part[2]} × ${part[3]} (${formatBytes(size)})${said(ch)}, to ${file}`);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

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
    const base = (info.title.split(/[\\/]/).pop() ?? "texture").replace(/\.[^.]+$/, "");
    const n = levelOf(side);
    // The picture exported is the level as it is shown: a channel alone is its grey plane (v31 TEX-006).
    const ch = channels;
    try {
      const file = await api.saveFile("Export level as PNG", `${base}${n > 0 ? `-mip${n}` : ""}${planeSuffix(ch)}.png`, ["png"], "PNG");
      if (!file) return;
      const size = await api.textureExport(info.textureId, side === "replacement", n, file, null, planesOf(ch));
      toast("ok", `Exported ${formatBytes(size)}${said(ch)} to ${file}`);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  // Keyboard: 0 fit, 1 actual size, +/- zoom, R/G/B/A channels, P pins the pixel under the pointer or lets it go.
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
      else if (k === "p") viewRef.current?.togglePin();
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
        {info.fromStaged && <Badge tone="info" title="This is the copy in the client's change list, not yet written into the client's own files. Save on the client's page writes it there">In the change list</Badge>}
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
          onChange={(v) => (compare === "base" ? pickLevel(Number(v)) : setLevel(Number(v)))}
        />
        {info.current.levels.length > 1 && (
          <IconButton
            icon={Layers2}
            data-base-compare
            label={level > 0 ? `Compare ${levelName(levelOf("current"))} with the base under one divider` : "Compare a lower level with the base: choose a level first"}
            aria-pressed={mode === "base"}
            aria-disabled={level === 0 || undefined}
            active={mode === "base"}
            className={level === 0 ? "cursor-not-allowed text-text-3 hover:bg-transparent hover:text-text-3" : undefined}
            onClick={() => level > 0 && setCompare(compare === "base" ? "current" : "base")}
          />
        )}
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
            { value: "canvas", label: "Canvas", title: "Transparent areas over the page itself, with nothing drawn behind" },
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
          names={shown.map((s) => (mode === "base" ? `${nameOf(s)} · ${(viewOf(s).levels[levelOf(s)] ?? [0, 0]).join(" × ")}` : nameOf(s)))}
          onHover={setHover}
          pin={pin}
          onPin={setPin}
          mark={mark}
        />
        {inspect && (
          <SidePanel
            info={info}
            onExport={() => void exportPng()}
            level={levelOf("current")}
            onLevel={pickLevel}
            fetchCurrent={fetchCurrent}
            pixels={
              <>
                <PixelInspector
                  level={data[readSide] ?? null}
                  at={read}
                  pinned={pin !== null}
                  onUnpin={() => setPin(null)}
                  caption={`${shown.length > 1 && mode !== "base" ? `${nameOf(readSide)} · ` : ""}${levelName(levelOf(readSide))} · ${viewOf(readSide).format} decoded to RGBA, 8 bits a channel`}
                />
                {grid && mode === "current" && (
                  <AtlasCell grid={grid} cell={cell} pinned={pin !== null} level={{ width: levelW, height: levelH }} levelName={levelName(levelOf("current"))} onSave={(c) => void saveCell(c)} />
                )}
                {/* Against the base the counts stay those of the level chosen, not of the base beside it. */}
                <HistogramPanel level={data[mode === "base" ? "current" : shown[0]!] ?? null} />
              </>
            }
          />
        )}
      </div>

      {/* Status */}
      <div className="media-readout flex min-h-8 shrink-0 flex-wrap items-center gap-x-4 gap-y-1 px-3 py-1 font-mono text-2xs text-text-2">
        {shown.map((s) => {
          const v = viewOf(s);
          const [w, h] = v.levels[levelOf(s)] ?? [0, 0];
          return (
            <span key={s}>
              {shown.length > 1 && <span className="text-text-3">{nameOf(s)} </span>}
              {v.format} · level {levelOf(s)} · {w}×{h}
            </span>
          );
        })}
        <div className="flex-1" />
        {mode === "base" && (pin ?? hover) ? (
          <BaseRead at={(pin ?? hover)!} base={data.base ?? null} lower={data.current ?? null} lowerName={levelName(levelOf("current"))} />
        ) : hover ? (
          <span className="flex items-center gap-2 tabular">
            <span aria-hidden="true" className="size-3.5 rounded-xs border border-line-strong" style={{ backgroundColor: `rgb(${hover.rgba.slice(0, 3).join(" ")})` }} />
            <span className="text-text-0">{hexOf(hover.rgba)}</span>
            {shown.length > 1 && <span className="text-text-3">{nameOf(hover.side).toLowerCase()} </span>}
            x {hover.x} y {hover.y} · RGBA {hover.rgba.join(" ")}
          </span>
        ) : (
          <span className="text-text-3">Click to pin · drag to pan · wheel to zoom</span>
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

function SidePanel({ info, onExport, level, onLevel, fetchCurrent, pixels }: { info: TextureInfo; level: number; onLevel: (n: number) => void; onExport: () => void; fetchCurrent: (n: number) => Promise<Level>; pixels: React.ReactNode }) {
  const r = info.replacement;
  return (
    <aside className="media-inspector" aria-label="Texture inspector">
      <div className="media-caption">Inspector <span className="font-mono text-2xs font-normal text-text-2">{info.container}</span></div>
      {info.readOnlyReason && <p className="text-xs leading-relaxed text-text-2">{info.readOnlyReason}</p>}
      {pixels}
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
        <h3 className="mt-4 mb-1.5! flex items-baseline justify-between">
          Levels <span className="font-mono text-2xs font-normal text-text-3 tabular">{info.current.levels.length}</span>
        </h3>
        <LevelList levels={info.current.levels} fileLevels={info.current.fileLevels} level={level} onLevel={onLevel} fetch={fetchCurrent} />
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
          {r ? "When both are shown, the current texture is exported. Show the replacement alone to export it." : "PNG exports the selected level with the channels shown: one channel alone is exported as its grey plane."}
        </p>
      </section>
    </aside>
  );
}

// ---- the viewport ------------------------------------------------------------------------------------------------

/** From this many screen pixels a texture pixel, the view draws a grid between them. */
const GRID_FROM = 12;
/** How wide the line round an icon sheet's cell is drawn, in screen pixels. */
const CELL_LINE = 2;

interface ViewHandle {
  fit: () => void;
  actual: () => void;
  zoomBy: (f: number) => void;
  /** Pins the pixel under the pointer (with no pointer over the picture, the one in its middle), or lets the pin go. */
  togglePin: () => void;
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
  names,
  onHover,
  pin,
  onPin,
  mark,
}: {
  /** The name of each side shown, in the order of `sides`. */
  names: string[];
  /** A part of the one picture shown to outline (an icon sheet's cell), as shares of its width and height. */
  mark: { x: number; y: number; w: number; h: number } | null;
  pin: Read | null;
  onPin: (at: Read | null) => void;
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
  // The pixel last under the pointer: P pins it.
  const under = useRef<Read | null>(null);

  const sidesKey = sides.join(",");
  const levelKey = sides.map((s) => `${s}:${levelOf(s)}`).join("|");
  useEffect(() => {
    let cancelled = false;
    under.current = null; // a place of another level, or of a side that is gone, is no place of this one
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

  const divided = DIVIDED[mode];
  const panes = mode === "side" ? 2 : 1;
  const paneW = panes === 2 ? (size.w - 1) / 2 : size.w;
  // The picture's size on screen is measured in pixels of the level chosen, also beside its base: turning the
  // comparison on or off then leaves the picture as large as it was.
  const first = levels[mode === "base" ? "current" : sides[0]!];
  const fitZoom = first ? Math.min(16, (Math.min(paneW / first.width, size.h / first.height) || 1) * 0.92) : 1;
  const z = zoom ?? fitZoom;

  handle.current = {
    fit: () => {
      setZoom(null);
      setPan({ x: 0, y: 0 });
    },
    actual: () => setZoom(1),
    zoomBy: (f) => setZoom(Math.max(1 / 64, Math.min(64, z * f))),
    togglePin: () => {
      if (pin) return onPin(null);
      // While another level is being read, the pixels at hand are the level before's: no place is taken from them.
      if (loading) return;
      const side = sides[0]!;
      const l = levels[side];
      // What the pointer was last over counts only while that side is still shown.
      const at = (under.current && sides.includes(under.current.side) ? under.current : null) ?? (l ?{ side, x: Math.floor(l.width / 2), y: Math.floor(l.height / 2) } : null);
      if (at) onPin(at);
    },
  };

  // The rectangle a side is drawn in, in canvas CSS pixels.
  const rectOf = useCallback(
    (s: Side, pane: number) => {
      const l = levels[s];
      if (!l || !first) return null;
      // Where two sides are shown, both are drawn at one displayed size, so a place of the picture is at one place
      // of the window on either side.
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
      if (background !== "canvas") {
        ctx.fillStyle = background === "black" ? "#000" : background === "white" ? "#fff" : (pattern ?? "#222");
        ctx.fillRect(r.x, r.y, r.w, r.h);
      }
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
    } else if (divided) {
      const cut = wipe * size.w;
      drawSide(divided[0], 0, (c) => {
        c.beginPath();
        c.rect(0, 0, cut, size.h);
        c.clip();
      });
      drawSide(divided[1], 0, (c) => {
        c.beginPath();
        c.rect(cut, 0, size.w - cut, size.h);
        c.clip();
      });
      ctx.fillStyle = css.getPropertyValue("--color-gold-strong").trim();
      ctx.fillRect(cut - 0.5, 0, 1, size.h);
    } else {
      drawSide(sides[0]!, 0);
    }
    // A grid between the pixels once each is large enough to count (v31 TEX-005): part of the view, never of an
    // export, which is made by the studio from the level itself.
    if (!divided) {
      for (const [s, pane] of mode === "side" ? ([["current", 0], ["replacement", 1]] as const) : ([[sides[0]!, 0]] as const)) {
        const r = rectOf(s, pane);
        const l = levels[s];
        if (!r || !l) continue;
        const cw = r.w / l.width, ch = r.h / l.height;
        if (Math.min(cw, ch) < GRID_FROM) continue;
        ctx.save();
        ctx.beginPath();
        ctx.rect(Math.max(r.ox, r.x), Math.max(0, r.y), Math.min(paneW, r.w), Math.min(size.h, r.h));
        ctx.clip();
        ctx.beginPath();
        for (let x = Math.max(1, Math.ceil((r.ox - r.x) / cw)); x < l.width && r.x + x * cw < r.ox + paneW; x++) {
          const at = Math.round(r.x + x * cw) + 0.5;
          ctx.moveTo(at, r.y);
          ctx.lineTo(at, r.y + r.h);
        }
        for (let y = Math.max(1, Math.ceil(-r.y / ch)); y < l.height && r.y + y * ch < size.h; y++) {
          const at = Math.round(r.y + y * ch) + 0.5;
          ctx.moveTo(r.x, at);
          ctx.lineTo(r.x + r.w, at);
        }
        ctx.strokeStyle = "rgb(128 128 128 / 0.35)";
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.restore();
      }
    }
    // The pinned pixel: its own square outlined when a pixel is large enough to see, else a ring round it. Light
    // over dark, so it shows on any colour.
    const pr = pin && sides.includes(pin.side) ? rectOf(pin.side, mode === "side" && pin.side === "replacement" ? 1 : 0) : null;
    if (pin && pr) {
      const cell = 1 / pr.sx;
      const px = pr.x + pin.x * cell, py = pr.y + pin.y * (1 / pr.sy);
      ctx.save();
      ctx.beginPath();
      ctx.rect(pr.ox, 0, paneW, size.h);
      ctx.clip();
      ctx.lineWidth = 1;
      if (cell >= 7) {
        ctx.strokeStyle = "#000";
        ctx.strokeRect(px - 0.5, py - 0.5, cell + 1, cell + 1);
        ctx.strokeStyle = "#fff";
        ctx.strokeRect(px + 0.5, py + 0.5, cell - 1, cell - 1);
      } else {
        for (const [radius, colour] of [[7, "#000"], [6, "#fff"]] as const) {
          ctx.beginPath();
          ctx.arc(px + cell / 2, py + cell / 2, radius, 0, Math.PI * 2);
          ctx.strokeStyle = colour;
          ctx.stroke();
        }
      }
      ctx.restore();
    }
    // An icon sheet's cell round the pixel read: a line of the view, like the grid, never of an export.
    const mr = mark && sides.length === 1 ? rectOf(sides[0]!, 0) : null;
    if (mark && mr) {
      ctx.save();
      ctx.lineWidth = CELL_LINE;
      ctx.strokeStyle = css.getPropertyValue("--color-gold-strong").trim();
      ctx.strokeRect(Math.round(mr.x + mark.x * mr.w) + 0.5, Math.round(mr.y + mark.y * mr.h) + 0.5, Math.round(mark.w * mr.w) - 1, Math.round(mark.h * mr.h) - 1);
      ctx.restore();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [presented, rectOf, size, background, mode, wipe, paneW, sidesKey, theme, pin, mark]);

  const sideAt = (x: number): { side: Side; pane: number } | null => {
    if (mode === "side") return x < paneW ? { side: "current", pane: 0 } : { side: "replacement", pane: 1 };
    if (divided) return { side: divided[x < wipe * size.w ? 0 : 1], pane: 0 };
    return { side: sides[0]!, pane: 0 };
  };

  /** The pixel of the picture at a place in the window, with its values; null off the picture. */
  const texelAt = (clientX: number, clientY: number): { side: Side; x: number; y: number; rgba: number[] } | null => {
    const box = boxRef.current?.getBoundingClientRect();
    // While another level is being read the picture on screen is still the one before: a place read from it would
    // be taken for a place of the level asked for (a pin, a cell), so nothing is read until it is there.
    if (!box || loading) return null;
    const x = clientX - box.left;
    const y = clientY - box.top;
    const at = sideAt(x);
    const r = at && rectOf(at.side, at.pane);
    const l = at && levels[at.side];
    if (!at || !r || !l) return null;
    const tx = Math.floor((x - r.x) * r.sx);
    const ty = Math.floor((y - r.y) * r.sy);
    if (tx < 0 || ty < 0 || tx >= l.width || ty >= l.height) return null;
    const i = (ty * l.width + tx) * 4;
    return { side: at.side, x: tx, y: ty, rgba: [l.rgba[i]!, l.rgba[i + 1]!, l.rgba[i + 2]!, l.rgba[i + 3]!] };
  };

  const onMove = (e: React.PointerEvent) => {
    if (drag.current) {
      setPan({ x: drag.current.px + (e.clientX - drag.current.x), y: drag.current.py + (e.clientY - drag.current.y) });
      return;
    }
    const at = texelAt(e.clientX, e.clientY);
    under.current = at && { side: at.side, x: at.x, y: at.y };
    onHover(at);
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
      // The keyboard reaches the picture: P pins the pixel in its middle, the arrow keys move the pin.
      tabIndex={0}
      role="group"
      aria-label={`The picture${pin ? `: the pixel at x ${pin.x}, y ${pin.y} is pinned; the arrow keys move it, Shift by eight, Space or P lets it go` : ": drag to move it, the wheel to zoom, a click or P to pin a pixel"}`}
      onKeyDown={(e) => {
        // Space on the picture lets the pin go (v31 TEX-005); with no pin it is no key of the picture's.
        if (e.key === " " && pin && !e.ctrlKey && !e.altKey && !e.metaKey) return void (e.preventDefault(), e.stopPropagation(), onPin(null));
        const step = e.shiftKey ? 8 : 1;
        const by = e.key === "ArrowLeft" ? [-step, 0] : e.key === "ArrowRight" ? [step, 0] : e.key === "ArrowUp" ? [0, -step] : e.key === "ArrowDown" ? [0, step] : null;
        const l = pin && levels[pin.side];
        if (!by || !pin || !l || e.ctrlKey || e.altKey || e.metaKey) return;
        e.preventDefault();
        e.stopPropagation();
        onPin({ side: pin.side, ...movedPin(l, pin.x, pin.y, by[0]!, by[1]!) });
      }}
      onPointerDown={(e) => {
        (e.target as HTMLElement).setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y };
      }}
      onPointerUp={(e) => {
        const from = drag.current;
        drag.current = null;
        // A press that did not move the picture is a click: it pins the pixel under it, and on the pinned one lets go.
        if (!from || e.button !== 0 || Math.abs(e.clientX - from.x) > 3 || Math.abs(e.clientY - from.y) > 3) return;
        const at = texelAt(e.clientX, e.clientY);
        if (!at) return;
        onPin(pin && pin.side === at.side && pin.x === at.x && pin.y === at.y ? null : { side: at.side, x: at.x, y: at.y });
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onPointerMove={onMove}
      onPointerLeave={() => {
        under.current = null;
        onHover(null);
      }}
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
      {divided && (
        <>
          <WipeHandle at={wipe} onAt={onWipe} left={names[0] ?? ""} right={names[1] ?? ""} box={() => boxRef.current?.getBoundingClientRect()} onGrab={() => void ((under.current = null), onHover(null))} />
          <span data-side-name="0" className="pointer-events-none absolute top-2 left-2 rounded-sm bg-bg-1/80 px-1.5 py-0.5 text-2xs text-text-2">{names[0]}</span>
          <span data-side-name="1" className="pointer-events-none absolute top-2 right-2 rounded-sm bg-bg-1/80 px-1.5 py-0.5 text-2xs text-gold">{names[1]}</span>
        </>
      )}
      <span className="studio-hud pointer-events-none absolute right-3 bottom-3 rounded-sm px-2 py-1 font-mono text-2xs text-text-1 tabular">
        {loading ? "decoding…" : `${Math.round(z * 1000) / 10}%`}
      </span>
    </div>
  );
}
