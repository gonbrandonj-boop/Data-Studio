// The map inspector's 2D view: the terrain as a background (shaded heights or material slots) and the map's objects as
// toggleable layers, in client x/z with +x right and +z up (the minimap's orientation).

import { useCallback, useEffect, useMemo, useRef, useState, type ComponentProps } from "react";
import { Info } from "lucide-react";
import type { MapView } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { cx } from "../../components/ui/primitives";
import { WorldMap2D, type MapBounds, type MapHover, type MapLayer, type MapSelection } from "../../components/WorldMap2D";
import {
  fmt,
  heightAt,
  mapBounds,
  sampleAt,
  shapeIndex,
  slotColor,
  terrainImage,
  type Background,
  type LayerDef,
  type MapDoc,
  type MapSel,
  type TerrainData,
  type TerrainState,
} from "./mapModel";

export function Map2DView({
  view,
  doc,
  layers,
  visible,
  onVisible,
  selection,
  onSelect,
  terrain,
  terrainState,
  background,
  onBackground,
  zoneMap,
  onZoneMap,
  fitKey,
  onMove,
  onKey,
  grips,
  onSize,
}: {
  view: MapView;
  doc: MapDoc;
  layers: LayerDef[];
  visible: Record<string, boolean>;
  onVisible: (id: string, on: boolean) => void;
  selection: MapSel | null;
  onSelect: (s: MapSel | null) => void;
  terrain: TerrainData | null;
  terrainState: TerrainState;
  background: Background;
  onBackground: (b: Background) => void;
  zoneMap: number | null;
  onZoneMap: (m: number | null) => void;
  fitKey: string;
  /** The selected place dragged by (dx, dz) (WorldMap2D `onMove`); without it the map only selects. */
  onMove?: (dx: number, dz: number, snap: boolean) => void;
  /** A key before the map's own (the selected place's steps): true when it was taken. */
  onKey?: (e: React.KeyboardEvent<HTMLDivElement>) => boolean;
  /** The selected box's or sound's size handles, and a drag of one (WorldMap2D `grips`, `onSize`). */
  grips?: ComponentProps<typeof WorldMap2D>["grips"];
  onSize?: ComponentProps<typeof WorldMap2D>["onSize"];
}) {
  const bounds = useMemo(() => mapBounds(view, layers), [view, layers]);
  const image = useMemo(() => (terrain && background !== "none" ? terrainImage(terrain, background) : null), [terrain, background]);
  const imageBounds = useMemo<MapBounds | null>(() => {
    if (!terrain) return null;
    const extent = (terrain.side - 1) * terrain.cell;
    const h = terrain.cell / 2;
    return { minX: -h, minZ: -h, maxX: extent + h, maxZ: extent + h };
  }, [terrain]);

  const shown = useCallback((l: LayerDef) => visible[l.id] ?? l.defaultVisible, [visible]);
  const terrainSel = selection?.layer === "terrain" ? selection.row : null;
  const mapLayers = useMemo<MapLayer[]>(() => {
    const out: MapLayer[] = layers.map((l) => ({ id: l.id, color: l.color, shapes: l.shapes, visible: shown(l), pointSize: l.pointSize }));
    if (terrainSel !== null && terrain) {
      const side = terrain.side;
      out.push({
        id: "terrain",
        color: "#ffffff",
        visible: true,
        pointSize: 4,
        // The marker sits on top: a click on it must still reach the object under it.
        pickable: false,
        shapes: [{ kind: "point", x: (terrainSel % side) * terrain.cell, z: Math.floor(terrainSel / side) * terrain.cell, label: "height sample" }],
      });
    }
    return out;
  }, [layers, shown, terrainSel, terrain]);

  const selected = useMemo<MapSelection | null>(() => {
    if (!selection) return null;
    if (selection.layer === "terrain") return { layer: "terrain", index: 0 };
    const l = layers.find((x) => x.id === selection.layer);
    if (!l) return null;
    const index = shapeIndex(l, selection.row);
    return index >= 0 ? { layer: l.id, index } : null;
  }, [selection, layers]);

  const select = useCallback(
    (s: MapSelection | null, at: { x: number; z: number; shift: boolean }) => {
      // Shift+click always takes the ground under the pointer (areas cover most of a field).
      if (at.shift && terrain) {
        const sample = sampleAt(terrain, at.x, at.z);
        if (sample) onSelect({ layer: "terrain", row: sample.index });
        return;
      }
      if (s && s.layer !== "terrain") {
        const l = layers.find((x) => x.id === s.layer);
        const row = l?.rows[s.index];
        if (l && row !== undefined) onSelect({ layer: l.id, row });
        return;
      }
      onSelect(null);
    },
    [layers, terrain, onSelect],
  );

  // The readout re-renders on its own; the map and the layer list do not follow the pointer.
  const readout = useRef<(h: MapHover | null) => void>(() => undefined);
  const hover = useCallback((h: MapHover | null) => readout.current(h), []);
  const register = useCallback((fn: (h: MapHover | null) => void) => {
    readout.current = fn;
  }, []);

  const zoneMaps = useMemo(() => {
    if (doc.kind !== "tacticsZones") return [];
    const counts = new Map<number, number>();
    for (const z of doc.zones) counts.set(z.map, (counts.get(z.map) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => a[0] - b[0]);
  }, [doc]);

  const groups = useMemo(() => {
    const g = new Map<string, LayerDef[]>();
    for (const l of layers) g.set(l.group, [...(g.get(l.group) ?? []), l]);
    return [...g.entries()];
  }, [layers]);

  const isField = doc.kind === "world" && terrain !== null;
  return (
    <div className="flex h-full min-h-0">
      <aside className="flex w-60 shrink-0 flex-col overflow-y-auto border-r border-line bg-bg-1/60" aria-label="Map layers">
        {isField && (
          <div className="border-b border-line px-3 py-2">
            <div className="mb-1 text-2xs font-semibold text-text-3">Background</div>
            <div className="flex rounded-sm border border-line-strong p-0.5" role="radiogroup" aria-label="Background">
              {(
                [
                  ["relief", "Relief"],
                  ["materials", "Materials"],
                  ["none", "None"],
                ] as [Background, string][]
              ).map(([b, label]) => (
                <button
                  key={b}
                  type="button"
                  role="radio"
                  aria-checked={background === b}
                  onClick={() => onBackground(b)}
                  className={cx("flex-1 rounded-xs px-1.5 py-0.5 text-xs", background === b ? "bg-bg-4 text-gold" : "text-text-2 hover:text-text-0")}
                >
                  {label}
                </button>
              ))}
            </div>
            {background === "relief" && terrain && (
              <div className="mt-1.5 text-2xs text-text-3 tabular">
                y {fmt(terrain.minY, 1)} to {fmt(terrain.maxY, 1)} · shaded from the north-west
              </div>
            )}
            {background === "materials" && doc.kind === "world" && <MaterialLegend doc={doc} />}
          </div>
        )}
        {doc.kind === "world" && doc.field && !terrain && (
          <div className="border-b border-line px-3 py-2 text-2xs leading-relaxed text-text-2" role="status">
            {terrainState === "loading"
              ? "Reading the height grid…"
              : terrainState === "failed"
                ? "The height grid could not be read (see the notice above): no background and no ground height."
                : "This field holds no complete height grid: no background and no ground height."}
          </div>
        )}
        {doc.kind === "tacticsZones" && (
          <div className="border-b border-line px-3 py-2">
            <label className="flex flex-col gap-1 text-2xs text-text-3">
              <span className="font-semibold">Zones of map</span>
              <select
                className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none"
                value={zoneMap === null ? "" : String(zoneMap)}
                onChange={(e) => onZoneMap(e.target.value === "" ? null : Number(e.target.value))}
              >
                <option value="">All maps ({formatCount(doc.zones.length)})</option>
                {zoneMaps.map(([m, n]) => (
                  <option key={m} value={String(m)}>
                    Map {fmt(m)} ({n})
                  </option>
                ))}
              </select>
            </label>
            <p className="mt-1.5 text-2xs leading-relaxed text-text-3">
              One file holds the zones of every map; a zone applies only on its map.
            </p>
          </div>
        )}
        {groups.map(([group, list]) => (
          <div key={group} className="border-b border-line px-2 py-2">
            <div className="mb-1 px-1 text-2xs font-semibold text-text-3">{group}</div>
            {list.map((l) => {
              const on = shown(l);
              const hidden = l.total - l.shapes.length;
              return (
                <div key={l.id} className="flex items-center gap-1">
                  <button
                    type="button"
                    role="switch"
                    aria-checked={on}
                    onClick={() => onVisible(l.id, !on)}
                    className={cx("flex min-w-0 flex-1 items-center gap-2 rounded-xs px-1 py-0.5 text-left text-xs hover:bg-bg-3", on ? "text-text-0" : "text-text-3")}
                    title={l.note}
                  >
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-[2px] border ring-1 ring-line-strong"
                      style={{ background: on ? l.color : "transparent", borderColor: l.color }}
                      aria-hidden
                    />
                    <span className="min-w-0 flex-1 truncate">{l.label}</span>
                    <span className="font-mono text-2xs text-text-2 tabular">{formatCount(l.total)}</span>
                  </button>
                  {hidden > 0 && (
                    <span className="text-2xs text-warn" title={`${hidden} row(s) have coordinates that are not finite and are not drawn`}>
                      −{hidden}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        ))}
        {layers.length === 0 && <div className="px-3 py-3 text-xs text-text-2">This kind has no map objects.</div>}
      </aside>
      <div className="relative flex min-w-0 flex-1 flex-col">
        <div className="relative min-h-0 flex-1">
          {bounds ? (
            <WorldMap2D
              bounds={bounds}
              image={image}
              imageBounds={imageBounds}
              layers={mapLayers}
              selected={selected}
              onSelect={select}
              onHover={hover}
              onMove={onMove}
              onKey={onKey}
              grips={grips}
              onSize={onSize}
              grid={isField ? 1024 : 0}
              fitKey={fitKey}
              label={doc.kind === "tacticsZones" ? "Tactics zones" : "Map"}
            />
          ) : (
            <div className="flex h-full items-center justify-center text-sm text-text-2">Nothing is placed on this map.</div>
          )}
        </div>
        <Readout register={register} layers={layers} terrain={terrain} isField={isField} moves={!!onMove} />
      </div>
    </div>
  );
}

function MaterialLegend({ doc }: { doc: Extract<MapDoc, { kind: "world" }> }) {
  const rows: [string, [number, number, number], string][] = [];
  for (let s = 0; s < 8; s++) rows.push([`Slot ${s}`, slotColor(s), doc.layers[s]?.texture || (s < doc.layers.length ? "(empty slot)" : "(no layer)")]);
  rows.push(["8 to 254", slotColor(8), "never drawn"]);
  rows.push(["255", slotColor(255), "unassigned marker"]);
  return (
    <ul className="mt-2 space-y-0.5" title="Only slots 0 to 7 draw; materials of 8 and above never set a layer block; 255 is the original's unassigned marker">
      {rows.map(([k, [r, g, b], t]) => (
        <li key={k} className="flex items-center gap-1.5 text-2xs">
          <span className="h-2.5 w-2.5 shrink-0 rounded-[2px] border border-line-strong" style={{ background: `rgb(${r},${g},${b})` }} aria-hidden />
          <span className="w-12 shrink-0 text-text-2">{k}</span>
          <span className="min-w-0 truncate font-mono text-text-1">{t}</span>
        </li>
      ))}
    </ul>
  );
}

function Readout({
  register,
  layers,
  terrain,
  isField,
  moves,
}: {
  register: (fn: (h: MapHover | null) => void) => void;
  layers: LayerDef[];
  terrain: TerrainData | null;
  isField: boolean;
  moves: boolean;
}) {
  const [h, setH] = useState<MapHover | null>(null);
  useEffect(() => {
    register(setH);
    return () => register(() => undefined);
  }, [register]);
  const y = h && terrain ? heightAt(terrain, h.x, h.z) : null;
  const sample = h && terrain ? sampleAt(terrain, h.x, h.z) : null;
  const layer = h?.hit ? layers.find((l) => l.id === h.hit!.layer) : undefined;
  const label = layer && h?.hit ? layer.shapes[h.hit.index]?.label : undefined;
  const help = ["Double-click or 0 fits the map.", "Click an object to select it.", ...(moves ? ["Drag the selected place, or press the arrows, to move it."] : []), ...(isField ? ["Shift+click the ground for a height sample."] : []), "Client x right, z up."];
  return (
    <div className="flex h-7 shrink-0 items-center gap-4 border-t border-line bg-bg-1 px-3 font-mono text-2xs text-text-2 tabular">
      {h ? (
        <>
          <span>x {fmt(h.x, 1)}</span>
          <span>z {fmt(h.z, 1)}</span>
          {terrain && (
            <span title="Ground height on the client's triangles">
              y {y === null ? "—" : fmt(y, 2)}
            </span>
          )}
          {sample && (
            <span>
              sample {sample.column}, {sample.row}
            </span>
          )}
          {layer && (
            <span className="min-w-0 truncate font-sans text-text-0">
              <span className="inline-block size-2.5 rounded-[2px] border border-line-strong align-baseline" style={{ background: layer.color }} aria-hidden /> {layer.label}: {label}
            </span>
          )}
        </>
      ) : (
        // A sentence that does not fit goes to the next line, out of sight: none is cut, and the map keeps its height.
        <span className="flex h-full min-w-0 flex-1 flex-wrap content-start gap-x-2 overflow-hidden font-sans leading-[27px] whitespace-nowrap" title={help.join(" ")}>
          <Info size={11} className="h-[27px] text-text-3" />
          {help.map((sentence) => (
            <span key={sentence}>{sentence}</span>
          ))}
        </span>
      )}
    </div>
  );
}
