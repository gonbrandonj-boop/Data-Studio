// The tools over the record view's stage (Direction D v31's view settings and camera tools): the side the model is
// seen from, how it is lit, how it is drawn, its parts, a fit of the camera, and the stage over the whole window. Each
// is the viewport's own (ModelViewport: `face`, `fit`, its options, its lamps and its hidden parts); nothing here reads
// or writes a file. "Capture" is the caller's: the icon capture's room over the window (CaptureRoom.tsx).
// "Saved views" keeps up to four places of the camera for the model, until the studio is closed (stageViews.ts).

import { useEffect, useRef, useState, type KeyboardEvent as ReactKey, type ReactNode, type RefObject } from "react";
import { ArrowUpRight, Bookmark, Box, Camera, Check, ChevronDown, Component, Eye, EyeOff, Grid3x3, Layers3, Maximize2, Minimize2, Minus, MousePointerClick, Orbit, Pause, Pipette, Plus, Rotate3d, RotateCw, Ruler as RulerIcon, Scan, ScanSearch, Sun, Swords, Tags, UserRound, X, type LucideIcon } from "lucide-react";
import type { ViewSide } from "../../components/ModelViewport";
import { AS_LIT, GAIN, gainOf, isLitAnew, STUDIOS, studioName, type Studio } from "../../components/stageStudio.ts";
import { cx } from "../../components/ui/primitives";
import { Popover } from "../table/Popover";
import { AS_DRAWN, changedOf, stageKey, ZOOMS, zoomStep, type StageDisplay } from "./stageDisplay.ts";
import { AxisCube, StageRail, Turntable, type RailTool, type StageLook } from "./StageNav";
import { navKey, type StageTool } from "./navRules.ts";
import { Lens, Probe, Ruler } from "./StageProbe";
import { framedZoom } from "./probeRules.ts";
import type { PressAt, StagePick } from "../../components/stagePick.ts";
import { SurfaceMenu, useSurfaceAsk, type SurfaceAt } from "./StageSurface";
import { isMenuKey, surfaceEntries, type SurfaceId } from "./surfaceRules.ts";
import { PartLabels } from "./StageParts";
import { isLabelKey } from "./partLabelRules.ts";
import { isExplodeKey } from "./explodeRules.ts";
import { VIEW_SLOTS, viewCount, viewSlotOf } from "./stageViews.ts";
import type { StageViews } from "./useStageViews";

const SIDES: [ViewSide, string, string][] = [
  ["front", "Front", "As the stage first shows it"],
  ["angle", "Three quarters", "Turned an eighth of the way round"],
  ["side", "Side", "Turned a quarter of the way round"],
  ["back", "Back", "From behind"],
  ["top", "Top", "From straight above"],
];

const DISPLAYS: [keyof StageDisplay, string, string][] = [
  ["plain", "Without textures", "The shapes alone, in one plain colour"],
  ["wireframe", "Wireframe", "The edges of every triangle"],
  ["grid", "Ground grid and axes", "The ground under the model and its three axes"],
  ["both", "Both sides of every face", "Faces the file hides from behind are drawn too"],
];

type Open = "view" | "studio" | "display" | "geometry" | "views" | null;
const NOTHING = "No model is drawn";

/** The keyboard back on the stage a tool stands over, when the tool itself goes out of sight. */
const toStage = (from: Element | null) => from?.closest<HTMLElement>("[data-stage-keys]")?.focus({ preventScroll: true });

/** `off`: why it does nothing now. It keeps the keyboard and says so; a disabled button would drop both. `label`: its
 *  name when the words shown are not what it does (they stay part of it); `lit`: drawn as pressed where the name
 *  itself says the state. */
function Tool({ id, icon: Icon, name, label, title, open, pressed, lit, caret, off, busy, onClick }: { id?: string; icon: LucideIcon; name?: string; label?: string; title: string; open?: boolean; pressed?: boolean; lit?: boolean; caret?: boolean; off?: string | null; busy?: boolean; onClick: () => void }): ReactNode {
  return (
    <button
      type="button" data-stage-tool={id} title={off ?? title} aria-label={label ?? (name ? undefined : title)} aria-expanded={open} aria-pressed={pressed} aria-disabled={off ? true : undefined} aria-busy={busy || undefined} onClick={() => !off && onClick()}
      className={cx("inline-flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-1.5 text-xs font-medium whitespace-nowrap transition-colors hover:bg-bg-3 hover:text-text-0 aria-disabled:opacity-45 aria-disabled:hover:bg-transparent", open || pressed || lit ? "bg-bg-4 text-gold" : "text-text-1")}
    >
      <Icon size={15} strokeWidth={1.75} className="shrink-0" />
      {name && <span className="@max-[560px]:hidden">{name}</span>}
      {caret && <ChevronDown size={12} strokeWidth={1.75} className="shrink-0 text-text-3 @max-[560px]:hidden" />}
    </button>
  );
}

