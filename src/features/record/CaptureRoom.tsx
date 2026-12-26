// Icon capture (Direction D v31, `capture27.jsx`): a room where the row's model is framed for its icon. The model is
// turned, lifted, rolled, sized and moved in a square frame, lit, and set on a backdrop; the picture is saved as a
// PNG or made the row's icon (IconFromModel.tsx: asked first, one change in the client's change list). Nothing is
// written until one of those two is pressed. The rules are captureRules.ts, the painting captureDraw.ts.

import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { ArrowLeft, Bookmark, Camera, ChevronRight, Columns2, Download, Grid2x2, Grid3x3, Maximize, Moon, Mouse, Move, Orbit, Redo2, RotateCcw, ScanSearch, Sun, Triangle, Undo2 } from "lucide-react";
import { ModelViewport, type ViewMesh, type ViewportHandle } from "../../components/ModelViewport";
import { FOV } from "../../components/stage";
import { STUDIOS, type StudioLight } from "../../components/stageStudio.ts";
import { cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { api, errorMessage } from "../../lib/api";
import { drawnBox, savedWords, VIEW_SIDE } from "../../lib/legacy/iconPicture";
import { useTheme } from "../../lib/useTheme.ts";
import { useApp } from "../../stores/app";
import { IconFromModel, type DrawnRow } from "../legacy/IconFromModel";
import { canvasOf, composeMaster, paintBackdrop, scaledTo } from "./captureDraw";
import { CaptureNeighbours } from "./CaptureNeighbours";
import {
  BACKDROPS, backdropOf, baseOf, cameraOf, captureFile, crestShown, crossesFrame, dragLook, drawnCount, FIT_MARGIN, FIT_SCALE, frameKey, isBroader, isLong, LIMITS, lookFirst, MASTER, OUT_FIRST, OUT_SIDES, outSaid, redoLook, roomKey,
  SAFE, SIDE_TURN, stepLook, stepsOf, strayed, tidyLook, undoLook, wheelLook, type Backdrop, type Look, type Steps,
} from "./captureRules.ts";

const NONE: ReadonlySet<number> = new Set();
/** The side a backdrop's button is painted at (shown at 44 to 60). */
const SWATCH = 120;
/** How often the first fit is tried before the room says that nothing of the model is drawn. */
const BEGIN_TRIES = 3;
const TOOL = "inline-flex h-7 items-center gap-1.5 rounded-sm px-2 text-xs text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0 aria-pressed:bg-bg-4 aria-pressed:text-gold aria-disabled:cursor-not-allowed aria-disabled:opacity-45 aria-disabled:hover:bg-transparent";
const HEAD = "inline-flex h-8 items-center gap-1.5 rounded-sm px-2.5 text-sm text-text-1 transition-colors hover:bg-bg-3 hover:text-text-0 aria-disabled:cursor-not-allowed aria-disabled:opacity-45 aria-disabled:hover:bg-transparent";
const rad = (degrees: number) => (degrees * Math.PI) / 180;

/** A look held for a row until the studio is closed, with the picture it made (for "Compare"). */
const KEPT = new Map<string, { look: Look; picture: HTMLCanvasElement }>();

/** A canvas showing another canvas's picture, whatever its own size on the page. */
function Shown({ from, side, label, className }: { from: HTMLCanvasElement | null; side: number; label: string; className?: string }) {
  const el = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const paint = el.current?.getContext("2d");
    if (!paint) return;
    paint.clearRect(0, 0, side, side);
    // A smaller picture is made as the saved one is (captureDraw.ts `scaledTo`): what is shown at 64 or 32, and each
    // pixel of "Pixels", is what the PNG and the row's icon will hold.
    if (from) paint.drawImage(side < from.width ? canvasOf(scaledTo(from, side), side) : from, 0, 0, side, side);
  }, [from, side]);
  return <canvas ref={el} width={side} height={side} role="img" aria-label={label} className={className} />;
}

/** A backdrop's button: the backdrop with the model on it as the frame shows it, small. */
function Swatch({ model, backdrop, crest }: { model: HTMLCanvasElement | null; backdrop: Backdrop; crest: boolean }) {
  const el = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const paint = el.current?.getContext("2d");
    if (!paint) return;
    paintBackdrop(paint, SWATCH, backdrop, crest);
    if (model) (paint.imageSmoothingEnabled = true), (paint.imageSmoothingQuality = "high"), paint.drawImage(model, 0, 0, SWATCH, SWATCH);
  }, [model, backdrop, crest]);
  return <canvas ref={el} width={SWATCH} height={SWATCH} aria-hidden className={cx("block size-[clamp(44px,4vw,60px)] rounded-sm border border-line group-aria-pressed:border-gold [@media(max-height:780px)]:size-[46px]", backdrop.clear && "capture-clear")} />;
}

