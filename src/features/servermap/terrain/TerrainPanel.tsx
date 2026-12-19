// The map tab's terrain tools: a Terrain button on the 3D page and, open, the brushes (raise, lower, smooth, flatten,
// ramp), the ground slots to paint with their textures, roads and rivers as lines, and scatter by rule. Every stroke is
// one edit of the client's map, kept in the tab and saved with it; Undo takes the last back.

import { useEffect, useMemo, useRef, useState } from "react";
import { Mountain, Redo2, Undo2 } from "lucide-react";
import type { PlacementListInfo } from "../../../lib/api";
import { mapsApi, type GroundSlot } from "../../../lib/legacy/mapsApi";
import { Button, cx, Switch } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { Tool } from "./brush";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { clientGround, meshGround, type GroundView } from "./live";
import { useTerrain, type TerrainProps } from "./useTerrain";

const TOOLS: [Tool, string, string][] = [
  ["raise", "Raise", "Drag to raise the ground"],
  ["lower", "Lower", "Drag to lower the ground"],
  ["smooth", "Smooth", "Drag to smooth the ground"],
  ["flatten", "Flatten", "Drag to bring the ground to the height under the first click"],
  ["ramp", "Ramp", "Drag from one point to another: the ground between them takes the slope from the first to the second"],
  ["paint", "Paint", "Drag to paint the ground with the slot chosen"],
  ["road", "Road", "Click the ground point by point for a road or river, then Finish; drag a point of the chosen line to move it"],
  ["scatter", "Scatter", "Drag to paint the rule's area (Shift: erase), then Fill; Ctrl+click adds a place by hand; drag a place to move it by hand"],
];

/** Kind of each placement list, in words. */
const KINDS: Record<PlacementListInfo["kind"], string> = { building: "Buildings", shape: "Shapes", tree: "Trees", grass: "Grass", vaniType3: "Moving models", vaniType0: "Moving models", dungeon: "Dungeon" };

export interface TerrainPanelProps extends Omit<TerrainProps, "ground"> {
  /** The map tab's ground, or the .wld page's arrays drawn by TerrainViewport in `handle`'s scene. */
  map?: ClientMap | null;
  terrain?: GroundView["terrain"] | null;
  doc: WorldDoc;
  lists: PlacementListInfo[];
  undo: () => void;
  edits: number;
  redo: () => void;
  /** How many edits Undo took back that Redo can make again. */
  redos: number;
  /** The key the workspace's menus open it by: its body is then a floating window, and its own button is not drawn. */
  tool?: string;
}