const ROW = "flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-xs text-text-0 hover:bg-bg-3";

export function StageTools(p: {
  face: (to: ViewSide) => void;
  fit: () => void;
  display: StageDisplay;
  setDisplay: (d: StageDisplay) => void;
  /** How the stage is lit, kept by the caller from row to row. */
  studio: Studio;
  setStudio: (s: Studio) => void;
  /** The row's icon made from the view: the caller's own question, behind the button drawn here; `off` says why not
   *  now. Left out where the table's rows have no icon. */
  capture?: { draw: (button: (ask: () => void, busy: boolean) => ReactNode) => ReactNode; off: string | null };
  /** The file hides its back faces: only then is there a choice of both sides. */
  cull: boolean;
  /** The model's parts by name, as the viewport numbers them. */
  parts: string[];
  hidden: ReadonlySet<number>;
  setHidden: (h: ReadonlySet<number>) => void;
  /** The part under the pointer in the list is tinted on the stage. */
  point: (part: number | null) => void;
  wide: boolean;
  setWide: (on: boolean) => void;
  /** How near the camera is, in percent of where a fit puts it; null while nothing is drawn. */
  zoom: number | null;
  zoomTo: (percent: number) => void;
  /** Filled here with what a key does while the stage itself has the keyboard; the caller's stage calls it. */
  keyed: RefObject<((e: ReactKey) => void) | null>;
  /** The model's file in words, and the way to its editor; null while nothing is drawn. */
  model: { name: string; open: () => void } | null;
  /** The camera's saved places for the model drawn; left out while nothing is. */
  views?: StageViews;
  /** A weapon or shield in the hand of a character (v31's pose bar); left out where the row is nothing a hand holds.
   *  `on`: drawn so now. `body`: that character in words. `next`: draws it on the next character that may hold it
   *  (null: no other may). `attack`: its attack motion is the one shown. `strike`: shows the attack motion, playing,
   *  or the one it stands ready in (null: nothing is drawn, or this client has no attack motion for it). */
  equip?: { on: boolean; set: (on: boolean) => void; body: string | null; next: (() => void) | null; attack: boolean; strike: ((on: boolean) => void) | null };
  /** The viewport, for what follows the camera (the axes, the turntable); whether the model turns by itself; and
   *  what is drawn, by name: another model has its own camera, so what was opened for the last one closes. */
  look: StageLook;
  turning: boolean;
  of: string;
  /** Where a press on the stage's picture is sent: the inspection tool that waits for a point takes it. */
  pressed: RefObject<((at: PressAt) => void) | null>;
  /** The exploded view (ExplodedView.tsx): why it is not to be had now, and the way into it. */
  explode?: { off: string | null; run: () => void };
  /** The table whose row the stage draws: its Properties show the details of the parts labelled here (partStore.ts). */
  owner?: number;
  /** The tools are out of sight (H): only the way back is drawn. The caller keeps it, to hide what it draws itself. */
  clean: boolean;
  setClean: (on: boolean) => void;
}) {
  const [open, setOpen] = useState<Open>(null);
  const [side, setSide] = useState<ViewSide>("front");
  const [turntable, setTurntable] = useState(false);
  const here = useRef<HTMLSpanElement>(null);
  const back = () => toStage(here.current);
  // A part left alone is framed once the view has hidden the others (its effect runs before this one: the view
  // stands before the tools in the stage); framed at once, the camera would fit what was shown before.
  const fitNext = useRef(false);
  useEffect(() => {
    if (fitNext.current) ((fitNext.current = false), p.fit());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.hidden]);
  // The camera's own handle, while a model is drawn.
  const view = () => (p.zoom === null ? null : p.look.view.current);
  // A list that goes takes its pointing at a part with it; the turntable's scale is read out, so the model stands.
  // The inspection tool that has the stage's presses (the lens, the probe, the ruler): one at a time, and none
  // beside an open list, the turntable or the tools out of sight.
  const [mode, setMode] = useState<StageTool | null>(null);
  // The parts' labels (StageParts.tsx, I): on beside nothing else of the stage's, and the model stands for them.
  const [labels, setLabels] = useState(false);
  const hide = (on: boolean) => (setOpen(null), p.point(null), setTurntable(false), setMode(null), setLabels(false), p.setClean(on), back());
  const turn = (on: boolean) => (setOpen(null), p.point(null), on && (view()?.spin(false), setMode(null), setLabels(false)), setTurntable(on), on || back());
  const toggle = (which: Exclude<Open, null>) => (p.point(null), setMode(null), setLabels(false), setOpen((o) => (o === which ? null : which)));
  /** A tool taken up (the model stands for it), or put down; the keyboard is the stage's either way. */
  const use = (tool: StageTool | null, at: StagePick | null = null) => (setOpen(null), p.point(null), setTurntable(false), tool && (p.setClean(false), setLabels(false), view()?.spin(false)), setFrom(at), setMode(tool), back());
  // Into the exploded view: what is in use on the stage is put away first, and hidden tools are back after it.
  const explode = () => (use(null), setLabels(false), setSurface(null), p.setClean(false), p.explode?.run());
  const label = (on: boolean) => (setOpen(null), p.point(null), setTurntable(false), setMode(null), on && (p.setClean(false), view()?.spin(false)), setLabels(on), back());
  const close = () => (setOpen(null), p.point(null), setLetGo(null));
  /** One part alone is shown, framed once the others are out of sight. */
  const alone = (part: number) => ((fitNext.current = true), p.setHidden(new Set(p.parts.map((_, i) => i).filter((i) => i !== part))), setSide("front"));
  // The surface menu (StageSurface.tsx): for a place of the model, or for the view beside it. `from`: the place a
  // tool was started at from it. As the reference's (view.jsx:68) it is not given beside anything else of the stage's
  // that is open or in use; a model turning by itself stands while it is open.
  const [surface, setSurface] = useState<SurfaceAt | null>(null);
  const [from, setFrom] = useState<StagePick | null>(null);
  const spun = useRef(false);
  const askSurface = (at: { x: number; y: number } | null) => {
    const seen = view(), box = here.current?.closest("[data-stage-keys]")?.getBoundingClientRect();
    if (!seen || !box || p.clean || open !== null || mode !== null || turntable || surface) return;
    const to = at ?? { x: box.left + box.width / 2, y: box.top + box.height / 2 }; // the keyboard asks for the middle
    spun.current = p.turning;
    seen.spin(false);
    setLabels(false);
    setSurface({ x: to.x - box.left, y: to.y - box.top, hit: seen.pick(to.x, to.y) });
  };
  useSurfaceAsk(here, askSurface);
  /** A part's label was pressed: the labels go, and the surface menu opens for the place its line pointed at. */
  const chooseLabel = (pick: StagePick) => {
    const seen = view(), box = here.current?.closest("[data-stage-keys]")?.getBoundingClientRect();
    const to = seen?.place(seen.spot(pick)?.at ?? pick.at);
    if (!box || !to) return;
    setLabels(false);
    spun.current = false;
    setSurface({ x: to.x - box.left, y: to.y - box.top, hit: pick });
  };
  const shut = (keys: boolean) => {
    setSurface(null);
    if (spun.current) ((spun.current = false), view()?.spin(true));
    if (keys) back();
  };
  const act = (id: SurfaceId) => {
    const hit = surface?.hit ?? null;
    shut(true);
    if (id === "lens" || id === "probe" || id === "ruler") return void (hit && use(id, hit));
    if (id === "isolate") return void (hit && alone(hit.part));
    if (id === "all") return void p.setHidden(new Set());
    if (id === "frame") return void (p.fit(), setSide("front"));
    if (id === "tools") return void here.current?.parentElement?.querySelector<HTMLElement>("[data-stage-rail] button")?.focus();
    toggle(id === "sides" ? "view" : id === "light" ? "studio" : "views");
  };
  /** The saved view whose removal waits for a second press. */
  const [letGo, setLetGo] = useState<number | null>(null);
  // Another model: the camera is where a fit puts it, and the turntable was the other one's.
  useEffect(() => {
    setSide("front");
    // The keyboard was on the turntable's scale: it stays with the stage.
    if (document.activeElement?.closest("[data-stage-turntable]") && here.current?.parentElement?.contains(document.activeElement)) back();
    setTurntable(false);
    setMode(null); // its points were on the other model
    setLabels(false); // and the labels were of its parts
    setSurface(null); // and so was the menu's place
    spun.current = false;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.of]);
  // The stage over the whole window is left with Escape, unless a list of these tools is open (that closes first).
  useEffect(() => {
    if (!p.wide) return;
    const key = (e: KeyboardEvent) => {
      // A window over the stage (Capture's) takes its own Escape: one press never closes it and leaves the wide stage too.
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector('[aria-modal="true"]')) return;
      e.preventDefault();
      p.setWide(false);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [p.wide]); // eslint-disable-line react-hooks/exhaustive-deps

  // Single keys, only while the stage itself has the keyboard: a tool, a list or a box of these keeps its own keys.
  p.keyed.current = (e) => {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || e.nativeEvent.isComposing) return;
    if ((e.target as HTMLElement).closest("button, input, select, textarea, [role=menu], [role=dialog], [role=slider], [contenteditable=true]")) return;
    const took = () => (e.preventDefault(), e.stopPropagation());
    // The surface menu is open and the keyboard is not in it (a press on the stage's edge took it): only Escape acts.
    if (surface) return void (e.key === "Escape" && (took(), shut(true)));
    // The tools out of sight: H or Escape brings them back, and a tool's own key brings them back and acts.
    if (p.clean && e.key === "Escape") return void (took(), hide(false));
    if (mode && e.key === "Escape") return void (took(), use(null));
    // Shift+F10 or the menu key: the surface menu for what is at the middle of the stage.
    if (isMenuKey(e)) return void (took(), askSurface(null));
    // The arrows go round the model or slide the picture; R is the turntable, H the tools out of sight and back.
    const nav = e.repeat && !e.key.startsWith("Arrow") ? null : navKey(e.key, e.shiftKey);
    if (nav?.kind === "hide") return void (took(), hide(!p.clean));
    if (nav && p.zoom !== null) {
      took();
      if (nav.kind === "nudge") return void view()?.nudge(nav.yaw, nav.pitch, nav.pan);
      if (nav.kind === "tool") return void use(mode === nav.tool ? null : nav.tool);
      return void (p.setClean(false), turn(!turntable));
    }
    // I names the parts the picture shows, and takes the names away again; Escape takes them away too.
    if (labels && e.key === "Escape") return void (took(), label(false));
    if (isLabelKey(e) && p.zoom !== null) return void (took(), label(!labels));
    // X is the exploded view; where the model is one part the key does nothing, and its button says why.
    if (p.explode && p.zoom !== null && isExplodeKey(e)) return void (took(), p.explode.off === null && explode());
    // Shift with 1 to 4 comes back to a saved view (an empty place does nothing), B opens their list.
    const slot = viewSlotOf(e.code, e.shiftKey);
    if (p.views && p.zoom !== null && (slot !== null || (!e.shiftKey && e.key.toLowerCase() === "b"))) {
      took();
      if (slot !== null) return void p.views.recall(slot);
      return void (p.setClean(false), setTurntable(false), toggle("views"));
    }
    if (e.shiftKey && slot !== null) return; // never a side: the digit is a view's here
    const key = stageKey(e.key, SIDES.length);
    if (!key || (key.kind !== "grid" && p.zoom === null)) return; // no model drawn: only the ground has a key
    e.preventDefault();
    e.stopPropagation();
    if (key.kind === "side") (p.face(SIDES[key.at]![0]), setSide(SIDES[key.at]![0]));
    else if (key.kind === "fit") (p.fit(), setSide("front"), mode === "lens" && setMode(null)); // the lens was of the view before
    else if (key.kind === "zoom") p.zoomTo(zoomStep(p.zoom!, key.by));
    else if (key.kind === "whole") p.zoomTo(100);
    else p.setDisplay({ ...p.display, grid: !p.display.grid });
  };

  const changed = changedOf(p.display);
  const shown = p.parts.length - p.hidden.size;
  const one = (i: number) => {
    const next = new Set(p.hidden);
    if (!next.delete(i)) next.add(i);
    p.setHidden(next);
  };
  // The inspection tools at the right edge (v31's column). A button here always does something, or says why not
  // (the exploded view of a model that is one part).
  const rail: RailTool[] = [
    { id: "geometry", icon: Layers3, name: p.hidden.size ? `Inspect geometry · ${shown} of ${p.parts.length}` : "Inspect geometry", says: "The model's parts: show or hide each", open: open === "geometry", lit: p.hidden.size > 0, run: () => (setTurntable(false), toggle("geometry")) },
    { id: "lens", icon: ScanSearch, name: "Detail lens", says: "The picture larger round a point of the model", keys: "Z", pressed: mode === "lens", off: p.zoom === null ? NOTHING : null, run: () => use(mode === "lens" ? null : "lens") },
    { id: "probe", icon: Pipette, name: "Surface probe", says: "What a place of the model is: its part, its triangle, its texture's colour there", keys: "P", pressed: mode === "probe", off: p.zoom === null ? NOTHING : null, run: () => use(mode === "probe" ? null : "probe") },
    ...(p.explode ? [{ id: "explode", icon: Component, name: "Exploded view", says: "The model's parts drawn apart in a room of their own, each to be chosen and seen alone", keys: "X", off: p.zoom === null ? NOTHING : p.explode.off, run: () => explode() }] : []),
    { id: "ruler", icon: RulerIcon, name: "Ruler", says: "How far two points of the model are apart", keys: "M", pressed: mode === "ruler", off: p.zoom === null ? NOTHING : null, run: () => use(mode === "ruler" ? null : "ruler") },
    // The pointer's way is Shift with a right press on a place of the model; this one asks for the middle of the stage.
    { id: "surface", icon: MousePointerClick, name: "Surface actions", says: "What can be done with a place of the model: Shift and a right press on it, or Shift+F10 on the stage for its middle", open: surface !== null, off: p.zoom === null ? NOTHING : null, run: () => (surface ? shut(false) : askSurface(null)) },
    { id: "hide", icon: EyeOff, name: "Hide tools", says: "Hide the stage's tools: the model alone", keys: "H", apart: true, run: () => hide(true) },
  ];
  // The lower left beside the pose bar in the middle: the wider that bar (a character's name and pose on it), the
  // sooner - and + give way (their keys and the wheel stay) and the axes are drawn smaller, then not at all.
  // [- and +, the axes], by the stage's width.
  const room = p.equip?.on ? ["@max-[820px]:hidden", "@max-[700px]:size-[38px] @max-[660px]:hidden"]
    : p.equip ? ["@max-[720px]:hidden", "@max-[600px]:size-[38px] @max-[570px]:hidden"]
    : ["@max-[560px]:hidden", "@max-[655px]:size-[38px] @max-[520px]:hidden"];
  // Out of sight, the tools leave one way back (v31's "Tools H"); their keys still act.
  if (p.clean)
    return (
      <>
        <span ref={here} hidden />
        <button type="button" data-stage-tool="tools-back" title="Bring the stage's tools back (H or Escape on the stage)" onClick={() => hide(false)} className="studio-hud absolute top-3 right-3 z-[3] inline-flex h-[30px] items-center gap-2 rounded-md px-2.5 text-xs font-medium text-text-0 hover:border-gold">
          <Eye size={15} strokeWidth={1.75} aria-hidden />
          Tools
          <kbd aria-hidden className="font-mono text-2xs text-text-2">H</kbd>
        </button>
      </>
    );
  return (
    <>
      <span ref={here} hidden />
      {/* The tool in use stands first: one Tab from the model reaches its aim mark, its pin or its buttons. */}
      {surface && p.zoom !== null && <SurfaceMenu at={surface} parts={p.parts} look={p.look} run={act} close={shut} lines={surfaceEntries({ hit: surface.hit !== null, parts: p.parts.length, hidden: p.hidden.size, views: p.views !== undefined })} />}
      {labels && p.zoom !== null && (
        <PartLabels look={p.look} parts={p.parts} choose={chooseLabel} close={() => label(false)} frame={() => (p.fit(), setSide("front"))} point={p.point}
          details={p.owner === undefined ? undefined : { tableId: p.owner, run: (what, pick) => (what === "isolate" ? (label(false), alone(pick.part)) : use(what, pick)) }} />
      )}
      {mode === "ruler" && p.zoom !== null && <Ruler look={p.look} press={p.pressed} close={() => use(null)} from={from} />}
      {mode === "probe" && p.zoom !== null && (
        <Probe look={p.look} press={p.pressed} close={() => use(null)} parts={p.parts} from={from} isolate={(part) => (alone(part), use(null))} />
      )}
      {mode === "lens" && p.zoom !== null && (
        <Lens look={p.look} press={p.pressed} close={() => use(null)} parts={p.parts} from={from}
          frame={(at, factor) => (view()?.aimAt(at, framedZoom(p.zoom ?? 100, factor, ZOOMS[ZOOMS.length - 1]!)), use(null))} />
      )}
      <div role="group" aria-label="View settings" className="studio-hud absolute top-3 left-3 z-[1] flex items-center gap-0.5 rounded-md p-0.5">
        <Tool id="view" icon={Box} name={SIDES.find(([s]) => s === side)![1]} caret open={open === "view"} title="The side the model is seen from" onClick={() => toggle("view")} />
        <span aria-hidden className="h-4 w-px bg-line" />
        <Tool id="studio" icon={Sun} name={studioName(p.studio)} caret open={open === "studio"} pressed={isLitAnew(p.studio)} title="How the stage is lit: the lamps and the brightness" onClick={() => toggle("studio")} />
        <span aria-hidden className="h-4 w-px bg-line" />
        <Tool id="display" icon={Orbit} name={changed ? `Display · ${changed}` : "Display"} caret open={open === "display"} pressed={changed > 0} title="How the model is drawn: textures, wireframe, ground grid, both sides" onClick={() => toggle("display")} />
      </div>
      <div role="group" aria-label="Camera tools" className="studio-hud absolute top-3 right-3 z-[1] flex items-center gap-0.5 rounded-md p-0.5">
        <Tool id="labels" icon={Tags} name="Parts" label="Label model parts" pressed={labels} off={p.zoom === null ? NOTHING : null} title="Label model parts: each part the picture shows is named on the stage (I on the stage). Showing and hiding parts is Inspect geometry, in the column below" onClick={() => label(!labels)} />
        {p.views && p.zoom !== null && <Tool id="views" icon={Bookmark} name={viewCount(p.views.kept) ? String(viewCount(p.views.kept)) : undefined} open={open === "views"} pressed={viewCount(p.views.kept) > 0} title="Saved views: keep the camera where it stands and come back to it (B on the stage)" onClick={() => toggle("views")} />}
        {p.capture && (p.capture.off
          ? <Tool id="capture" icon={Camera} name="Capture" title="Make the row's icon from this view" off={p.capture.off} onClick={() => undefined} />
          : p.capture.draw((ask, busy) => <Tool id="capture" icon={Camera} name="Capture" busy={busy} title="Capture icon from model: frame it, light it and set it on a backdrop, then save a PNG or make it the row's icon" onClick={ask} />))}
        <span aria-hidden className="h-4 w-px bg-line" />
        <Tool icon={Scan} title="Frame the model: the camera back where it shows all of it (F on the stage)" onClick={() => (p.fit(), setSide("front"))} />
        <Tool icon={p.wide ? Minimize2 : Maximize2} pressed={p.wide} title={p.wide ? "Back to the record view (Escape)" : "The stage over the whole window (Escape returns)"} onClick={() => p.setWide(!p.wide)} />
      </div>
      {/* The lower left, as v31 has it: the model's axes as the camera sees them, how near it is, the ground, the
          turning and the turntable. The reference steps the zoom by wheel and keys alone; here every key of the
          stage has its button, so - and + stay where there is room for them. */}
      {p.zoom !== null && !turntable && (
        <div data-stage-nav className="absolute bottom-1.5 left-3 z-[1] flex items-end gap-1.5">
        <AxisCube look={p.look} room={room[1]!} title={side === "front" ? "The model's own X, Y and Z as the camera sees them. Press for three quarters on" : "The model's own X, Y and Z as the camera sees them. Press for the front"}
          onClick={() => { const to = side === "front" ? "angle" : "front"; p.face(to); setSide(to); }} />
        <div role="group" aria-label="Zoom and ground" className="studio-hud mb-2.5 flex items-center gap-0.5 rounded-md p-0.5">
          <span className={cx("contents", room[0])}><Tool id="zoom-out" icon={Minus} title="Further away (- on the stage)" off={p.zoom <= ZOOMS[0] ? "As far away as the stage goes" : null} onClick={() => p.zoomTo(zoomStep(p.zoom!, -1))} /></span>
          <button type="button" data-stage-zoom title="How near the camera is: 100 % is where it shows the whole model. Press to go back to 100 % (0 on the stage)" aria-label={`Zoom ${p.zoom} percent: back to 100 percent`} onClick={() => p.zoomTo(100)}
            className={cx("h-7 min-w-[50px] rounded-sm px-1 font-mono text-xs transition-colors hover:bg-bg-3 hover:text-text-0", p.zoom === 100 ? "text-text-1" : "text-gold")}>
            {p.zoom} %
          </button>
          <span className={cx("contents", room[0])}><Tool id="zoom-in" icon={Plus} title="Closer (+ on the stage)" off={p.zoom >= ZOOMS[ZOOMS.length - 1]! ? "As close as the stage goes" : null} onClick={() => p.zoomTo(zoomStep(p.zoom!, 1))} /></span>
          <span aria-hidden className="h-4 w-px bg-line" />
          <Tool id="grid" icon={Grid3x3} pressed={p.display.grid} title="Ground grid and axes (G on the stage)" onClick={() => p.setDisplay({ ...p.display, grid: !p.display.grid })} />
          <Tool id="spin" icon={p.turning ? Pause : Rotate3d} pressed={p.turning} label="Keep the model turning" title={p.turning ? "Stop turning the model" : "Keep the model turning (a double click on the stage does too)"} onClick={() => view()?.spin(!p.turning)} />
          <Tool id="turntable" icon={RotateCw} title="Turntable: turn the model by degrees (R on the stage)" onClick={() => turn(true)} />
        </div>
        </div>
      )}
      {turntable && p.zoom !== null && <Turntable look={p.look} close={() => turn(false)} />}
      <StageRail tools={rail} quiet={open !== null || turntable || mode !== null || labels} />
      {p.equip && !turntable && (
        <div role="group" aria-label="On a character" data-stage-pose={p.equip.on ? "equipped" : "alone"} className="studio-hud absolute bottom-4 left-1/2 z-[1] flex -translate-x-1/2 items-center gap-0.5 rounded-md p-0.5">
          {p.equip.on ? (
            <>
              <Tool id="unequip" icon={Box} title="Return to weapon: the item alone, as the stage first shows it" onClick={() => p.equip!.set(false)} />
              <Tool id="body" icon={UserRound} name={p.equip.body ?? "Character"} label={`Switch body, now ${p.equip.body ?? "Character"}`} title="Switch body: the next character that may hold it. The bar above the stage offers every character" off={p.equip.next ? null : "No other character may hold it. The bar above the stage offers every character"} onClick={() => p.equip!.next?.()} />
              <Tool id="strike" icon={Swords} name={p.equip.attack ? "Attack" : "Ready"} label={`Switch pose, now ${p.equip.attack ? "Attack" : "Ready"}`} lit={p.equip.attack} title={p.equip.attack ? "Switch pose: back to how the character stands ready with it" : "Switch pose: the character attacks with it"} off={p.equip.strike ? null : "No attack motion to show: nothing is drawn, or this item has none on this character (a shield has none of its own)"} onClick={() => p.equip!.strike?.(!p.equip!.attack)} />
            </>
          ) : (
            <Tool id="equip" icon={UserRound} name="Equip on character" title="Preview on character: the item in the hand of a character that may hold it, as the game draws it equipped" onClick={() => p.equip!.set(true)} />
          )}
          {/* The bar's buttons are swapped in place: what the stage now shows is said. */}
          <span role="status" className="sr-only">{p.equip.on ? `Shown in the hand of ${p.equip.body ?? "a character"}` : ""}</span>
        </div>
      )}
      {p.model && !turntable && (
        // Beside the pose bar the file's name has what is left of its half of the stage (the bar is narrower without its words).
        <button type="button" title={`Open ${p.model.name} in the model editor (F6)`} onClick={p.model.open} className={cx("studio-hud absolute right-3 bottom-4 z-[1] inline-flex h-8 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-text-0 hover:border-gold", p.equip ? "max-w-[calc(50%-190px)] @max-[560px]:max-w-[calc(50%-110px)]" : "max-w-[45%]")}>
          <Box size={14} strokeWidth={1.75} className="shrink-0 text-text-2" />
          <span className="truncate">{p.model.name}</span>
          <ArrowUpRight size={13} strokeWidth={1.75} className="shrink-0 text-text-2" />
        </button>
      )}
      {open === "view" && (
        <Popover button='[data-stage-tool="view"]' label="The side the model is seen from" className="w-60 p-1" onClose={close}>
          {SIDES.map(([s, name, says], i) => (
            <button key={s} type="button" role="menuitemradio" aria-checked={side === s} title={says} className={ROW} onClick={() => (p.face(s), setSide(s), close())}>
              <Check size={13} className={cx("shrink-0 text-gold", side !== s && "invisible")} />
              <span className="flex-1">{name}</span>
              <kbd aria-hidden className="font-mono text-2xs text-text-3">{i + 1}</kbd>
            </button>
          ))}
          <p className="border-t border-line px-2 pt-1.5 pb-1 text-2xs text-text-2">The model stops turning. Drag the stage to turn it by hand; a double click turns it loose again. With the stage clicked, 1 to 5 choose a side, F frames the model, + and - step nearer and further, 0 is 100 %, G the ground grid.</p>
        </Popover>
      )}
      {open === "views" && p.views && (
        <Popover button='[data-stage-tool="views"]' label="Saved views of this model" className="w-[272px] p-2" onClose={close}>
          <p className="flex items-baseline justify-between px-0.5 pb-1.5 text-xs text-text-0">
            <span className="font-medium">Saved views</span>
            <span className="font-mono text-2xs text-text-2">{viewCount(p.views.kept)} of {VIEW_SLOTS}</span>
          </p>
          <div className="grid grid-cols-2 gap-1.5">
            {p.views.kept.map((v, i) => (
              <div key={i} className="relative">
                <button type="button" data-stage-view={v ? "kept" : "free"} title={v ? `Back to view ${i + 1} (Shift+${i + 1} on the stage)` : `Keep the camera as it stands now as view ${i + 1}`}
                  className="flex w-full flex-col overflow-hidden rounded-sm border border-line bg-bg-2 text-left hover:border-line-strong hover:bg-bg-3" onClick={() => (v ? (p.views!.recall(i), close()) : (p.views!.keep(i), setLetGo(null)))}>
                  <span className="grid h-[68px] w-full place-items-center bg-bg-0/60">
                    {v?.picture ? <img alt="" src={v.picture} className="max-h-[64px] max-w-full object-contain" /> : v ? <Box size={18} strokeWidth={1.5} className="text-text-3" /> : <Plus size={16} strokeWidth={1.75} className="text-text-2" />}
                  </span>
                  <span className="flex items-center gap-1.5 px-1.5 py-1 text-2xs text-text-1">
                    <kbd aria-hidden className="font-mono text-text-3">{i + 1}</kbd>
                    <span className="truncate">{v ? v.says : "Keep this view"}</span>
                  </span>
                </button>
                {v && (
                  <button type="button" data-stage-view-drop aria-label={letGo === i ? `Press again to let view ${i + 1} go` : `Let view ${i + 1} go`} title={letGo === i ? "Press again to let it go" : `Let view ${i + 1} go`}
                    className={cx("absolute top-1 right-1 grid size-5 place-items-center rounded-sm bg-bg-0/85 text-text-1 hover:text-text-0", letGo === i && "text-warn ring-1 ring-warn/60")} onClick={() => (letGo === i ? (p.views!.drop(i), setLetGo(null)) : setLetGo(i))}>
                    {letGo === i ? <Check size={12} /> : <X size={12} />}
                  </button>
                )}
              </div>
            ))}
          </div>
          <p className="px-0.5 pt-2 text-2xs text-text-2">Where the camera stands and how the model is turned, for this model, until the studio is closed. The light stays as it is. With the stage clicked, Shift with 1 to 4 comes back to a view.</p>
        </Popover>
      )}
      {open === "studio" && (
        <Popover button='[data-stage-tool="studio"]' label="How the stage is lit" className="w-64 p-1" onClose={close}>
          {STUDIOS.map(([k, name, says]) => (
            <button key={k} type="button" role="menuitemradio" aria-checked={p.studio.light === k} title={says} className={ROW} onClick={() => p.setStudio({ ...p.studio, light: k })}>
              <Check size={13} className={cx("shrink-0 text-gold", p.studio.light !== k && "invisible")} />
              <span className="flex-1">{name}</span>
            </button>
          ))}
          <label className="mt-1 flex items-center gap-2 border-t border-line px-2 pt-2 pb-1 text-xs text-text-1" title="How bright the picture is; a double click puts it back">
            <span className="shrink-0">Brightness</span>
            <input type="range" data-stage-gain min={GAIN.least} max={GAIN.most} step={GAIN.step} value={Math.round(gainOf(p.studio.gain) * 100)} aria-valuetext={`${Math.round(gainOf(p.studio.gain) * 100)} percent`}
              onChange={(e) => p.setStudio({ ...p.studio, gain: Number(e.target.value) / 100 })} onDoubleClick={() => p.setStudio({ ...p.studio, gain: 1 })} className="min-w-0 flex-1 accent-[var(--color-gold)]" />
            <span className="w-11 shrink-0 text-right font-mono text-2xs text-text-2">{Math.round(gainOf(p.studio.gain) * 100)} %</span>
          </label>
          <button type="button" aria-disabled={!isLitAnew(p.studio)} className={cx(ROW, "text-text-1 aria-disabled:opacity-45")} onClick={() => isLitAnew(p.studio) && p.setStudio(AS_LIT)}>
            <span className="w-[13px] shrink-0" />
            As the stage opens
          </button>
          <p className="px-2 pt-1 pb-1 text-2xs text-text-2">Only this view's light changes, for every row until the studio is closed. The game lights its models its own way.</p>
        </Popover>
      )}
      {open === "display" && (
        <Popover button='[data-stage-tool="display"]' label="How the model is drawn" className="w-64 p-1" onClose={close}>
          {DISPLAYS.filter(([k]) => k !== "both" || p.cull).map(([k, name, says]) => (
            <button key={k} type="button" role="menuitemcheckbox" aria-checked={p.display[k]} title={says} className={ROW} onClick={() => p.setDisplay({ ...p.display, [k]: !p.display[k] })}>
              <Check size={13} className={cx("shrink-0 text-gold", !p.display[k] && "invisible")} />
              <span className="flex-1">{name}</span>
            </button>
          ))}
          {/* Off, it still holds the keyboard: a disabled button would drop the focus, and Escape with it. */}
          <button type="button" aria-disabled={changed === 0} className={cx(ROW, "mt-1 border-t border-line text-text-1 aria-disabled:opacity-45")} onClick={() => changed > 0 && p.setDisplay(AS_DRAWN)}>
            <span className="w-[13px] shrink-0" />
            As the game draws it
          </button>
          <p className="px-2 pt-1 pb-1 text-2xs text-text-2">Only this view changes: the model's files stay as they are.</p>
        </Popover>
      )}
      {open === "geometry" && (
        <Popover button='[data-stage-tool="geometry"]' end label="The model's parts" className="w-64 p-1" onClose={close}>
          {p.parts.length === 0 && <p className="px-2 py-1.5 text-xs text-text-2">Nothing is drawn yet.</p>}
          <div className="max-h-72 overflow-y-auto" onMouseLeave={() => p.point(null)}>
            {p.parts.map((name, i) => {
              const off = p.hidden.has(i);
              return (
                <button key={i} type="button" role="menuitemcheckbox" aria-checked={!off} title={off ? `Show ${name}` : `Hide ${name}`} className={cx(ROW, off && "text-text-2")} onMouseEnter={() => p.point(off ? null : i)} onFocus={() => p.point(off ? null : i)} onClick={() => one(i)}>
                  {off ? <EyeOff size={13} className="shrink-0 text-text-3" /> : <Eye size={13} className="shrink-0 text-gold" />}
                  <span className="min-w-0 flex-1 truncate">{name}</span>
                </button>
              );
            })}
          </div>
          {p.parts.length > 0 && (
            <button type="button" aria-disabled={p.hidden.size === 0} className={cx(ROW, "mt-1 border-t border-line text-text-1 aria-disabled:opacity-45")} onClick={() => p.hidden.size > 0 && p.setHidden(new Set())}>
              <span className="w-[13px] shrink-0" />
              Show every part
            </button>
          )}
          {p.zoom !== null && (
            <button type="button" title="Identify visible parts: each part the picture shows is named on the stage" className={cx(ROW, "text-text-1")} onClick={() => label(true)}>
              <Tags size={13} className="shrink-0 text-text-2" />
              <span className="min-w-0 flex-1">Label model parts</span>
              <kbd aria-hidden className="grid size-[18px] shrink-0 place-items-center rounded-xs bg-bg-3 font-mono text-2xs text-text-2">I</kbd>
            </button>
          )}
        </Popover>
      )}
    </>
  );
}