/** One number of the look: its name, a scale to drag and the number itself. */
function Dial({ id, name, unit, value, limits, set }: { id: string; name: string; unit: string; value: number; limits: { least: number; most: number; step: number }; set: (to: number) => void }) {
  return (
    <label className="grid min-h-[clamp(30px,4.25vh,40px)] grid-cols-[69px_1fr_49px] items-center gap-[9px] text-xs text-text-1">
      <span>{name}</span>
      <input type="range" data-capture-dial={id} aria-label={name} min={limits.least} max={limits.most} step={limits.step} value={value} onChange={(e) => set(Number(e.target.value))} aria-valuetext={`${value}${unit}`} className="w-full accent-gold" />
      <output aria-live="off" className="text-right font-mono tabular text-text-0">{value}{unit}</output>
    </label>
  );
}

export function CaptureRoom({ meshes, name, file, archiveId, row, onClose, ...more }: {
  meshes: ViewMesh[];
  /** The row's name. */
  name: string;
  /** The model's file, as the stage names it. */
  file: string | null;
  archiveId: number;
  row: DrawnRow;
  /** The row's alpha byte, as the caller's own view draws by it: what is cut out there is cut out here. */
  alpha?: number;
  /** The model's turn as the caller first shows it (a weapon's broad side, a cape's back): orbit is counted from it. */
  turned?: number;
  /** The parts the caller's view hides: they are not in the picture either. */
  hidden?: ReadonlySet<number>;
  /** Whether the caller's view draws both sides of a face (a model that asks for its back faces to be left out). */
  doubleSided?: boolean;
  onClose: () => void;
}) {
  const { alpha, turned = 0, hidden = NONE, doubleSided = true } = more;
  const options = useMemo(() => ({ wireframe: false, grid: false, textured: true, doubleSided }), [doubleSided]);
  const toast = useApp((s) => s.toast);
  const [theme, setTheme] = useTheme();
  const box = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const backdrop = useRef<HTMLCanvasElement>(null);
  const view = useRef<ViewportHandle | null>(null);
  const [steps, setSteps] = useState<Steps>(() => stepsOf(lookFirst(false)));
  const look = steps.now;
  const [mode, setMode] = useState<"orbit" | "move">("orbit");
  const [guides, setGuides] = useState(false);
  const [pixels, setPixels] = useState(false);
  const [out, setOut] = useState<number>(OUT_FIRST);
  const [master, setMaster] = useState<HTMLCanvasElement | null>(null);
  /** The model alone as the frame shows it (512 square): what each backdrop's swatch is drawn with. */
  const [shot, setShot] = useState<HTMLCanvasElement | null>(null);
  const [cut, setCut] = useState(false);
  const [said, setSaid] = useState("");
  const [busy, setBusy] = useState(false);
  // A look is kept for the row and for the model it framed: another body or another model has none of it.
  const shape = meshes.map((m) => `${m.name}:${m.positions.length}`).join("|");
  const key = `${row.tableId}|${JSON.stringify(row.list)}|${row.row}|${shape}|${[...hidden].join(",")}`;
  const [kept, setKept] = useState(() => KEPT.get(key) ?? null);
  const [compare, setCompare] = useState(false);
  const [reveal, setReveal] = useState(50);
  const triangles = useMemo(() => meshes.reduce((n, m) => n + Math.floor(m.indices.length / 3), 0), [meshes]);
  const drop = backdropOf(look.backdrop);
  const now = useRef(look);
  now.current = look;

  /** A change of the look: one step back for each thing changed, however far it was dragged. */
  const change = useCallback((to: Look, of: string) => setSteps((s) => stepLook(s, to, of, performance.now())), []);
  const set = (part: Partial<Look>, of: string) => change({ ...now.current, ...part }, of);

  // ---- the camera ------------------------------------------------------------------------------------------------

  /** The camera where the look has it, on the base its last fit made. */
  const aim = useCallback((l: Look) => {
    const v = view.current;
    if (!v || !l.base) return;
    const cam = cameraOf(l, l.base, FOV);
    v.setRoll(cam.roll);
    v.setCamera({ at: cam.at, to: cam.to, turn: cam.turn });
  }, []);
  /** "Fit": the model in the middle of the frame, 87 in 100 of it, seen as the look turns it. A look with a new base. */
  const fitted = useCallback((l: Look): Look | null => {
    const v = view.current, cam = v?.camera();
    if (!v || !cam) return null;
    const far = Math.hypot(cam.at[0] - cam.to[0], cam.at[1] - cam.to[1], cam.at[2] - cam.to[2]), p = rad(l.pitch);
    v.setRoll(rad(l.roll));
    v.setCamera({ at: [cam.to[0], cam.to[1] + Math.sin(p) * far, cam.to[2] + Math.cos(p) * far], to: cam.to, turn: (l.base?.turn ?? cam.turn) + rad(l.orbit) });
    if (!v.fill(FIT_MARGIN)) return null;
    const after = v.camera();
    return after ? { ...l, scale: FIT_SCALE, x: 0, y: 0, base: baseOf(after, l) } : null;
  }, []);
  const fit = () => {
    const to = fitted(now.current);
    if (to) return change(to, "fit");
    // Nothing found to fit: the camera goes back to where the look has it, and the reason is said.
    aim(now.current);
    setSaid("Nothing of the model is in the frame to fit");
  };
  /** "Reset": the camera as the room opened it; the lamps and the backdrop stay as they are. */
  const resetCamera = () => {
    const o = opened.current;
    if (o) change({ ...now.current, orbit: o.orbit, pitch: o.pitch, roll: o.roll, scale: o.scale, x: o.x, y: o.y, base: o.base }, "reset");
  };
  // The first fit, once the view has drawn the model: a long model lies along the frame's diagonal.
  const begun = useRef(false), tries = useRef(0), sideAsked = useRef(more.turned);
  const opened = useRef<Look | null>(null);
  const begin = useCallback(() => {
    if (begun.current || !view.current?.camera()) return;
    const v = view.current;
    v.spin(false);
    const flat = fitted({ ...lookFirst(false), base: null });
    if (!flat) {
      // A model with nothing to show (every face cut out): tried a few times, then said, and not asked again.
      if (++tries.current >= BEGIN_TRIES) (begun.current = true), setSaid("Nothing of the model is drawn: there is nothing to frame");
      return;
    }
    begun.current = true;
    let from = flat, seen = v.picture(96, "framed");
    // A caller that turns the model itself (the stage) has chosen its side. Elsewhere the broader of two is shown:
    // the model as its file stores it, or from its side.
    if (sideAsked.current === undefined && seen && flat.base) {
      const side = fitted({ ...lookFirst(false), base: { ...flat.base, turn: flat.base.turn + SIDE_TURN } }), there = side && v.picture(96, "framed");
      if (side && there && isBroader(drawnCount(seen), drawnCount(there))) (from = side), (seen = there);
    }
    const shape = seen && drawnBox(seen, 96, 255);
    const long = !!shape && isLong(shape.width, shape.height);
    const first = tidyLook(long ? (fitted({ ...lookFirst(true), base: from.base }) ?? from) : from);
    opened.current = first;
    setSteps(stepsOf(first));
  }, [fitted]);
  useEffect(() => aim(look), [look, aim]);

  // ---- the picture -------------------------------------------------------------------------------------------------

  // The 512 picture is made again a little after the view last drew, and at most a few times a second while a
  // motion plays. Taking the model's picture makes the view draw once more: that drawing asks for nothing.
  // `changed`: something of the picture changed since it was last taken, so a drawing that is the picture's own and
  // a change's at once still asks for the next picture.
  const own = useRef(false), changed = useRef(true), timer = useRef(0), strays = useRef(0);
  /** The picture taken now, as the frame shows it: the 512 master, also given back for what is saved from it. */
  const shoot = useCallback((): HTMLCanvasElement | null => {
    const v = view.current;
    if (!v || !begun.current) return null;
    changed.current = false;
    const model = v.picture(MASTER, "framed");
    own.current = v.camera() !== null; // the view draws once more only where it had something to take
    if (!model) return (setShot(null), setMaster(null), setCut(false), null);
    const l = now.current, drawn = canvasOf(model, MASTER), made = composeMaster(drawn, backdropOf(l.backdrop), l.crest);
    setShot(drawn);
    setMaster(made);
    setCut(crossesFrame(model, MASTER));
    return made;
  }, []);
  const onDraw = useCallback(() => {
    if (!begun.current) return void requestAnimationFrame(begin);
    // The view's camera is the look's: where the view moved it by itself (its own fit, a view made anew after the
    // graphics card let it go), it is put back, and that drawing asks for the picture.
    const v = view.current, l = now.current, cam = v?.camera();
    if (v && cam && l.base) {
      const want = cameraOf(l, l.base, FOV);
      v.setRoll(want.roll); // nothing where the view has it already; a view made anew has none, and draws again
      // Put back a few times running at most: a camera the view will not hold is left where the view has it.
      if (!strayed(cam, want)) strays.current = 0;
      else if (++strays.current <= 3) return void aim(l);
    }
    if (own.current && ((own.current = false), !changed.current)) return;
    if (!timer.current) timer.current = window.setTimeout(() => ((timer.current = 0), shoot()), 110);
  }, [begin, shoot, aim]);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  useEffect(() => void (changed.current = true), [look, meshes, hidden, options, alpha]);
  useEffect(() => void shoot(), [look.backdrop, look.crest, shoot]);

  // The backdrop behind the live model, painted at the frame's own size.
  useEffect(() => {
    const el = backdrop.current, host = frame.current;
    if (!el || !host) return;
    const paint = () => {
      const side = Math.max(1, Math.round(host.clientWidth * Math.min(2, window.devicePixelRatio || 1)));
      el.width = el.height = side;
      const p = el.getContext("2d");
      if (p) paintBackdrop(p, side, drop, look.crest);
    };
    paint();
    const sized = new ResizeObserver(paint);
    sized.observe(host);
    return () => sized.disconnect();
  }, [drop, look.crest]);

  // ---- what is done with it -----------------------------------------------------------------------------------------

  const exportPng = async () => {
    if (busy) return;
    // Taken at the press: the picture saved is the frame as it stands now, not as it stood a moment ago.
    const taken = shoot();
    if (!taken) return setSaid("Nothing of the model is in the frame: there is no picture to save");
    const side = out, picture = scaledTo(taken, side);
    setBusy(true);
    try {
      const to = await api.saveFile("Save the icon's picture", captureFile(name, file, side), ["png"], "PNG picture");
      if (!to) return;
      const { editApi } = await import("../../lib/legacy/editApi");
      const words = savedWords(to, await editApi.viewPng(side, picture, to));
      toast("ok", words);
      setSaid(words);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    } finally {
      setBusy(false);
    }
  };
  const keep = () => {
    // Taken at the press, as the PNG is: the picture held is the one this look makes.
    const taken = shoot();
    if (!taken) return;
    const held = { look: now.current, picture: taken };
    KEPT.set(key, held);
    setKept(held);
    setSaid("Framing and styling held for this row until the studio is closed");
  };
  const recall = () => kept && (change(kept.look, "recall"), setCompare(false), setSaid("The held look is back"));
  const undo = () => setSteps(undoLook), redo = () => setSteps(redoLook);

  // ---- keys and the pointer -------------------------------------------------------------------------------------------

  const act = (a: ReturnType<typeof frameKey>) => {
    if (!a) return false;
    if (a.do === "look") change(a.look, a.of);
    else if (a.do === "fit") fit();
    else if (a.do === "guides") setGuides((g) => !g);
    else if (a.do === "pixels") (setPixels((p) => !p), setCompare(false));
    else if (a.do === "export") void exportPng();
    else if (a.do === "undo") undo();
    else redo();
    return true;
  };
  useFocusTrap(box, onClose);
  // The frame has the keyboard as the room opens, and whenever what had it is gone.
  useEffect(() => void ((document.activeElement === null || document.activeElement === document.body) && !document.querySelector("[aria-modal=true]:not([data-capture])") && frame.current?.focus({ preventScroll: true })));
  useEffect(() => frame.current?.focus({ preventScroll: true }), []);
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    // A question opened from the room is drawn outside it and is still its child: its keys are its own.
    if (!(e.target instanceof Node) || !box.current?.contains(e.target)) return;
    if (e.key === "Escape" || e.key === "Tab") return; // the room's own: the trap closes it and keeps Tab inside
    const typing = e.target instanceof HTMLInputElement && e.target.type !== "range" && e.target.type !== "checkbox";
    const k = { key: e.key, ctrlKey: e.ctrlKey, metaKey: e.metaKey, altKey: e.altKey, shiftKey: e.shiftKey, repeat: e.repeat, isComposing: e.nativeEvent.isComposing };
    const did = act(roomKey(k)) || (!typing && e.target === frame.current && act(frameKey(k, now.current, mode === "move")));
    if (did) e.preventDefault();
    e.stopPropagation(); // nothing typed here is the page's behind the room
  };
  const drag = useRef<{ id: number; x: number; y: number; from: Look; move: boolean; n: number } | null>(null);
  const drags = useRef(0);
  const [dragging, setDragging] = useState(false);
  const onDown = (e: PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("input, button")) return;
    e.stopPropagation(); // the view's own orbit and slide never start, with any button: the frame moves the look
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    frame.current?.focus({ preventScroll: true });
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, from: now.current, move: mode === "move" || e.shiftKey, n: ++drags.current };
    setDragging(true);
  };
  const onMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    setSteps((s) => stepLook(s, dragLook(d.from, e.clientX - d.x, e.clientY - d.y, d.move, frame.current?.clientWidth ?? 1), `drag${d.n}`, s.at || performance.now()));
  };
  const onUp = (e: PointerEvent<HTMLDivElement>) => {
    if (drag.current?.id !== e.pointerId) return;
    drag.current = null;
    setDragging(false);
  };

  const studio = useMemo(() => ({ light: look.light, gain: look.gain / 100, turn: look.aim }), [look.light, look.gain, look.aim]);
  const glow = drop.clear ? undefined : `drop-shadow(0 0 ${"calc(var(--capture-side) * 0.045)"} ${drop.accent}) drop-shadow(0 calc(var(--capture-side) * 0.012) calc(var(--capture-side) * 0.016) #00000099)`;
  const head = (icon: ReactNode, text: string, title: string, run: () => void, off = false, id?: string) => (
    <button type="button" data-capture-act={id} title={title} aria-label={title} aria-disabled={off || undefined} onClick={() => !off && run()} className={HEAD}>{icon}<span className="[@media(max-width:1130px)]:hidden">{text}</span></button>
  );

  return createPortal(
    <div ref={box} data-capture role="dialog" aria-modal="true" aria-label="Capture icon" tabIndex={-1} onKeyDown={onKey}
      className="explode-in fixed inset-x-0 top-12 bottom-0 z-40 grid min-h-0 grid-rows-[52px_1fr_27px] bg-bg-0 text-sm text-text-1 outline-none">
      <header className="flex items-center gap-2 border-b border-line bg-bg-1 px-[15px]">
        <button type="button" data-capture-close title="Back to the row (Escape)" onClick={onClose} className={HEAD}><ArrowLeft size={15} aria-hidden />Back</button>
        <span aria-hidden className="h-[17px] w-px bg-line" />
        <Camera size={16} aria-hidden className="shrink-0 text-gold" />
        <h1 className="shrink-0 text-md font-bold text-text-0">Icon capture</h1>
        <ChevronRight size={14} aria-hidden className="shrink-0 text-text-2" />
        <p className="min-w-0 flex-1 truncate text-text-2"><strong className="font-semibold text-text-1">{name}</strong>{file && <> · <code className="font-mono text-xs">{file}</code></>}</p>
        {head(<Undo2 size={15} aria-hidden />, "Undo", "Undo capture edit (Ctrl+Z)", undo, steps.past.length === 0, "undo")}
        {head(<Redo2 size={15} aria-hidden />, "Redo", "Redo capture edit (Ctrl+Y)", redo, steps.next.length === 0, "redo")}
        <button type="button" data-capture-act="theme" title="Switch between light and dark" aria-label="Switch between light and dark" onClick={() => setTheme(theme === "dark" ? "light" : "dark")} className={HEAD}>{theme === "dark" ? <Sun size={15} aria-hidden /> : <Moon size={15} aria-hidden />}</button>
        <span aria-hidden className="h-[17px] w-px bg-line" />
        <IconFromModel archiveId={archiveId} row={row} take={() => { const taken = shoot(); return taken ? scaledTo(taken, VIEW_SIDE) : null; }}
          button={(ask, asking) => (
            <button type="button" data-capture-act="icon" aria-busy={asking} title="Make this picture the row's icon: asked first, then one change in the client's change list" onClick={ask} className={cx(HEAD, "border border-line-strong text-text-0")}>
              <Grid2x2 size={15} aria-hidden /><span className="[@media(max-width:1130px)]:hidden">Use as the row's icon…</span>
            </button>
          )} />
        <button type="button" data-capture-act="export" aria-busy={busy} title="Save the picture as a PNG file (Ctrl+S)" onClick={() => void exportPng()} className="inline-flex h-8 items-center gap-1.5 rounded-sm bg-gold px-3.5 text-sm font-semibold text-bg-0 hover:brightness-110">
          <Download size={15} aria-hidden />Export PNG
        </button>
      </header>

      <div className="grid min-h-0 grid-cols-[1fr_clamp(280px,22.5vw,375px)] [@media(max-width:1130px)]:grid-cols-[1fr_263px]">
        <section aria-label="The frame" className="grid min-h-0 min-w-0 grid-rows-[45px_1fr_113px] border-r border-line [@media(max-height:780px)]:grid-rows-[40px_1fr_92px]">
          <div role="toolbar" aria-label="Framing" className="flex items-center gap-1 border-b border-line bg-bg-1 px-3">
            <button type="button" data-capture-mode="orbit" aria-pressed={mode === "orbit"} title="Orbit the mesh: a drag turns and lifts it" onClick={() => setMode("orbit")} className={TOOL}><Orbit size={14} aria-hidden />Orbit</button>
            <button type="button" data-capture-mode="move" aria-pressed={mode === "move"} title="Move in frame: a drag slides it (Shift with a drag does so too)" onClick={() => setMode("move")} className={TOOL}><Move size={14} aria-hidden />Move</button>
            <span aria-hidden className="mx-1 h-[17px] w-px bg-line" />
            <button type="button" data-capture-fit title="Fit to frame · F" onClick={fit} className={TOOL}><Maximize size={14} aria-hidden />Fit</button>
            <button type="button" data-capture-guides aria-pressed={guides} title="Composition guides · G" onClick={() => setGuides((g) => !g)} className={TOOL}><Grid3x3 size={14} aria-hidden />Guides</button>
            <span className="flex-1" />
            <button type="button" data-capture-view="master" aria-pressed={!pixels} title="Show the high-resolution master" onClick={() => setPixels(false)} className={TOOL}>Master</button>
            <button type="button" data-capture-view="pixels" aria-pressed={pixels} title="Magnify output pixels · P" onClick={() => (setPixels(true), setCompare(false))} className={TOOL}><ScanSearch size={14} aria-hidden />Pixels</button>
          </div>

          <div className="capture-field grid min-h-0 grid-rows-[auto_1fr_47px] [@media(max-height:780px)]:grid-rows-[auto_1fr_35px]">
            <div className="flex items-baseline gap-3 px-[clamp(14px,1.2vw,23px)] pt-[17px] pb-[13px] [@media(max-height:780px)]:py-[9px]">
              <h2 className="max-w-[57%] truncate text-lg font-bold text-text-0">{name}</h2>
              <p className="min-w-0 truncate text-xs text-text-2">{[file, meshes.length > 1 ? `${meshes.length} parts` : null].filter(Boolean).join(" · ")}</p>
            </div>
            <div className="grid min-h-0 place-items-center" style={{ containerType: "size" }}>
              <div ref={frame} data-capture-frame tabIndex={0} role="group" aria-label="Icon frame. Arrows rotate. Shift and arrows move." data-capture-cut={cut || undefined} data-capture-move={`${look.x},${look.y}`}
                onPointerDownCapture={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp} onLostPointerCapture={onUp}
                onDoubleClickCapture={(e) => void (!(e.target as HTMLElement).closest("input, button") && (e.stopPropagation(), fit()))}
                onWheel={(e) => { const by = e.deltaY; if (!(e.ctrlKey || e.metaKey)) setSteps((s) => stepLook(s, wheelLook(s.now, by), "wheel", performance.now())); }}
                className={cx("capture-frame relative aspect-square touch-none outline-none", drop.clear && "capture-clear", dragging ? (mode === "move" ? "cursor-move" : "cursor-grabbing") : mode === "move" ? "cursor-move" : "cursor-grab")}
                style={{ width: "min(100cqh - 12px, 100cqw - 36px, 820px)", ["--capture-side" as string]: "min(100cqh - 12px, 100cqw - 36px, 820px)" }}>
                <canvas ref={backdrop} aria-hidden className="absolute inset-0 size-full" />
                <div className="absolute inset-0" style={{ filter: glow }}>
                  <ModelViewport stage afloat zoom={false} turned={turned} meshes={meshes} options={options} handle={view} hidden={hidden} alphaMode={alpha} studio={studio} fitKey={shape}
                    onDraw={onDraw} onTurning={(on) => void (on && view.current?.spin(false))} />
                </div>
                {pixels && master && <Shown from={master} side={out} label={`The picture at ${out} by ${out} pixels, magnified`} className="absolute inset-0 size-full [image-rendering:pixelated]" />}
                {compare && kept && (
                  <>
                    <div className="absolute inset-y-0 left-0 overflow-hidden border-r border-text-0/70" style={{ width: `${reveal}%` }}>
                      <Shown from={kept.picture} side={MASTER} label="The held look" className="absolute top-0 left-0 h-full max-w-none" />
                      <span className="studio-hud absolute top-2 left-2 rounded-sm px-1.5 py-0.5 text-2xs text-text-0">Kept</span>
                    </div>
                    <span className="studio-hud absolute top-2 right-2 rounded-sm px-1.5 py-0.5 text-2xs text-text-0">Current</span>
                    <input type="range" data-capture-reveal aria-label="Reveal kept look" min={5} max={95} value={reveal} onChange={(e) => setReveal(Number(e.target.value))} className="absolute inset-x-3 bottom-3 accent-gold" />
                  </>
                )}
                {guides && (
                  <svg data-capture-guide aria-hidden viewBox="0 0 100 100" preserveAspectRatio="none" className="pointer-events-none absolute inset-0 size-full">
                    {[100 / 3, 200 / 3].map((v) => <g key={v} stroke="#f3fcff55" strokeWidth="1" vectorEffect="non-scaling-stroke"><line x1={v} y1="0" x2={v} y2="100" vectorEffect="non-scaling-stroke" /><line x1="0" y1={v} x2="100" y2={v} vectorEffect="non-scaling-stroke" /></g>)}
                    <rect x={SAFE * 100} y={SAFE * 100} width={100 - SAFE * 200} height={100 - SAFE * 200} fill="none" stroke="#ffffff99" strokeWidth="1" strokeDasharray="5 4" vectorEffect="non-scaling-stroke" />
                  </svg>
                )}
                {(["-top-1 -left-1 border-t-2 border-l-2", "-top-1 -right-1 border-t-2 border-r-2", "-bottom-1 -left-1 border-b-2 border-l-2", "-bottom-1 -right-1 border-b-2 border-r-2"] as const).map((at) => <span key={at} aria-hidden className={cx("capture-bracket pointer-events-none absolute size-[11px]", at)} />)}
              </div>
            </div>
            <p data-capture-note role="status" className="flex items-center justify-center gap-2 px-[clamp(14px,1.2vw,23px)] text-xs text-text-2">
              {cut
                ? <><Triangle size={13} aria-hidden className="text-warn" /><span className="text-warn">Model crosses frame</span><button type="button" onClick={fit} className="rounded-sm px-1.5 py-0.5 text-text-0 underline underline-offset-2 hover:bg-bg-3">Fit model</button></>
                : <><Mouse size={13} aria-hidden /><span>{mode === "move" ? "Drag to move" : "Drag to orbit"} · Shift to move · Wheel to scale</span></>}
            </p>
          </div>

          <div className="flex min-h-0 items-stretch border-t border-line bg-bg-1">
            <div role="group" aria-label="Backdrop" className="flex min-w-0 flex-1 items-center justify-around gap-2 overflow-x-auto px-4">
              {BACKDROPS.map((b) => (
                <button key={b.id} type="button" data-capture-backdrop={b.id} aria-pressed={look.backdrop === b.id} title={b.clear ? "No backdrop: the picture is see-through round the model" : `${b.name} backdrop`} onClick={() => set({ backdrop: b.id }, `backdrop:${b.id}`)}
                  className="group flex w-[91px] max-w-[91px] shrink-0 flex-col items-center gap-1 rounded-md px-1 py-1.5 text-xs text-text-1 hover:text-text-0 aria-pressed:bg-bg-4 aria-pressed:text-gold">
                  <Swatch model={shot} backdrop={b} crest={look.crest} />
                  {b.name}
                </button>
              ))}
            </div>
            <div className="flex shrink-0 flex-col justify-center gap-1 border-l border-line px-3 [@media(max-width:975px)]:w-[38px] [@media(max-width:975px)]:px-1">
              <button type="button" data-capture-keep title={kept ? "Replace the held look with this one" : "Hold this framing and styling for the row"} aria-disabled={!master || undefined} onClick={keep} className={TOOL}><Bookmark size={14} aria-hidden /><span className="[@media(max-width:975px)]:hidden">{kept ? "Replace look" : "Keep look"}</span></button>
              {kept && <button type="button" data-capture-compare aria-pressed={compare} title="The held look beside this one" onClick={() => (setCompare((c) => !c), setPixels(false))} className={TOOL}><Columns2 size={14} aria-hidden /><span className="[@media(max-width:975px)]:hidden">Compare</span></button>}
              <button type="button" data-capture-recall title={kept ? "Bring the held look back" : "No look is held for this row yet"} aria-disabled={!kept || undefined} onClick={() => void recall()} className={TOOL}><RotateCcw size={14} aria-hidden /><span className="[@media(max-width:975px)]:hidden">Recall</span></button>
            </div>
          </div>
        </section>

        <aside aria-label="Capture settings" className="min-h-0 overflow-y-auto bg-bg-1">
          <section className="border-b border-line p-[clamp(12px,1.1vw,20px)]">
            <h2 className="flex items-baseline justify-between text-sm font-semibold text-text-0">Output<span className="font-mono text-xs font-normal text-text-2">PNG · RGBA</span></h2>
            <div role="group" aria-label="Picture size" className="mt-2 flex gap-0.5 rounded-md bg-bg-0 p-[3px]">
              {OUT_SIDES.map((s) => <button key={s} type="button" data-capture-size={s} aria-pressed={out === s} title={`${s} × ${s} pixels`} onClick={() => setOut(s)} className="h-[26px] flex-1 rounded-sm font-mono text-xs text-text-1 hover:text-text-0 aria-pressed:bg-bg-4 aria-pressed:text-gold">{s}</button>)}
            </div>
            <div className="capture-card my-[13px] flex items-center gap-3 rounded-md border p-[11px]">
              <Shown from={master} side={64} label="64 pixel preview" className={cx("size-16 shrink-0 rounded-xs", drop.clear && "capture-clear")} />
              <div className="min-w-0 leading-snug">
                <p className="capture-card-name truncate text-base font-semibold">{name}</p>
                <p className="capture-card-sub truncate text-xs">{triangles.toLocaleString("en-US")} triangles</p>
              </div>
            </div>
            <div className="flex items-center gap-2 text-xs text-text-2" title="The picture at 32 pixels, as a list of rows shows an icon, beside the sheet's next icons as they are now">
              <Shown from={master} side={32} label="32 pixel preview" className={cx("size-8 shrink-0 rounded-xs ring-1 ring-gold", drop.clear && "capture-clear")} />
              <CaptureNeighbours archiveId={archiveId} row={row} />
              <span className="ml-auto shrink-0">32 px</span>
            </div>
          </section>
          <section className="border-b border-line p-[clamp(12px,1.1vw,20px)]">
            <div className="flex items-center justify-between">
              <h2 className="text-sm font-semibold text-text-0">Camera</h2>
              <button type="button" data-capture-reset title="Reset camera: as the room opened it, fitted" onClick={resetCamera} className={TOOL}><RotateCcw size={13} aria-hidden />Reset</button>
            </div>
            <Dial id="scale" name="Scale" unit=" %" value={look.scale} limits={LIMITS.scale} set={(v) => set({ scale: v }, "scale")} />
            <Dial id="orbit" name="Orbit" unit="°" value={look.orbit} limits={LIMITS.orbit} set={(v) => set({ orbit: v }, "orbit")} />
            <Dial id="pitch" name="Pitch" unit="°" value={look.pitch} limits={LIMITS.pitch} set={(v) => set({ pitch: v }, "pitch")} />
            <Dial id="roll" name="Roll" unit="°" value={look.roll} limits={LIMITS.roll} set={(v) => set({ roll: v }, "roll")} />
          </section>
          <section className="p-[clamp(12px,1.1vw,20px)]">
            <div className="flex items-center justify-between">
              <h2 id="capture-lighting" className="text-sm font-semibold text-text-0">Lighting</h2>
              <select data-capture-light aria-labelledby="capture-lighting" value={look.light} onChange={(e) => set({ light: e.target.value as StudioLight }, "light")} className="h-[30px] w-[126px] rounded-sm border border-line bg-bg-2 px-2 text-xs text-text-0">
                {STUDIOS.map(([id, label, says]) => <option key={id} value={id} title={says}>{label}</option>)}
              </select>
            </div>
            <Dial id="aim" name="Direction" unit="°" value={look.aim} limits={LIMITS.aim} set={(v) => set({ aim: v }, "aim")} />
            <Dial id="gain" name="Brightness" unit=" %" value={look.gain} limits={LIMITS.gain} set={(v) => set({ gain: v }, "gain")} />
            <label className="mt-2 flex items-center gap-2 text-xs text-text-1 has-disabled:opacity-50">
              <input type="checkbox" data-capture-crest checked={crestShown(look)} disabled={!!drop.clear} onChange={(e) => set({ crest: e.target.checked }, "crest")} className="accent-gold" />
              Compass detail
            </label>
          </section>
        </aside>
      </div>

      <footer className="flex items-center gap-3 border-t border-line bg-bg-1 px-3 text-xs text-text-2">
        <span className="shrink-0">{triangles.toLocaleString("en-US")} triangles</span>
        <span role="status" data-capture-said className="min-w-0 flex-1 truncate text-gold">{said}</span>
        <span className="shrink-0 font-mono">{outSaid(out, look.backdrop)}</span>
        <span className="shrink-0 [@media(max-width:975px)]:hidden">Nothing is written until you save the PNG or use the picture as the row's icon</span>
      </footer>
    </div>,
    document.body,
  );
}
