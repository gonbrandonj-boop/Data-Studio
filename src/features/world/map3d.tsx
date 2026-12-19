// The map inspector's 3D view (loaded on first use, with three.js): a field's terrain grid with its textures (an old
// client's map) or coloured by material slot or height, the visible layers as markers and box outlines in client
// coordinates, and the field's water plane. An old client's placed models and NPCs are drawn with their own models
// (clientDraw.ts); elsewhere a dungeon's geometry lives in the models it references, which are not drawn.
// The old-client map page puts the game view in it (`game`, LegacyMap3D).

import { useMemo, useRef, useState, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { Box, Grid3x3, Info, Maximize, RotateCcw, Waves } from "lucide-react";
import type { MapScene } from "../../lib/api";
import { FlyHint } from "../gameview/GameViewWords";
import type { GameStage } from "../gameview/useGameView";
import { cx, IconButton } from "../../components/ui/primitives";
import {
  TerrainViewport,
  type TerrainGrid,
  type TerrainHandle,
  type TerrainPick,
  type TerrainWater,
} from "../../components/TerrainViewport";
import {
  fmt,
  materialColors,
  type LayerDef,
  type MapSel,
  type TerrainData,
  type TerrainState,
  type V3,
  type WorldDoc,
} from "./mapModel";
import { linesOf, markersOf } from "./marks3d";
import { useClientDrawing, type ClientFile } from "./clientDraw";
import { missingText } from "../servermap/clientScene";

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
  client,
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
  /** An old client's .wld: drawn with its textures, models and NPCs. */
  client?: ClientFile;
}) {
  const handle = useRef<TerrainHandle | null>(null);
  const [colorMode, setColorMode] = useState<"textures" | "materials" | "heights">(client ? "textures" : "materials");
  const drawn = useClientDrawing(client, terrain, doc, handle, (game?.mode ?? "studio") === "studio");
  const [wireframe, setWireframe] = useState(false);
  const [grid, setGrid] = useState(false);
  const [showWater, setShowWater] = useState(true);
  const [pick, setPick] = useState<TerrainPick | null>(null);

  const grid3 = useMemo<TerrainGrid | null>(() => (terrain ? { side: terrain.side, cell: terrain.cell, heights: terrain.heights } : null), [terrain]);
  const matColors = useMemo(() => (terrain ? materialColors(terrain) : null), [terrain]);

  const shownLayers = useMemo(() => layers.filter((l) => visible[l.id] ?? l.defaultVisible), [layers, visible]);

  const markers = useMemo(() => markersOf(doc, shownLayers, selection, terrain), [shownLayers, doc, selection, terrain]);

  const lines = useMemo(() => linesOf(doc, shownLayers, selection), [shownLayers, doc, selection]);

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
                  ...(client ? ([["textures", "Textures"]] as const) : []),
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
            {client && (
              <button
                type="button"
                aria-pressed={drawn.grassOn}
                onClick={drawn.turnGrass}
                className={cx("rounded-sm px-2 py-0.5 text-xs", drawn.grassOn ? "bg-bg-4 text-gold" : "text-text-2 hover:bg-bg-3 hover:text-text-0")}
              >
                Grass
              </button>
            )}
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
          {!doc.field && client
            ? `A dungeon has no ground. Its placed models are drawn; its layout ${doc.layout || "(none)"} is not drawn here.`
            : !doc.field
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
          colors={colorMode === "heights" ? null : matColors}
          groundLook={colorMode === "textures" ? drawn.look : null}
          extra={drawn.extra}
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
        {client && (
          <div className="pointer-events-none absolute right-3 bottom-3 flex flex-col items-end gap-2 *:pointer-events-auto">
            {drawn.loading && <p role="status" className="rounded-md bg-bg-0/90 px-2 py-1 text-xs text-text-1">{`Loading the models: ${drawn.loading.done} of ${drawn.loading.total}`}</p>}
            {drawn.missing.length > 0 && (
              <details className="max-w-md rounded-md bg-bg-0/90 px-2 py-1 text-xs text-text-1">
                <summary className="cursor-pointer text-warn">{missingText(drawn.missing)}</summary>
                <ul className="mt-1 max-h-60 overflow-auto break-all" data-selectable>{drawn.missing.map((m, i) => <li key={i}>{m}</li>)}</ul>
              </details>
            )}
            {!drawn.loading && (
              <button type="button" onClick={drawn.again} className="flex items-center gap-1.5 rounded-md border border-line bg-bg-0/90 px-2 py-1 text-xs text-text-1 hover:bg-bg-3" title="Read the textures and models again">
                <RotateCcw size={12} /> Load again
              </button>
            )}
          </div>
        )}
        {game ? game.over : <div className="pointer-events-none absolute bottom-3 left-3"><FlyHint /></div>}
      </div>
    </div>
  );
}
