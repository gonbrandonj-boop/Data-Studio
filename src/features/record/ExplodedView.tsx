// The exploded view (Direction D v31, `viewport11.jsx`): the model's parts drawn apart in a room of their own, so
// each can be seen, chosen and looked at alone. Only the drawing moves: nothing is read or written, and the model
// on the stage behind is as it was. Where the parts go is explodeRules.ts.

import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import { ArrowLeft, Box, ChevronsLeftRight, ChevronsRightLeft, Circle, Component, Focus, Grid3x3, Layers, Orbit, Scan, Tags, X } from "lucide-react";
import { ModelViewport, type ViewMesh, type ViewportHandle } from "../../components/ModelViewport";
import { cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { lessMotion } from "../../lib/motion.ts";
import type { StageLook } from "./StageNav";
import { PartLabels } from "./StageParts";
import { labelName } from "./partLabelRules.ts";
import { apartAt, boxOf, choosePart, clampSpread, dragSpread, partOffsets, roomKey, SLID, SPREAD_FIRST, STYLES, toggleSpread, TWEEN_MS, tweenAt, zoomBy, type RoomStyle } from "./explodeRules.ts";

const STYLE_ICON = { Material: Box, Clay: Circle, Wireframe: Grid3x3 } as const;
const NONE: ReadonlySet<number> = new Set();
/** With more parts than this, a part's button in the strip has no picture before its name. */
const CROWD = 5;
/** The digit that chooses a part from the picture (the first nine have one). */
const digitOf = (i: number) => i < 9 && <kbd className="shrink-0 rounded-xs border border-line bg-bg-2 px-1.5 font-mono text-2xs text-text-2 [@media(max-width:950px)]:hidden">{i + 1}</kbd>;
/** The dial behind the model: two rings, thirty-six ticks (longer at each quarter) and a cross (`viewport11.jsx:203-205`). */
const TICKS = Array.from({ length: 36 }, (_, i) => {
  const a = (i * Math.PI) / 18, long = i % 9 === 0 ? 18 : 7;
  return [300 + Math.sin(a) * 286, 300 - Math.cos(a) * 286, 300 + Math.sin(a) * (286 - long), 300 - Math.cos(a) * (286 - long)].map((v) => v.toFixed(1));
});
const TOOL = "inline-flex h-7 items-center gap-1.5 rounded-sm px-2 text-xs text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0 aria-pressed:bg-bg-4 aria-pressed:text-gold aria-disabled:cursor-not-allowed aria-disabled:opacity-45 aria-disabled:hover:bg-transparent";

export function ExplodedView({ meshes, name, file, onClose }: { meshes: ViewMesh[]; /** The row's name. */ name: string; /** The model's file, as the stage names it. */ file: string | null; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const view = useRef<ViewportHandle | null>(null);
  const told = useRef(new Set<() => void>());
  const look = useMemo<StageLook>(() => ({ view, drawn: (f) => (told.current.add(f), () => void told.current.delete(f)) }), []);
  const [spread, setSpread] = useState(SPREAD_FIRST);
  const [chosen, setChosen] = useState<{ part: number | null; alone: boolean }>({ part: null, alone: false });
  const [labels, setLabels] = useState(true);
  const [style, setStyle] = useState<RoomStyle>("Material");
  const [zoom, setZoom] = useState(100);
  const [over, setOver] = useState(false);
  const [dragging, setDragging] = useState(false);
  // Where the parts go is measured once for a model: a motion that plays moves their points, and the parts would
  // wander if it were measured again with every frame.
  const shape = meshes.map((m) => `${m.name}:${m.positions.length}`).join("|");
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const parts = useMemo(() => meshes.map((m, i) => ({ file: m.name, name: labelName(m.name, i), triangles: Math.floor(m.indices.length / 3), texture: m.texture ? `${m.texture.width} × ${m.texture.height}` : null })), [shape]);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const offsets = useMemo(() => partOffsets(meshes.map((m) => boxOf(m.positions))), [shape]);
  const names = useMemo(() => parts.map((p) => p.file), [parts]);
  // The camera is put where it shows the parts at their furthest, so they stay in the picture at every separation;
  // a part alone is framed where it is. `full` lasts for the one drawing in which the camera is put.
  const [frame, setFrame] = useState({ n: 0, full: true });
  const reframe = useCallback(() => setFrame((f) => ({ n: f.n + 1, full: true })), []);
  useEffect(() => void (frame.full && setFrame((f) => ({ ...f, full: false }))), [frame]);
  const alone = chosen.alone && chosen.part !== null;
  const apart = useMemo(() => apartAt(offsets, frame.full && !alone ? 100 : spread), [offsets, spread, frame.full, alone]);
  const hidden = useMemo(() => (alone ? new Set(parts.map((_, i) => i).filter((i) => i !== chosen.part)) : NONE), [alone, chosen.part, parts]);
  // A part alone, another part alone, all of them again: framed anew once the view shows them so.
  const framedFor = alone ? chosen.part : null;
  useEffect(() => reframe(), [framedFor, shape, reframe]);
  const options = useMemo(() => ({ wireframe: style === "Wireframe", grid: false, textured: style === "Material", doubleSided: true }), [style]);

  // "Assemble" and "Separate" glide; the slider and a drag do not.
  const gliding = useRef(0);
  const at = useRef(spread);
  at.current = spread;
  const still = () => (cancelAnimationFrame(gliding.current), (gliding.current = 0));
  const glide = (to: number) => {
    still();
    if (lessMotion()) return setSpread(to);
    const from = at.current, began = performance.now();
    const step = (now: number) => {
      setSpread(tweenAt(from, to, now - began));
      gliding.current = now - began >= TWEEN_MS ? 0 : requestAnimationFrame(step);
    };
    gliding.current = requestAnimationFrame(step);
  };
  useEffect(() => () => void still(), []);
  const slide = (to: number) => (still(), setSpread(clampSpread(to)));
  const choose = (part: number) => setChosen((now) => choosePart(now, part));
  // The slider is off while a part is alone, and a control that goes off under the keyboard drops it: the picture
  // takes it first.
  const isolate = () => chosen.part !== null && (document.activeElement instanceof HTMLInputElement && stage.current?.focus({ preventScroll: true }), setChosen((now) => ({ ...now, alone: !now.alone })));
  // A double press on the picture frames the parts as "Frame assembly" does; the view's own (a fit at the separation
  // of the moment, and the model turning again) never runs here.
  const onDouble = (e: MouseEvent<HTMLDivElement>) => void ((e.target as HTMLElement).closest("button") || (e.stopPropagation(), reframe()));

  // A press on a part is the part's: let go where it was pressed it chooses the part, dragged it draws the parts
  // nearer or further. It never reaches the view under it, whose own drag goes round the model.
  const drag = useRef<{ id: number; x: number; y: number; from: number; part: number; slid: boolean } | null>(null);
  const undo = () => {
    const d = drag.current;
    if (!d) return false;
    drag.current = null;
    setDragging(false);
    setSpread(d.from);
    return true;
  };
  const onDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || alone || (e.target as HTMLElement).closest("button")) return;
    const hit = view.current?.pick(e.clientX, e.clientY);
    if (!hit) return;
    e.stopPropagation();
    still();
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, from: at.current, part: hit.part, slid: false };
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.focus({ preventScroll: true });
    setDragging(true);
  };
  const hover = useRef(0);
  const onMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (d && d.id === e.pointerId) {
      if (!d.slid && Math.hypot(e.clientX - d.x, e.clientY - d.y) < SLID) return;
      d.slid = true;
      return setSpread(dragSpread(d.from, e.clientX - d.x, e.shiftKey));
    }
    if (alone || e.buttons || hover.current) return;
    const x = e.clientX, y = e.clientY, on = !(e.target as HTMLElement).closest("button");
    hover.current = requestAnimationFrame(() => ((hover.current = 0), setOver(on && Boolean(view.current?.pick(x, y)))));
  };
  const onUp = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    drag.current = null;
    setDragging(false);
    if (!d.slid) choose(d.part);
  };
  useEffect(() => () => cancelAnimationFrame(hover.current), []);

  // Escape undoes one thing at a time: a drag, then a part alone, then the room.
  const escape = useRef(() => {});
  escape.current = () => void (undo() || (alone ? setChosen((now) => ({ ...now, alone: false })) : onClose()));
  const onEscape = useCallback(() => escape.current(), []);
  useFocusTrap(box, onEscape);
  // The picture has the keyboard as the room opens, and again whenever what had it is gone (a label of a part now
  // shown alone, a button taken away): the room's keys are never left without a place (`viewport11.jsx:143, 148`).
  // Only from nothing: the window's own bar stays in reach over the room, and what is opened there keeps the keyboard.
  useEffect(() => void ((document.activeElement === null || document.activeElement === document.body) && stage.current?.focus({ preventScroll: true })));
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Tab" || e.key === "Escape") return; // the window's own: round its controls, and the three steps above
    e.stopPropagation(); // what is behind the room hears none of its keys
    const act = roomKey(e, document.activeElement === stage.current, parts.length);
    if (!act || act.do === "escape") return;
    e.preventDefault();
    if (act.do === "frame") return reframe();
    if (act.do === "isolate") return void isolate();
    if (act.do === "labels") return setLabels((on) => !on);
    if (act.do === "toggle") return void (!alone && glide(toggleSpread(at.current)));
    if (act.do === "turn") return view.current?.nudge(act.yaw, act.pitch);
    if (act.do === "zoom") return view.current?.zoomTo(zoomBy(zoom, act.by));
    if (act.do === "part") choose(act.part);
  };

  const one = chosen.part !== null ? parts[chosen.part] : undefined;
  const total = parts.reduce((sum, p) => sum + p.triangles, 0);
  const seg = "inline-flex h-7 items-center gap-1.5 rounded-sm px-2 text-xs text-text-1 hover:text-text-0 aria-pressed:bg-bg-4 aria-pressed:text-text-0";
  return createPortal(
    <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Exploded view" data-explode data-explode-spread={spread} data-explode-alone={alone || undefined} onKeyDown={onKey}
      className="explode-in fixed inset-x-0 top-12 bottom-0 z-40 flex flex-col bg-bg-0 text-left text-text-0 outline-none">
      <header className="flex h-[55px] shrink-0 items-center gap-[11px] border-b border-line bg-[var(--chrome-low)] px-[18px] [@media(max-height:780px)]:h-12 [@media(max-width:1150px)]:gap-[9px] [@media(max-width:1150px)]:px-[11px]">
        <Component size={19} strokeWidth={1.75} aria-hidden className="shrink-0 text-gold" />
        <h1 className="shrink-0 text-md font-semibold tracking-tight">Exploded view</h1>
        <span aria-hidden className="mx-1.5 h-4 w-px shrink-0 bg-line-strong" />
        <strong className="min-w-0 truncate text-sm" title={name}>{name}</strong>
        {file && <code className="min-w-0 truncate font-mono text-xs text-text-2 [@media(max-width:950px)]:hidden" title={file}>{file}</code>}
        <span className="flex-1" />
        <div role="group" aria-label="How the parts are drawn" className="flex shrink-0 gap-0.5 rounded-md border border-line bg-bg-2 p-0.5">
          {STYLES.map((s) => {
            const Icon = STYLE_ICON[s];
            return (
              <button key={s} type="button" data-explode-style={s} aria-pressed={style === s} title={`Assembly ${s.toLowerCase()}`} onClick={() => setStyle(s)} className={seg}>
                <Icon size={14} strokeWidth={1.75} aria-hidden /><span className="[@media(max-width:950px)]:sr-only">{s}</span>
              </button>
            );
          })}
        </div>
        <span aria-hidden className="mx-1.5 h-4 w-px shrink-0 bg-line-strong" />
        <button type="button" data-explode-close title="Close exploded view (Escape)" aria-label="Close exploded view" onClick={onClose} className="grid size-8 shrink-0 place-items-center rounded-sm text-text-1 hover:bg-bg-3 hover:text-text-0">
          <X size={19} strokeWidth={1.75} aria-hidden />
        </button>
      </header>

      <div ref={stage} tabIndex={0} role="application" data-explode-stage
        aria-label="Drag the background or use arrows to orbit. Drag a part left or right to change separation. Press a part number to select."
        className={cx("explode-field relative min-h-0 flex-1 overflow-hidden outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-line-strong", dragging || (over && !alone) ? "cursor-ew-resize" : "cursor-grab")}
        onPointerDownCapture={onDown} onDoubleClickCapture={onDouble} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={() => void undo()} onLostPointerCapture={() => void undo()}>
        <svg aria-hidden viewBox="0 0 600 600" className="explode-dial">
          <circle cx="300" cy="300" r="286" />
          <circle cx="300" cy="300" r="277" strokeWidth="3" strokeDasharray="1 6.25" />
          {TICKS.map((t, i) => <line key={i} x1={t[0]} y1={t[1]} x2={t[2]} y2={t[3]} />)}
          <path d="M300 14V586M14 300H586" strokeDasharray="5 6" />
        </svg>
        <div className="absolute inset-0">
          <ModelViewport stage afloat dimRest turned={0.24} meshes={meshes} options={options} handle={view} selected={alone ? null : chosen.part} hidden={hidden} apart={apart} fitKey={`${shape}#${frame.n}`}
            onZoom={setZoom} onDraw={() => told.current.forEach((f) => f())} onTurning={(on) => void (on && view.current?.spin(false))} />
        </div>
        {labels && !alone && <PartLabels look={look} parts={names} picked={chosen.part} choose={(pick) => choose(pick.part)} close={onEscape} frame={reframe} />}
        <div role="group" aria-label="The room's tools" className="studio-hud absolute top-[15px] right-[18px] z-[3] flex gap-[3px] rounded-md p-[3px]">
          <button type="button" data-explode-labels aria-pressed={labels && !alone} aria-disabled={alone || undefined} title={alone ? "Part labels: not while one part is shown alone" : "Part labels · L"} onClick={() => !alone && setLabels(!labels)} className={TOOL}>
            <Tags size={15} strokeWidth={1.75} aria-hidden />Labels
          </button>
          <button type="button" data-explode-frame title="Frame assembly · F" onClick={reframe} className={cx(TOOL, "font-mono tabular")}>
            <Scan size={15} strokeWidth={1.75} aria-hidden />{zoom}%
          </button>
        </div>
        <div className="absolute bottom-[17px] left-[2.7%] z-[3] flex items-center gap-2 text-sm text-[var(--explode-weak)] [@media(max-height:780px)]:bottom-2.5 [@media(max-width:950px)]:text-xs">
          {alone ? (
            <button type="button" data-explode-all title="Show all parts" onClick={() => setChosen((now) => ({ ...now, alone: false }))} className="studio-hud inline-flex h-7 items-center gap-1.5 rounded-sm px-2 text-xs text-text-0 hover:border-gold">
              <ArrowLeft size={14} strokeWidth={1.75} aria-hidden />All parts
            </button>
          ) : (
            <p className="pointer-events-none flex items-center gap-2">
              <Orbit size={14} strokeWidth={1.75} aria-hidden />Orbit on empty space<i aria-hidden className="size-[3px] rounded-full bg-current" />Drag a part to adjust spacing
            </p>
          )}
        </div>
      </div>

      <div data-explode-strip className="flex h-[86px] shrink-0 items-center gap-[clamp(14px,2.2vw,48px)] border-t border-line bg-bg-1 px-[clamp(18px,2.6vw,65px)] py-2 [@media(max-height:780px)]:h-[72px] [@media(max-width:1150px)]:gap-[13px]">
        <div className="min-w-[134px] shrink-0 [@media(max-width:1150px)]:min-w-[109px]">
          <p role="status" className="flex items-center gap-2 text-md font-semibold" title={one?.file}>
            <Component size={17} strokeWidth={1.75} aria-hidden className="shrink-0 text-gold" /><span className="max-w-[200px] truncate">{one ? one.name : "All parts"}</span>
          </p>
          <p className="mt-0.5 text-sm text-text-2 tabular">{(one ? one.triangles : total).toLocaleString("en-US")} triangles</p>
        </div>
        <div role="group" aria-label="The model's parts" className="flex min-w-0 flex-1 gap-2 overflow-x-auto py-0.5 [@media(max-width:1150px)]:gap-[7px]">
          {parts.map((p, i) => (
            <button key={i} type="button" data-explode-part={i} aria-pressed={chosen.part === i} title={`Highlight ${p.file}`} onClick={() => choose(i)}
              className="flex h-14 min-w-[92px] flex-1 items-center gap-2 rounded-md border border-line px-3 text-left text-text-1 transition-colors hover:text-text-0 aria-pressed:border-gold aria-pressed:bg-gold/15 aria-pressed:text-gold [@media(max-height:780px)]:h-[50px] [@media(max-width:1150px)]:px-2.5 [@media(max-width:950px)]:text-center">
              {/* Many parts: the picture gives way to the name, which is a file's and long, and the digit stands
                  beside the triangles under it, so the name has the button's whole width. */}
              {parts.length <= CROWD && <Box size={19} strokeWidth={1.75} aria-hidden className="shrink-0 [@media(max-width:950px)]:hidden" />}
              <span className="min-w-0 flex-1 leading-tight">
                <span className="block truncate text-sm font-semibold">{p.name}</span>
                <span className="flex items-center justify-between gap-1 font-mono text-xs [@media(max-width:950px)]:justify-center">
                  <span className="truncate opacity-80">{p.triangles.toLocaleString("en-US")}</span>
                  {parts.length > CROWD && digitOf(i)}
                </span>
              </span>
              {parts.length <= CROWD && digitOf(i)}
            </button>
          ))}
        </div>
        <button type="button" data-explode-isolate aria-pressed={alone} aria-disabled={chosen.part === null || undefined} title={chosen.part === null ? "Isolate selection: choose a part first" : "Isolate selection · I"} onClick={() => void isolate()}
          className="inline-flex h-[34px] min-w-[100px] shrink-0 items-center justify-center gap-1.5 rounded-sm border border-line-strong px-3 text-sm text-text-0 hover:bg-bg-3 aria-disabled:cursor-not-allowed aria-disabled:opacity-45 aria-disabled:hover:bg-transparent">
          {alone ? <Layers size={15} strokeWidth={1.75} aria-hidden /> : <Focus size={15} strokeWidth={1.75} aria-hidden />}{alone ? "Show all" : "Isolate"}
        </button>
      </div>

      <footer className="flex h-[52px] shrink-0 items-center gap-[17px] border-t border-line bg-[var(--chrome-low)] px-[18px] text-sm [@media(max-height:780px)]:h-[46px] [@media(max-width:1150px)]:gap-2.5">
        <p className="min-w-0 flex-1 truncate text-text-2" title={one?.file}>{one ? `${one.file}${one.texture ? ` · texture ${one.texture}` : " · no texture"}` : "Select a part to see its file and its texture"}</p>
        <button type="button" data-explode-toggle aria-disabled={alone || undefined} title={alone ? "Toggle separation: not while one part is shown alone" : "Toggle separation · X"} onClick={() => !alone && glide(toggleSpread(at.current))}
          className="inline-flex h-[29px] shrink-0 items-center gap-1.5 rounded-sm px-2.5 text-text-1 hover:bg-bg-3 hover:text-text-0 aria-disabled:cursor-not-allowed aria-disabled:opacity-45 aria-disabled:hover:bg-transparent">
          {spread > 0 ? <ChevronsRightLeft size={15} strokeWidth={1.75} aria-hidden /> : <ChevronsLeftRight size={15} strokeWidth={1.75} aria-hidden />}{spread > 0 ? "Assemble" : "Separate"}
        </button>
        <label className="flex shrink-0 items-center gap-2.5 text-text-1">
          Separation
          <input type="range" min={0} max={100} step={1} value={spread} disabled={alone} aria-label="Part separation" data-explode-slider onChange={(e) => slide(Number(e.target.value))} className="w-[clamp(158px,17vw,384px)] accent-[var(--color-info)] disabled:opacity-45" />
        </label>
        <output className="min-w-10 shrink-0 text-right font-mono text-sm text-gold tabular">{spread}%</output>
      </footer>
    </div>,
    document.body,
  );
}
