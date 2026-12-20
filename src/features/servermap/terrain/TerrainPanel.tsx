// The map tab's terrain tools: a Terrain button on the 3D page and, open, the brushes (raise, lower, smooth, flatten,
// an exact height, a plateau, terraces, noise, erosion, a ramp, a slope, any of them along a curve), the brush's shape
// and falloff, a measure of the ground, the ground slots to paint with their textures, roads and rivers as lines, and
// scatter by rule. Every stroke is one edit of the client's map, kept in the tab and saved with it; Undo takes the
// last back.

import { useEffect, useMemo, useState } from "react";
import { Mountain, Redo2, Undo2 } from "lucide-react";
import type { PlacementListInfo } from "../../../lib/api";
import { layersWith } from "../../../lib/legacy/coverApi.ts";
import { Button, cx, Switch } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { Tool } from "./brush";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { LayerPalette, SlotPicture, useSlotPictures } from "./LayerPalette";
import { AlongFields } from "./AlongFields";
import { LINE_KINDS, type LineKind } from "./along";
import { FoliageFields, GroupFields } from "./FoliageFields";
import { clientGround, meshGround, type GroundView } from "./live";
import { measuredWords } from "./measure";
import type { Dabbed } from "./sculpt";
import { LEAST_ASPECT, maskOf, MOST_ASPECT, type Mask, type ShapeKind } from "./shape";
import { useTerrain, type TerrainProps } from "./useTerrain";

const TOOLS: [Tool, string, string][] = [
  ["raise", "Raise", "Drag to raise the ground"],
  ["lower", "Lower", "Drag to lower the ground"],
  ["smooth", "Smooth", "Drag to smooth the ground"],
  ["flatten", "Flatten", "Drag to bring the ground to the height under the first click"],
  ["level", "Set height", "Drag to bring the ground to the exact height typed; Ctrl+click takes the height under the pointer"],
  ["plateau", "Plateau", "Drag to raise the ground to the height under the first click; ground that is higher stays"],
  ["terrace", "Terrace", "Drag to bring the ground to steps of the height typed"],
  ["noise", "Noise", "Drag to roughen the ground: the same bumps each time for one seed"],
  ["erode", "Erode", "Drag to let ground that is too steep slide down to its lowest neighbour"],
  ["ramp", "Ramp", "Drag from one point to another: the ground between them takes the slope from the first to the second"],
  ["slope", "Slope", "Drag from a point: the ground under the brush takes a slope of the angle typed, rising the way the drag first went"],
  ["spline", "Along a curve", "Click the ground point by point, then Finish: the brush chosen below is laid along the curve through them, as one edit"],
  ["measure", "Measure", "Click two points of the ground: the distance, the rise and the slope between them"],
  ["paint", "Paint", "Drag to paint the ground with the slot chosen"],
  ["road", "Road", "Click the ground point by point for a road or river, then Finish; drag a point of the chosen line to move it"],
  ["scatter", "Foliage", "Drag to paint the rule's area (Shift: take area away), then Fill; Ctrl+click adds a place by hand; drag a place to move it by hand; the erase brush takes places away"],
];

/** The brushes that can be laid along a curve, and the brush shapes, in words. */
const ALONG: [Dabbed, string][] = [["flatten", "A bed between the points' heights"], ["level", "The exact height"], ["raise", "Raise"], ["lower", "Lower"], ["smooth", "Smooth"], ["terrace", "Terrace"], ["noise", "Noise"], ["erode", "Erode"]];
const SHAPES: [ShapeKind, string][] = [["circle", "Circle"], ["square", "Square"], ["rect", "Rectangle"], ["mask", "Mask (a picture)"]];
/** The tools with no brush on the ground. */
const BRUSHLESS: readonly (Tool | null)[] = [null, "road", "measure"];

/** A picture file as a mask: its brightness. Null when it cannot be read as a picture. */
async function readMask(file: File): Promise<Mask | null> {
  try {
    const picture = await createImageBitmap(file), canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [picture.width, picture.height];
    const g = canvas.getContext("2d");
    if (!g) return null;
    g.drawImage(picture, 0, 0);
    return maskOf(g.getImageData(0, 0, picture.width, picture.height).data, picture.width, picture.height);
  } catch {
    return null;
  }
}

