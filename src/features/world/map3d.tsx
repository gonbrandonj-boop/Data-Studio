// The map inspector's 3D view (loaded on first use, with three.js): a field's terrain grid coloured by material slot or
// height, the visible layers as markers and box outlines in client coordinates, and the field's water plane. A
// dungeon's geometry lives in the models it references, which are not drawn: only its placements are shown.
// The old-client map page puts the game view in it (`game`, LegacyMap3D).

import { useMemo, useRef, useState, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { Box, Grid3x3, Info, Maximize, Waves } from "lucide-react";
import type { MapScene } from "../../lib/api";
import { FlyHint } from "../gameview/GameViewWords";
import type { GameStage } from "../gameview/useGameView";
import { cx, IconButton } from "../../components/ui/primitives";
import { rotatedCorners } from "../../components/WorldMap2D";
import {
  TerrainViewport,
  type TerrainGrid,
  type TerrainHandle,
  type TerrainLines,
  type TerrainMarkers,
  type TerrainPick,
  type TerrainWater,
} from "../../components/TerrainViewport";
import {
  AREA_LAYERS,
  finite3,
  fmt,
  materialColors,
  objectBox,
  objectPoint,
  type LayerDef,
  type MapSel,
  type TerrainData,
  type TerrainState,
  type V3,
  type WorldDoc,
} from "./mapModel";

function hexColor(c: string): number {
  return parseInt(c.replace("#", ""), 16) || 0xffffff;
}

/** The 12 edges of a box rotated about its minimum corner in x/z (y from minimum to maximum). */
function pushBox(out: number[], min: V3, max: V3, angle: number) {
  if (![min.x, min.y, min.z, max.x, max.y, max.z].every(Number.isFinite)) return;
  const corners = rotatedCorners({ minX: min.x, minZ: min.z, maxX: max.x, maxZ: max.z, angle: Number.isFinite(angle) ? angle : 0 });
  for (let i = 0; i < 4; i++) {
    const [ax, az] = corners[i]!;
    const [bx, bz] = corners[(i + 1) % 4]!;
    out.push(ax, min.y, az, bx, min.y, bz, ax, max.y, az, bx, max.y, bz, ax, min.y, az, ax, max.y, az);
  }
}

function pushCircle(out: number[], c: V3, r: number) {
  if (!finite3(c) || !Number.isFinite(r)) return;
  const n = 48;
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    const b = ((i + 1) / n) * Math.PI * 2;
    out.push(c.x + Math.cos(a) * r, c.y, c.z + Math.sin(a) * r, c.x + Math.cos(b) * r, c.y, c.z + Math.sin(b) * r);
  }
}

/** The game view in this 3D view: `tools` go in the tool row, `over` over the box; `box` is the box the
 *  game's picture is placed under, `stage` the scene and camera it follows, `mode` the viewport's (TerrainViewport), with
 *  `onDrawn` after each picture; `pointer` the box's pointer and key handlers (select, move and turn). */
interface Map3DGame {
  tools: ReactNode;
  over: ReactNode;
  box: RefObject<HTMLDivElement | null>;
  stage: RefObject<GameStage | null>;
  mode: "studio" | "game";
  onDrawn: (position: V3, direction: V3) => void;
  pointer: Pick<HTMLAttributes<HTMLDivElement>, "onPointerDown" | "onPointerDownCapture" | "onLostPointerCapture" | "onPointerMove" | "onPointerLeave" | "onClick" | "onKeyDown" | "tabIndex" | "role" | "aria-label" | "className">;
  /** What to frame when the view has nothing of its own: the field the game shows (three.js's space). */
  field: { min: [number, number, number]; max: [number, number, number] } | null;
}