/** A slot's texture, small. */
function SlotPicture({ slot }: { slot: GroundSlot | undefined }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current, p = slot?.picture;
    const g = c?.getContext("2d");
    if (!c || !g || !p) return;
    const source = document.createElement("canvas");
    [source.width, source.height] = [p.width, p.height];
    source.getContext("2d")?.putImageData(new ImageData(new Uint8ClampedArray(p.rgba), p.width, p.height), 0, 0);
    g.drawImage(source, 0, 0, c.width, c.height);
  }, [slot]);
  return <canvas ref={ref} width={40} height={40} aria-hidden className="size-10 rounded-xs border border-line bg-bg-3" />;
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
  const t = useTerrain({ ...p, ground });
  const [slots, setSlots] = useState<GroundSlot[]>([]);
  useEffect(() => {
    let live = true;
    if (open) mapsApi.groundTextures(p.archiveId, p.entry).then((g) => live && setSlots(g.slots), () => undefined);
    return () => void (live = false);
  }, [open, p.archiveId, p.entry]);
  const { choose } = t;
  // Closed, no tool holds the left button.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void (open || choose(null)), [open]);
  if (!ground) return null;
  const layers = p.doc.layers, s = t.s;
  const slotName = (k: number) => `Slot ${k + 1}${layers[k]?.texture ? `: ${layers[k]!.texture}` : ""}`;
  const listIndex = Number(s.list.slice(5)), models = p.doc.placements[listIndex]?.names ?? [];
  const sizes = t.tool !== "road";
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
        {t.tool !== null && t.tool !== "paint" && t.tool !== "scatter" && (
          <Switch on={s.follow} onChange={(follow) => t.set({ follow })} title="The places on changed ground keep their height above it">
            Places follow the ground
          </Switch>
        )}
        {(t.tool === "paint" || t.tool === "road") && (
          <div role="radiogroup" aria-label="Ground slot" className="flex flex-wrap gap-1">
            {t.tool === "road" && (
              <button type="button" role="radio" aria-checked={s.lineSlot === null} onClick={() => t.set({ lineSlot: null })} className={cx("h-10 rounded-xs border px-2", s.lineSlot === null ? "border-gold" : "border-line")}>
                No paint
              </button>
            )}
            {layers.map((l, k) => {
              const on = t.tool === "paint" ? s.slot === k : s.lineSlot === k;
              return (
                <button key={k} type="button" role="radio" aria-checked={on} disabled={!l.texture} title={l.texture ? slotName(k) : `Slot ${k + 1} has no texture`} onClick={() => t.set(t.tool === "paint" ? { slot: k } : { lineSlot: k })} className={cx("rounded-xs border p-0.5 disabled:opacity-30", on ? "border-gold" : "border-transparent")}>
                  <SlotPicture slot={slots[k]} />
                </button>
              );
            })}
          </div>
        )}
        {t.tool === "paint" && (
          <p role="status">
            Painting {slotName(s.slot)}. {t.under !== undefined && (t.under === 255 ? "Under the pointer: no slot." : `Under the pointer: ${slotName(t.under)}.`)} The 3D view draws the slots as the game does, one texture a sample.
          </p>
        )}
        {t.tool === "road" && (
          <>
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
          </>
        )}
        {t.tool === "scatter" && (
          <>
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
            <Range label="Density" value={s.density} min={0.25} max={40} step={0.25} onChange={(density) => t.set({ density })} shown={`${s.density}`} />
            <Range label="Spacing" value={s.spacing} min={0} max={40} step={0.5} onChange={(spacing) => t.set({ spacing })} shown={`${s.spacing}`} />
            <p>Density is places per 100 by 100 units; spacing the least distance between two.</p>
            <div className="flex flex-wrap items-center gap-1">
              <Button disabled={t.chosenRule !== null || !t.painted(null)} onClick={() => t.fill(null)} title="A new rule over the area painted">Fill area</Button>
              <Button tone="ghost" disabled={!t.painted(t.chosenRule)} onClick={() => t.clearArea(t.chosenRule)}>Clear area</Button>
            </div>
            {t.rules.map((r) => {
              const hand = r.places.filter((x) => x.hand).length;
              return (
                <div key={r.rule} className="flex items-center gap-1">
                  <button type="button" aria-pressed={t.chosenRule === r.rule} onClick={() => t.chooseRule(t.chosenRule === r.rule ? null : r.rule)} className={cx("flex-1 rounded-xs px-1.5 py-0.5 text-left", t.chosenRule === r.rule ? "bg-bg-3 text-gold" : "hover:bg-bg-3")}>
                    {r.rule}: {r.places.length - hand} by rule, {hand} by hand, {r.name}
                  </button>
                  <Button tone="ghost" disabled={!t.painted(r.rule)} title={t.painted(r.rule) ? "Run the rule again: the places by hand stay where they are" : "Its area is not kept: choose the rule and paint it again"} onClick={() => t.fill(r.rule)}>Run again</Button>
                  <Button tone="ghost" title="Take the rule's own places away; the places by hand stay" onClick={() => t.takeRule(r)}>Take away</Button>
                </div>
              );
            })}
          </>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button icon={Undo2} disabled={!p.edits} onClick={p.undo} title="Takes the last edit of the client's map back">Undo</Button>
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