const n1 = (v: number) => (Math.round(v * 10) / 10).toFixed(1);

/** A typed number of the terrain tools. */
function Typed({ label, value, step, min, max, onChange, unit }: { label: string; value: number; step: number; min?: number; max?: number; onChange: (v: number) => void; unit?: string }) {
  return (
    <label className="flex items-center gap-2 text-xs text-text-1">
      <span className="w-16 shrink-0">{label}</span>
      <input type="number" step={step} min={min} max={max} value={value} aria-label={label} onChange={(e) => Number.isFinite(e.target.valueAsNumber) && onChange(e.target.valueAsNumber)} className="h-6 w-24 rounded-xs border border-line bg-bg-2 px-1 font-mono tabular" />
      {unit && <span className="text-text-2">{unit}</span>}
    </label>
  );
}

/** Kind of each placement list, in words. */
const KINDS: Record<PlacementListInfo["kind"], string> = { building: "Buildings", shape: "Shapes", tree: "Trees", grass: "Grass", vaniType3: "Moving models", vaniType0: "Moving models", dungeon: "Dungeon" };

export interface TerrainPanelProps extends Omit<TerrainProps, "ground" | "active"> {
  /** The map tab's ground, or the .wld page's arrays drawn by TerrainViewport in `handle`'s scene. */
  map?: ClientMap | null;
  terrain?: GroundView["terrain"] | null;
  doc: WorldDoc;
  lists: PlacementListInfo[];
  undo: () => void;
  edits: number;
  /** How many saves of the tab's edits Undo can step back over once no edit is left (useMove3D `back`). */
  back?: number;
  redo: () => void;
  /** How many edits Undo took back that Redo can make again. */
  redos: number;
  /** The key the workspace's menus open it by: its body is then a floating window, and its own button is not drawn. */
  tool?: string;
}

function Range({ label, value, min, max, step, onChange, shown }: { label: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void; shown: string }) {
  return (
    <label className="flex items-center gap-2 text-xs text-text-1">
      <span className="w-16 shrink-0">{label}</span>
      <input type="range" min={min} max={max} step={step} value={value} onChange={(e) => onChange(Number(e.target.value))} aria-label={label} className="w-28" />
      <span className="w-12 font-mono tabular">{shown}</span>
    </label>
  );
}