export function Map3DView({
  doc,
  terrain,
  terrainState,
  layers,
  visible,
  selection,
  scene,
  fitKey,
  game,
}: {
  doc: WorldDoc;
  terrain: TerrainData | null;
  terrainState: TerrainState;
  layers: LayerDef[];
  visible: Record<string, boolean>;
  selection: MapSel | null;
  scene: MapScene;
  fitKey: string;
  game?: Map3DGame;
}) {
  const handle = useRef<TerrainHandle | null>(null);
  const [colorMode, setColorMode] = useState<"materials" | "heights">("materials");
  const [wireframe, setWireframe] = useState(false);
  const [grid, setGrid] = useState(false);
  const [showWater, setShowWater] = useState(true);
  const [pick, setPick] = useState<TerrainPick | null>(null);

  const grid3 = useMemo<TerrainGrid | null>(() => (terrain ? { side: terrain.side, cell: terrain.cell, heights: terrain.heights } : null), [terrain]);
  const matColors = useMemo(() => (terrain ? materialColors(terrain) : null), [terrain]);

  const shownLayers = useMemo(() => layers.filter((l) => visible[l.id] ?? l.defaultVisible), [layers, visible]);

  const markers = useMemo<TerrainMarkers[]>(() => {
    const out: TerrainMarkers[] = [];
    for (const l of shownLayers) {
      if (AREA_LAYERS.has(l.id)) continue;
      const pts: number[] = [];
      for (const row of l.rows) {
        const p = objectPoint(doc, { layer: l.id, row });
        if (p && finite3(p)) pts.push(p.x, p.y, p.z);
      }
      if (pts.length) out.push({ positions: new Float32Array(pts), color: hexColor(l.color), size: Math.max(3, (l.pointSize ?? 3) + 1) });
    }
    if (selection) {
      const p = objectPoint(doc, selection);
      if (p && finite3(p)) out.push({ positions: new Float32Array([p.x, p.y, p.z]), color: 0xffffff, size: 11 });
      if (selection.layer === "terrain" && terrain) {
        const c = selection.row % terrain.side;
        const r = Math.floor(selection.row / terrain.side);
        const y = terrain.heights[selection.row];
        if (y !== undefined) out.push({ positions: new Float32Array([c * terrain.cell, y, r * terrain.cell]), color: 0xffffff, size: 9 });
      }
    }
    return out;
  }, [shownLayers, doc, selection, terrain]);

  const lines = useMemo<TerrainLines[]>(() => {
    const out: TerrainLines[] = [];
    for (const l of shownLayers) {
      const segs: number[] = [];
      if (AREA_LAYERS.has(l.id)) {
        for (const row of l.rows) {
          const b = objectBox(doc, { layer: l.id, row });
          if (b) pushBox(segs, b.minimum, b.maximum, b.angle);
        }
      } else if (l.id === "sounds") {
        for (const row of l.rows) {
          const s = doc.sounds[row];
          if (s) pushCircle(segs, s.center, Math.abs(s.radius * 20));
        }
      }
      if (segs.length) out.push({ positions: new Float32Array(segs), color: hexColor(l.color) });
    }
    if (selection) {
      const segs: number[] = [];
      const b = objectBox(doc, selection);
      if (b) pushBox(segs, b.minimum, b.maximum, b.angle);
      if (selection.layer === "sounds") {
        const s = doc.sounds[selection.row];
        if (s) pushCircle(segs, s.center, Math.abs(s.radius * 20));
      }
      if (segs.length) out.push({ positions: new Float32Array(segs), color: 0xffffff });
    }
    return out;
  }, [shownLayers, doc, selection]);

  // OriginalWaterQuad: y = 0, x and z from -2048 to 3072, drawn in the world view of a field
  // map whose water name is set.
  const hasWater = terrain !== null && doc.water !== "" && scene === "worldView";
  const water = useMemo<TerrainWater | null>(() => (hasWater && showWater ? { y: 0, minX: -2048, maxX: 3072, minZ: -2048, maxZ: 3072 } : null), [hasWater, showWater]);
  const options = useMemo(() => ({ wireframe, grid }), [wireframe, grid]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-1.5">
        {game?.tools}
        <IconButton icon={Maximize} label="Fit the view (double-click)" onClick={() => handle.current?.fit()} />
        <IconButton icon={Box} label="Look straight down (client x right, z up)" onClick={() => handle.current?.top()} />
        {terrain && (
          <>
            <div className="mx-1 h-4 w-px bg-line-strong" />
            <div className="flex rounded-sm border border-line-strong p-0.5" role="radiogroup" aria-label="Terrain colors">
              {(
                [
                  ["materials", "Material slots"],
                  ["heights", "Heights"],
                ] as const
              ).map(([m, label]) => (
                <button
                  key={m}
                  type="button"
                  role="radio"
                  aria-checked={colorMode === m}
                  onClick={() => setColorMode(m)}
                  className={cx("rounded-xs px-2 py-0.5 text-xs", colorMode === m ? "bg-bg-4 text-gold" : "text-text-2 hover:text-text-0")}
                >
                  {label}
                </button>
              ))}
            </div>
            <IconButton icon={Grid3x3} label="Wireframe" active={wireframe} aria-pressed={wireframe} onClick={() => setWireframe(!wireframe)} />
            <button
              type="button"
              aria-pressed={grid}
              onClick={() => setGrid(!grid)}
              className={cx("rounded-sm px-2 py-0.5 text-xs", grid ? "bg-bg-4 text-gold" : "text-text-2 hover:bg-bg-3 hover:text-text-0")}
            >
              Ground grid
            </button>
            {hasWater && <IconButton icon={Waves} label={`Water plane (${doc.water})`} active={showWater} aria-pressed={showWater} onClick={() => setShowWater(!showWater)} />}
          </>
        )}
        <div className="flex-1" />
        <span className="font-mono text-2xs text-text-2 tabular">
          {pick ? `x ${fmt(pick.x, 1)} · y ${fmt(pick.y, 2)} · z ${fmt(pick.z, 1)}` : terrain ? "Point at the ground for its coordinates" : ""}
        </span>
      </div>
      {!terrain && (
        <div className="flex items-center gap-2 border-b border-line bg-bg-1/60 px-4 py-1.5 text-xs text-text-1" role="status">
          <Info size={12} className="shrink-0 text-info" />
          {!doc.field
            ? `A dungeon's geometry lives in the models it references (layout ${doc.layout || "(none)"} and the placed models), which are not drawn here: only the placements and boxes are shown.`
            : terrainState === "loading"
              ? "Reading the height grid…"
              : terrainState === "failed"
                ? "The height grid could not be read (see the notice above), so no terrain is drawn; only the placements are shown."
                : "This field holds no complete height grid, so no terrain is drawn; only the placements are shown."}
        </div>
      )}
      <div ref={game?.box} data-game-box={game ? "" : undefined} {...game?.pointer} className={cx("relative min-h-0 flex-1", game?.pointer.className)}>
        <TerrainViewport
          terrain={grid3}
          colors={colorMode === "materials" ? matColors : null}
          lines={lines}
          markers={markers}
          water={water}
          options={options}
          handle={handle}
          onPick={terrain ? setPick : undefined}
          fitKey={fitKey}
          stage={game?.stage}
          mode={game?.mode}
          onDrawn={game?.onDrawn}
          field={game?.field}
        />
        {game ? game.over : <div className="pointer-events-none absolute bottom-3 left-3"><FlyHint /></div>}
      </div>
    </div>
  );
}