export default function TerrainPanel(p: TerrainPanelProps) {
  const [open, setOpen] = useShared(p.tool, false);
  const { map, terrain, handle } = p;
  const ground = useMemo(() => (map ? clientGround(map) : terrain ? meshGround(handle, terrain) : null), [map, terrain, handle]);
  const t = useTerrain({ ...p, ground, active: open });
  // Each slot's picture with the tab's edits; the 3D ground draws the same.
  const layers = useMemo(() => layersWith(p.doc.layers, p.draft?.ops ?? []), [p.doc, p.draft]);
  const { pictures, problem: slotProblem } = useSlotPictures(p.archiveId, layers, ground?.cover ?? null, () => handle.current?.draw());
  const { choose } = t;
  // Closed, no tool holds the left button.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void (open || choose(null)), [open]);
  const [maskProblem, setMaskProblem] = useState<string | null>(null);
  if (!ground) return null;
  const s = t.s;
  const slotName = (k: number) => `Slot ${k + 1}${layers[k]?.texture ? `: ${layers[k]!.texture}` : ""}`;
  const listIndex = Number(s.list.slice(5)), models = p.doc.placements[listIndex]?.names ?? [];
  /** The model a new rule places: its placement list and file. The Foliage tool's, and the Road tool's models along a line. */
  const modelPick = (
    <div className="flex flex-wrap items-center gap-1">
      <select aria-label="Placement list" value={s.list} onChange={(e) => t.set({ list: e.target.value, model: "" })} className="h-6 rounded-xs border border-line bg-bg-2 px-1">
        {p.doc.placements.map((_, k) => {
          const kind = p.lists.find((l) => l.index === k)?.kind;
          return kind === "dungeon" ? null : <option key={k} value={`place${k}`}>{kind ? KINDS[kind] : "List"} ({k + 1})</option>;
        })}
      </select>
      <input list="terrain-models" aria-label="Model" placeholder="Model file" value={s.model} onChange={(e) => t.set({ model: e.target.value })} className="h-6 min-w-0 flex-1 rounded-xs border border-line bg-bg-2 px-1" />
      <datalist id="terrain-models">{models.map((m) => <option key={m} value={m} />)}</datalist>
    </div>
  );
  /** The rules of the map: one is chosen to be made again, or to have its places moved by hand (Foliage tool). */
  const ruleList = t.rules.map((r) => {
    const hand = r.places.filter((x) => x.hand).length;
    return (
      <div key={r.rule} className="flex items-center gap-1">
        <button type="button" aria-pressed={t.chosenRule === r.rule} onClick={() => t.chooseRule(t.chosenRule === r.rule ? null : r.rule)} className={cx("flex-1 rounded-xs px-1.5 py-0.5 text-left", t.chosenRule === r.rule ? "bg-bg-3 text-gold" : "hover:bg-bg-3")}>
          {r.rule}: {r.places.length - hand} by rule, {hand} by hand, {r.more?.length ? `${r.more.length + 1} models (${[r.name, ...r.more.map((m) => m.name)].join(", ")})` : r.name}
        </button>
        <Button tone="ghost" disabled={!t.painted(r.rule)} title={t.painted(r.rule) ? "Run the rule again: the places by hand stay where they are" : "Its area is not kept: choose the rule and paint it again"} onClick={() => t.fill(r.rule)}>Run again</Button>
        <Button tone="ghost" title="Take the rule's own places away; the places by hand stay" onClick={() => t.takeRule(r)}>Take away</Button>
      </div>
    );
  });
  const sizes = !BRUSHLESS.includes(t.tool);
  // The brush whose own numbers are shown: the tool's, or the one laid along a curve.
  const acts = t.tool === "spline" ? s.along : t.tool;
  const shaped = sizes && t.tool !== "ramp";
  const pickMask = async (file: File | undefined) => {
    if (!file) return;
    const m = await readMask(file);
    setMaskProblem(m ? null : `${file.name} cannot be read as a picture.`);
    if (m) t.takeMask(file.name, m);
  };
  const body = open && (
    <Float tool={p.tool} title="Terrain">
      <div role="group" aria-label="Terrain tools" className={p.tool ? "flex max-w-md flex-col gap-2 p-2 text-xs text-text-1" : "flex flex-col gap-2 rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
        <div role="radiogroup" aria-label="Tool" className="flex flex-wrap gap-0.5">
          {TOOLS.map(([k, name, title]) => (
            <button key={k} type="button" role="radio" aria-checked={t.tool === k} title={title} onClick={() => t.choose(t.tool === k ? null : k)} className={cx("h-6 rounded-xs px-2 text-xs", t.tool === k ? "bg-gold text-gold-ink" : "bg-bg-2 text-text-1 hover:bg-bg-3")}>
              {name}
            </button>
          ))}
        </div>
        {t.tool === null && <p>Choose a tool. The left button shapes the ground; the right and middle buttons still move the camera.</p>}
        {t.tool !== null && sizes && (
          <>
            <Range label="Size" value={s.size} min={2} max={128} step={1} onChange={(size) => t.set({ size })} shown={`${s.size}`} />
            {t.tool !== "paint" && t.tool !== "scatter" && <Range label="Strength" value={s.strength} min={0.05} max={1} step={0.05} onChange={(strength) => t.set({ strength })} shown={`${Math.round(s.strength * 100)}%`} />}
          </>
        )}
        {shaped && (
          <>
            <label className="flex items-center gap-2">
              <span className="w-16 shrink-0">Shape</span>
              <select aria-label="Brush shape" value={s.shape} onChange={(e) => t.set({ shape: e.target.value as ShapeKind })} className="h-6 rounded-xs border border-line bg-bg-2 px-1">
                {SHAPES.map(([k, name]) => <option key={k} value={k}>{name}</option>)}
              </select>
            </label>
            {s.shape === "rect" && <Range label="Length" value={s.aspect} min={LEAST_ASPECT} max={MOST_ASPECT} step={0.125} onChange={(aspect) => t.set({ aspect })} shown={`${s.aspect}×`} />}
            {s.shape !== "circle" && <Range label="Turned" value={s.turn} min={0} max={175} step={5} onChange={(turn) => t.set({ turn })} shown={`${s.turn}°`} />}
            {s.shape === "mask" && (
              <div className="flex flex-wrap items-center gap-2">
                <input type="file" accept="image/*" aria-label="The mask's picture" onChange={(e) => void pickMask(e.target.files?.[0])} className="max-w-56 text-2xs" />
                <span role="status">{t.mask ? `Mask: ${t.mask}. White is the whole brush, black none of it.` : "Pick a picture: its brightness is the brush."}</span>
                {maskProblem && <span role="alert" className="text-warn">{maskProblem}</span>}
              </div>
            )}
            {s.shape !== "mask" && (t.tool !== "paint" || t.coverPaint) && t.tool !== "scatter" && (
              <Range label="Falloff" value={s.falloff} min={0} max={1} step={0.05} onChange={(falloff) => t.set({ falloff })} shown={`${Math.round(s.falloff * 100)}%`} />
            )}
          </>
        )}
        {t.tool === "spline" && (
          <>
            <label className="flex items-center gap-2">
              <span className="w-16 shrink-0">Lay</span>
              <select aria-label="The brush laid along the curve" value={s.along} onChange={(e) => t.set({ along: e.target.value as Dabbed })} className="h-6 rounded-xs border border-line bg-bg-2 px-1">
                {ALONG.map(([k, name]) => <option key={k} value={k}>{name}</option>)}
              </select>
            </label>
            <div className="flex flex-wrap items-center gap-1">
              <span role="status">{t.drawing.length ? `${t.drawing.length} points` : "Click the ground where the curve runs."}</span>
              <Button disabled={t.drawing.length < 2} onClick={t.finishSpline}>Finish</Button>
              <Button tone="ghost" disabled={!t.drawing.length} onClick={t.dropDrawing}>Cancel</Button>
            </div>
          </>
        )}
        {acts === "level" && <Typed label="Height" value={s.height} step={0.02} min={-200} max={1110} onChange={(height) => t.set({ height })} unit="the game's y; Ctrl+click takes the ground's" />}
        {acts === "terrace" && <Typed label="Step" value={s.step} step={0.5} min={0.5} max={200} onChange={(step) => t.set({ step })} unit="units a terrace is high" />}
        {acts === "noise" && (
          <>
            <Typed label="Feature" value={s.scale} step={1} min={2} max={512} onChange={(scale) => t.set({ scale })} unit="units across a bump" />
            <div className="flex items-center gap-2">
              <Typed label="Seed" value={s.seed} step={1} min={0} max={2147483647} onChange={(seed) => t.set({ seed: Math.floor(seed) })} />
              <Button tone="ghost" title="Other bumps" onClick={() => t.set({ seed: Math.floor(Math.random() * 2 ** 31) })}>New</Button>
            </div>
          </>
        )}
        {acts === "erode" && <Typed label="Holds" value={s.talus} step={1} min={0} max={89} onChange={(talus) => t.set({ talus })} unit="° the steepest slope left standing" />}
        {t.tool === "slope" && <Typed label="Angle" value={s.angle} step={1} min={-89} max={89} onChange={(angle) => t.set({ angle })} unit="° up the way the drag first goes" />}
        {t.tool === "measure" && (
          <div className="flex flex-wrap items-center gap-2">
            <p role="status" aria-label="The measure">
              {t.measure ? `${t.measureDone ? "" : "So far: "}${measuredWords(t.measure)}.` : t.measuring ? "Click the second point." : "Click the first point of the ground."}
            </p>
            {t.measuring && <Button tone="ghost" onClick={t.clearMeasure}>Clear</Button>}
          </div>
        )}
        {t.tool !== null && t.spot && t.spot.y !== null && (
          <p role="status" aria-label="The ground under the pointer" className="font-mono text-2xs text-text-2">
            Under the pointer: x {n1(t.spot.x)}, z {n1(t.spot.z)}, height {t.spot.y.toFixed(2)}{t.spot.slope === null ? "" : `, slope ${n1(t.spot.slope)}°`}
          </p>
        )}
        {t.tool !== null && t.tool !== "paint" && t.tool !== "scatter" && t.tool !== "measure" && (
          <Switch on={s.follow} onChange={(follow) => t.set({ follow })} title="The places on changed ground keep their height above it">
            Places follow the ground
          </Switch>
        )}
        {t.tool === "paint" && <LayerPalette t={t} layers={layers} pictures={pictures} archiveId={p.archiveId} edits={p.edits} fileOnly={!map} />}
        {slotProblem && t.tool === "paint" && <p role="alert" className="text-warn">{slotProblem}</p>}
        {t.tool === "road" && (
          <div role="radiogroup" aria-label="Ground slot" className="flex flex-wrap gap-1">
            <button type="button" role="radio" aria-checked={s.lineSlot === null} onClick={() => t.set({ lineSlot: null })} className={cx("h-10 rounded-xs border px-2", s.lineSlot === null ? "border-gold" : "border-line")}>
              No paint
            </button>
            {layers.map((l, k) => {
              const on = s.lineSlot === k;
              return (
                <button key={k} type="button" role="radio" aria-checked={on} disabled={!l.texture} title={l.texture ? slotName(k) : `Slot ${k + 1} has no texture`} onClick={() => t.set({ lineSlot: k })} className={cx("rounded-xs border p-0.5 disabled:opacity-30", on ? "border-gold" : "border-transparent")}>
                  <SlotPicture picture={pictures[k]} />
                </button>
              );
            })}
          </div>
        )}
        {t.tool === "paint" && (
          <p role="status">
            {t.coverPaint ? `${s.paintAs === "erase" ? "Erasing" : s.paintAs === "smooth" ? "Smoothing" : "Painting"} the coverage of ${slotName(s.slot)}` : `Painting the slot grid with ${slotName(s.slot)}`}{s.locked[s.slot] ? " (locked: no stroke changes it)" : ""}.{" "}
            {t.under !== undefined && (t.under === 255 ? "Under the pointer: no slot." : `Under the pointer: ${slotName(t.under)}.`)}{" "}
            {t.alphaUnder && t.alphaUnder.alpha !== null && `Slot ${s.slot + 1}'s coverage there: ${t.alphaUnder.alpha} of 255${t.alphaUnder.drawn ? "" : ", in a patch where the game does not draw the slot"}. `}
            Ctrl+click takes the slot under the pointer.{" "}
            {t.cover ? "The 3D view blends the slots as the game does: in rising order, each by its coverage texture's alpha, lit by the field's light texture." : map ? "The 3D view draws one slot a sample: this field has no coverage textures in the client." : "The 3D view draws one slot a sample."}
          </p>
        )}
        {t.tool === "road" && (
          <>
            <div role="radiogroup" aria-label="Kind of line" className="flex flex-wrap items-center gap-1">
              {(Object.keys(LINE_KINDS) as LineKind[]).map((k) => (
                <button key={k} type="button" role="radio" aria-checked={s.lineKind === k} onClick={() => t.set({ lineKind: k, width: LINE_KINDS[k].width, depth: LINE_KINDS[k].depth })} title={`Names the line (${k} 1) and sets its width to ${LINE_KINDS[k].width} and its depth to ${LINE_KINDS[k].depth}: both can be changed after`} className={cx("rounded-xs px-1.5 py-0.5", s.lineKind === k ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3")}>
                  {LINE_KINDS[k].label}
                </button>
              ))}
              <Switch on={s.curved} onChange={(curved) => t.set({ curved })} title="The line is the curve through the points clicked, not the straight stretches between them. A curved line keeps the curve's own points when it is laid.">Curved</Switch>
            </div>
            <Range label="Width" value={s.width} min={2} max={64} step={1} onChange={(width) => t.set({ width })} shown={`${s.width}`} />
            <Range label="Depth" value={s.depth} min={-10} max={10} step={0.5} onChange={(depth) => t.set({ depth })} shown={`${s.depth}`} />
            <div className="flex flex-wrap items-center gap-1">
              <span>{t.drawing.length ? `${t.drawing.length} points` : "Click the ground where the line runs."}</span>
              <Button disabled={t.drawing.length < 2} onClick={t.finishLine}>Finish</Button>
              <Button tone="ghost" disabled={!t.drawing.length} onClick={t.dropDrawing}>Cancel</Button>
            </div>
            {t.lines.map((l) => (
              <div key={l.line} className="flex items-center gap-1">
                <button type="button" aria-pressed={t.chosenLine === l.line} onClick={() => t.chooseLine(t.chosenLine === l.line ? null : l.line)} className={cx("flex-1 rounded-xs px-1.5 py-0.5 text-left", t.chosenLine === l.line ? "bg-bg-3 text-gold" : "hover:bg-bg-3")}>
                  {l.line}: {l.points.length} points, {l.width} wide{l.slot === null ? "" : `, ${slotName(l.slot)}`}
                </button>
                <Button tone="ghost" title="Lay it again with the width, depth and slot above" onClick={() => t.layLine(l.line, l.points)}>Redo</Button>
                <Button tone="ghost" title="Take the line away: the ground under it is as the other edits leave it" onClick={() => t.layLine(l.line, [], l)}>Take away</Button>
              </div>
            ))}
            <section aria-label="Models along the line" className="flex flex-col gap-1 border-t border-line pt-1">
              <p className="text-text-1">Models along the line: fence and wall pieces, a bridge's deck, a row of decorations. They go along the line being drawn, or along the chosen line; the dots show where before they are placed.</p>
              {modelPick}
              <GroupFields s={s} set={t.set} doc={p.doc} lists={p.lists} chosen={t.chosenRule !== null} inTurn={s.alongInTurn} />
              <AlongFields s={s} set={t.set} />
              <div className="flex flex-wrap items-center gap-1">
                <Button disabled={!t.alongReady} onClick={t.placeAlong} title={t.alongReady ? "One edit: the places become rows of their placement lists when the map is saved" : "Click two points at least, or choose a line laid before"}>
                  {t.chosenRule ? `Place ${t.chosenRule} again along ${t.drawing.length >= 2 ? "the line drawn" : (t.chosenLine ?? "the line")}` : `Place along ${t.drawing.length >= 2 ? "the line drawn" : (t.chosenLine ?? "the line")}`}
                </Button>
              </div>
              {ruleList}
            </section>
          </>
        )}
        {t.tool === "scatter" && (
          <>
            {modelPick}
            <Range label="Density" value={s.density} min={0.25} max={40} step={0.25} onChange={(density) => t.set({ density })} shown={`${s.density}`} />
            <Range label="Spacing" value={s.spacing} min={0} max={40} step={0.5} onChange={(spacing) => t.set({ spacing })} shown={`${s.spacing}`} />
            <p>Density is places per 100 by 100 units of the ground a rule may stand on; spacing the least distance between two.</p>
            <FoliageFields s={s} set={t.set} doc={p.doc} lists={p.lists} chosen={t.chosenRule !== null} />
            <div className="flex flex-wrap items-center gap-1">
              <Button disabled={t.chosenRule !== null || !t.painted(null)} onClick={() => t.fill(null)} title="A new rule over the area painted">Fill area</Button>
              <Button tone="ghost" disabled={!t.painted(t.chosenRule)} onClick={() => t.clearArea(t.chosenRule)}>Clear area</Button>
            </div>
            {ruleList}
          </>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button icon={Undo2} disabled={!p.edits && !p.back} onClick={p.undo} title={p.edits || !p.back ? "Takes the last edit of the client's map back" : "Steps back over the last save, then takes its last edit back"}>Undo</Button>
          {p.redos > 0 && <Button icon={Redo2} onClick={p.redo} title="Makes the edit Undo took back again">Redo</Button>}
          <span role="status" className="text-2xs text-text-2">Each stroke is one edit; Save keeps them with the server map.</span>
        </div>
        <p role="note" className="text-2xs text-text-2">
          Not rebuilt: the game's lightmaps and the map's minimap. The studio has no evidence of how the game makes them, so after Save they still show the old ground's light and picture.
        </p>
        {t.problem && <p role="alert" className="text-warn">{t.problem}</p>}
      </div>
    </Float>
  );
  // Opened by the workspace's menus, it is the window alone: closed, nothing.
  if (p.tool) return body || null;
  return (
    <div className="flex max-w-md flex-col gap-1.5">
      <Button icon={Mountain} aria-pressed={open} onClick={() => setOpen(!open)} title="Shape and paint the ground, lay roads and rivers, scatter models by rule">
        Terrain
      </Button>
      {body}
    </div>
  );
}
