// A server map in 3D, in the place of its grid: every kind of row as shapes on the client's own map, a click selects one, and
// the panel beside it edits it through the table editor. The client's world\<n>.wld is the map's other half: its places
// are drawn too, and a click selects either; a client place is moved as on the .wld page (useClientPlaces), its edits
// kept in this tab and saved with it (clientHalf.ts). A portal or NPC moved on one side offers to move its other half.

import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode } from "react";
import * as THREE from "three";
import { api, errorMessage, type ServerMapView } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useKept } from "../../lib/useKept";
import { clientKey } from "../../lib/drafts";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { Loading } from "../AssetTab";
import { useAnnounce } from "../table/Announcer";
import { WAIT } from "../table/useChange";
import type { StageProps } from "../table/useStage";
import { COLOURS, drawLayers, drawMonsters, drawSelected, drawSpawns } from "./drawShapes";
import { GameViewBar } from "../gameview/GameViewBar";
import { gameHovers, hoverLabel, NOT_SHOWN, still } from "../gameview/gameView";
import type { Drafts } from "./MapField";
import { legacyGround, type ClientMap } from "./legacyGround";
import { ruledRows, type RuledRows } from "./clientModels";
import { latestLayers, type RuleOp } from "../../lib/legacy/groundApi";
import { groundId } from "../../lib/legacy/mapsApi";
import { useChanges } from "../../lib/legacy/editApi";
import { lockOf, MapPanel, TITLES } from "./MapPanel";
import { saveMapAs } from "./saveAs";
import MapStage, { type MapSource, type StageHandle } from "./MapStage";
import { PlacementCard } from "../gameview/PlacementCard";
import { footOf, hitsOf, layersOf, monstersOf, shapeOf, spawnMarks, standing as standingIn, standsAt, sunk, under, type Change, type Hit, type Kind, type Shape } from "./shapes";
import { Crowd, type Standing } from "./crowd";
import type { GameRate } from "./anim/frames";
import { MotionNote } from "./anim/MotionNote";
import { PlayRate } from "./anim/PlayRate";
import { useMapMotion } from "./anim/useMapMotion";
import { tableWrite, useDrag, type Aimed } from "./useDrag";
import { useGizmo } from "./useGizmo";
import { useGameView } from "../gameview/useGameView";
import { useActorsSwitch, useGameActors } from "../gameview/useGameActors";
import { ACTOR_LIST, CATCHING_UP } from "../gameview/actorPick";
import { MapSwitch } from "../gameview/MapSwitch";
import type { ActorRows } from "../gameview/actors";
import { readNames, tellNames } from "../table/ownNames";
import { useClientPlaces } from "./useClientPlaces";
import { useBothHalves } from "./useBothHalves";
import { gameEdits } from "../gameview/gameView";
import { lookOf } from "./clientKinds";
import { idOf, kindKey, placeKinds, rangeCutWords, thingAt, thingsOf, type PlaceKind } from "./placeLines";
import { OwnFields, type OwnProps } from "./ClientCard";
import type { PlacedEffectProps } from "./effects/PlacedEffect";
import { differs, MANY_FIELDS, manyValues, rowsKept, type ManyField } from "./tools/manyValues";
import { pathsOf } from "./atmosphere/atmosphere";
import { placeOf } from "../legacy/move3d";
import { spotOf as pickSpot } from "./tools/picked";
import type { Placed } from "./PlaceList";
import { lessLayer, NO_LAYERS, withLayer, type Layers } from "./outline";
import { useOutline } from "./useOutline";
import UnsavedOffer from "./unsaved/UnsavedOffer";
import { useUnsaved } from "./unsaved/useUnsaved";
import { useMissingFiles } from "./useMissingFiles";
import { useTacticsZones } from "./useTacticsZones";
import { PIECES, ZONES } from "./shownOnly";
import { ReadCard } from "./ReadCard";
import { useDungeonPieces } from "./useDungeonPieces";
import { useDungeonFloors } from "./dungeon/useDungeonFloors";
import { assetLines, fileMissing } from "./inspect";
import { useMapTools } from "./tools/useMapTools";
import { useRowValues } from "./walls/useRowValues";
import { hoverWords } from "./walls/values";
import { useAtmosphere } from "./atmosphere/useAtmosphere";
import { useWater } from "./water/useWater";
import { groundUnder } from "./tools/groundHit";
import { logOf } from "./tools/gestureLog";
import { nextWords } from "./historySteps";
import type { Mode as ToolMode } from "./tools/useMapTools";
import { cleanSettings, TRANSFORM_DEFAULTS } from "./tools/transform";
import { kindsOf, pickKey, shownServer } from "./tools/selection";
import { clientPick, serverPick, toggled, type Picked } from "./tools/picked";
import { ContextMenu } from "../workspace/ContextMenu";
import { modalOpen } from "../workspace/commands";
import { Floating } from "../workspace/Floating";
import { setShared, sharedValue, useShared, useSharedVersion } from "../workspace/shared";
import { GRASS_FAR_FIRST, GRASS_FAR_KEPT } from "./perf/stageInfo.ts";
import { useWorkspace, Workspace, type PanelView } from "../workspace/Workspace";
import type { PanelDef } from "../workspace/layout";
import { MapToolbar } from "./MapToolbar";
import { MapStatus } from "./MapStatus";
import { useLens } from "./useLens";
import { Minimap } from "./overlays/Minimap.tsx";
import { MINIMAP_SIZE } from "./overlays/minimapSpace.ts";
import AxisWidget from "./overlays/AxisWidget";
import { useGrid } from "./overlays/useGrid";
import { awayAt, SPEED, VIEW_NAMES as AXIS_VIEWS, VIEW_WORDS } from "./cameraViews.ts";
import { MapKeysDialog } from "./MapKeysDialog";
import { matches, shown as keyOf } from "../../lib/keyBindings";
import { mapMenus, type Act } from "./workspaceMenus";
import { mainBox, ndcAt, ONE_VIEW_ONLY, SPLITS, storedSplit, storeSplit } from "./splitViews.ts";
import { clientLayer } from "./worldWords";

const ClientCard = lazy(() => import("./ClientCard"));
const PlaceList = lazy(() => import("./PlaceList"));
const ManyCard = lazy(() => import("./ManyCard"));
const WorldTools = lazy(() => import("./WorldTools"));
const ToolRow = lazy(() => import("./tools/ToolRow"));
const TransformBar = lazy(() => import("./tools/TransformBar"));
/** Nothing hidden, nothing locked. */
const NO_KEYS: ReadonlySet<string> = new Set();
const NO_PICKS: readonly Picked[] = [];
/** One short word for exactly these things, in this order: the same for the same, another for any other (a hash of
 *  their keys with their count: a field's own state is kept by it, never a row's). */
function sameThings(keys: readonly string[]): string {
  let h = 0x811c9dc5;
  for (const key of keys) {
    for (let i = 0; i < key.length; i++) h = Math.imul(h ^ key.charCodeAt(i), 0x01000193);
    h = Math.imul(h ^ 0x7c, 0x01000193);
  }
  return `${keys.length}:${(h >>> 0).toString(36)}`;
}
/** A row of the list of everything placed, as the tools know a thing. */
const pickOf = (p: Placed): Picked => (p.kind.client ? clientPick({ layer: p.kind.id, row: p.row }) : serverPick(p.kind.id as Kind, p.row));
const WallsTools = lazy(() => import("./walls/WallsTools"));
const MeasureTool = lazy(() => import("./measure/MeasureTool"));
const ProofTools = lazy(() => import("./proof/ProofTools"));
const AtmospherePanel = lazy(() => import("./atmosphere/AtmospherePanel"));
const HearTheMap = lazy(() => import("./atmosphere/HearTheMap"));
const TerrainPanel = lazy(() => import("./terrain/TerrainPanel"));
const PlacePanel = lazy(() => import("./library/PlacePanel"));
const DungeonPanel = lazy(() => import("./dungeon/DungeonPanel"));
const FloorsPanel = lazy(() => import("./dungeon/FloorsPanel"));
const WaterPanel = lazy(() => import("./water/WaterPanel"));
const StampsPanel = lazy(() => import("./stamps/StampsPanel"));
const GeneratePanel = lazy(() => import("./generate/GeneratePanel"));
const FindReplacePanel = lazy(() => import("./replace/FindReplacePanel"));
const ProposalsPanel = lazy(() => import("./commands/ProposalsPanel"));
const HistoryPanel = lazy(() => import("./HistoryPanel"));
const SessionPanel = lazy(() => import("../../components/jobs/SessionPanel"));
const ProblemsDialog = lazy(() => import("./ProblemsDialog"));

/** The workspace's panels, each where the first layout has it. */
const PANELS: PanelDef[] = [
  { id: "outliner", name: "World Outliner", home: "left" },
  { id: "details", name: "Details", home: "right" },
  { id: "content", name: "Content Browser", home: "bottom" },
  { id: "assets", name: "Assets", home: "bottom" },
  { id: "favorites", name: "Favorites", home: "bottom" },
  { id: "recent", name: "Recent", home: "bottom" },
  { id: "history", name: "History", home: "bottom" },
  { id: "validation", name: "Validation", home: "bottom" },
  { id: "output", name: "Output", home: "bottom" },
];
/** What one Undo or Redo of the page steps: the client's map, the server map, or the list's folders and labels. */
type StepHalf = "client" | "server" | "list";
const NOTHING_CHOSEN = "Nothing is chosen";
/** The distance a perspective picture as large as the stage's orthographic one is taken from; null for a perspective one. */
const flatAway = (s: StageHandle | null) => (s && s.lens.projection === "orthographic" ? awayAt(s.lens.half, s.camera.fov) : null);
const NO_WALK = "This map has no ground or floor read to walk on";
const FLAT_IN_STUDIO = "The game's own picture is a perspective one: choose the studio's picture for this view";
const WRITING = "A change is being written";
const NO_GROUND = "no ground";
const PLAN_HELD = "The generator's plan is drawn on the ground: apply it or throw it away first.";
/** A heading in the Layers list: which file the switches under it show rows of. */
const HALF_TITLE = "px-2 pt-2 pb-0.5 text-2xs font-medium tracking-wide text-text-2";
const NONE_HIDDEN = () => false;
const NO_RULED: RuledRows[] = [];

/** The named areas lie over everything else, so they are off at first. */
const FIRST: Kind[] = ["monster_areas", "npcs", "portals", "respawn_areas", "ladders"];
/** The least that is looked at, in steps. */
const NEAR = 24;

/** How strong the walls of the areas are; the monsters are to be seen through them. */
const FILL = 0.06;

type Spot = Pick<Hit, "list" | "row">;
/** A click: the ray it went along, and what it comes after on the same spot. */
interface Click extends Aimed { after: Spot | null }

/** `archiveId`: the old client whose ground the map stands on; null for a map of a linked server folder whose client is not
 *  open. */
export default function MapPage({ tableId, archiveId, e, tools, views, onRefused, game, onStudio }: {
  tableId: number; archiveId: number | null; e: StageProps; tools: ReactNode; onRefused: (why: string) => void; game: boolean; onStudio: () => void;
  /** The tab's other ways to show the map, for the menus: `modes` but 3D, the game's picture or the studio's, and why the game's cannot be shown. */
  views: { modes: readonly string[]; pick: (mode: string) => void; setGame: (on: boolean) => void; gameWhy: string | null };
}) {
  const tables = useApp((s) => s.tablesRevision);
  const [read, setRead] = useState<{ view: ServerMapView; revision: number } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [walls, setWalls] = useState<Uint8Array | null>(null);
  const [map, setMap] = useState<ClientMap | null>(null);
  const [kinds, setKinds] = useKept<Kind[]>("server-maps:kinds", FIRST);
  const handle = useRef<StageHandle | null>(null);
  const view = read?.view ?? null, fresh = read?.revision === e.revision && !e.busy;
  const list = e.path[0] as Kind, selected: Spot | null = e.row === null ? null : { list, row: e.row };
  const [typed, setTyped] = useState(false); // a value typed on the panel is not written yet
  useEffect(() => {
    let live = true; // the latest answer wins
    api.serverMapView(tableId).then(
      (view) => {
        if (view.namesLate) void readNames(tableId); // every table's pages are then asked again, and this one
        tellNames(tableId, view.namesFailed);
        if (live) (setRead({ view, revision: e.revision }), setProblem(null));
      },
      (x: unknown) => live && setProblem(errorMessage(x)),
    );
    return () => void (live = false);
  }, [tableId, e.revision, tables]);
  useEffect(() => {
    let live = true;
    // Without them the areas have no monsters in them; the view above reports a table that cannot be read.
    api.serverMapWalls(tableId).then((bits) => live && setWalls(new Uint8Array(bits)), () => undefined);
    return () => void (live = false);
  }, [tableId, e.revision]); // a stroke is a step of the table: Undo, Redo and Revert change them

  const number = view?.number ?? null, size = view?.size ?? 0;
  // The ground is read again when the client or its change list changes.
  const archive = useApp((s) => (archiveId === null ? undefined : s.archives[archiveId])), changes = useChanges((s) => (archiveId === null ? undefined : s[archiveId]));
  const ground = groundId(archiveId, archive, changes);
  const source = useMemo<MapSource | null>(
    () => (number !== null ? { id: ground, load: (stop) => legacyGround(archiveId, number, size, stop) } : null),
    [archiveId, number, size, ground],
  );
  // The game view's look, names and card are this page's; its picture is MapStage's box.
  const stageBox = useRef<HTMLDivElement>(null);
  const refused =
    view && number === null ? "No 3D view: the file's name does not start with a map's number"
    : view && map?.field && map.extent !== size ? `No 3D view: this file is ${formatCount(size)} steps wide and your client's map ${number} is ${formatCount(map.extent)}`
    : null;
  const [snap, setSnap] = useKept("server-maps:snap", false);
  const [split, setSplit] = useState(storedSplit); // the picture's views, kept when the studio closes
  const lens = useLens(handle, !!map); // how the edited view is seen: the View menu and the status bar say it
  // The tool chosen, how the handles are set (tools/transform.ts), what is hidden and locked (tools/selection.ts), and
  // whether the handles shown are those of many (tools/useGroupGizmo.ts): a client place has its own otherwise.
  const [mode, setMode] = useState<ToolMode>("move");
  const [transformKept, setTransformKept] = useKept<unknown>("server-maps:transform", TRANSFORM_DEFAULTS);
  const transform = useMemo(() => cleanSettings(transformKept), [transformKept]);
  // Hidden and locked: what the tools hid and locked themselves (by row, let go when rows shift), and what the list's
  // folders hide and lock as layers (kept with the map and following their rows; `layered` is set once the list's
  // record is read, further down).
  const [hiddenOwn, setHiddenOwn] = useState<ReadonlySet<string>>(NO_KEYS), [lockedOwn, setLockedOwn] = useState<ReadonlySet<string>>(NO_KEYS), [grouped, setGrouped] = useState(false);
  const [layered, setLayered] = useState<Layers>(NO_LAYERS), layeredNow = useRef(layered);
  layeredNow.current = layered;
  const hidden = useMemo(() => withLayer(hiddenOwn, layered.hidden), [hiddenOwn, layered.hidden]), lockedKeys = useMemo(() => withLayer(lockedOwn, layered.locked), [lockedOwn, layered.locked]);
  const setHidden = useCallback((keys: ReadonlySet<string>) => setHiddenOwn(lessLayer(keys, layeredNow.current.hidden)), []);
  const setLockedKeys = useCallback((keys: ReadonlySet<string>) => setLockedOwn(lessLayer(keys, layeredNow.current.locked)), []);
  const groupFollow = useRef<((camera: { x: number; y: number; z: number }, far?: number | null) => void) | null>(null);
  const placeHandles = useMemo(
    () => ({
      tool: mode === "turn" ? ("turn" as const) : ("move" as const), handles: !grouped && (mode === "move" || mode === "turn"),
      local: transform.local, grid: transform.grid, step: (transform.angle * Math.PI) / 180,
      // Moving over the ground: where the pointer's ray meets the ground (tools/groundHit.ts), in the client's space.
      surface: transform.surface && map ? (ray: { from: { x: number; y: number; z: number }; way: { x: number; y: number; z: number } }) => groundUnder({ ray: { from: [ray.from.x, ray.from.y, ray.from.z], way: [ray.way.x, ray.way.y, ray.way.z] }, pixel: 0 }, map) : null,
      // A click on a model picks its place: the ray against the models' triangles (ClientMap `pickModels`).
      models: map ? (ray: { from: { x: number; y: number; z: number }; way: { x: number; y: number; z: number } }) => map.pickModels(ray) : null,
    }),
    [mode, grouped, transform, map],
  );
  const cp = useClientPlaces({ tableId, archiveId, number, ground, handle, ready: !!map && !refused, floor: map?.floor, snap, hidden, locked: lockedKeys, handles: placeHandles });
  // The models of the client's places follow the tab's edits and a drag as it runs, and a hidden place's model goes.
  // With nothing hidden the one same answer, so a move in a long list asks nothing of each of its rows.
  const hiddenPlace = useMemo(() => (hidden.size ? (layer: string, row: number) => hidden.has(`c:${layer}:${row}`) : NONE_HIDDEN), [hidden]);
  // What the tab's rules place is drawn too, as the models the save will write: on the ground as it is now.
  // So are the models of a plan the generator shows before it is kept (`planned`). `groundRead`: the ground was read
  // again with the tab's edits, and what stands on it is stood on it anew.
  const [planned, setPlanned] = useState<RuleOp[]>([]);
  const [looking, setLooking] = useState(false); // a plan of the generator is drawn on the ground: no terrain stroke is taken
  const [groundRead, setGroundRead] = useState(0);
  const ruled = useMemo(
    () => (map && (map.terrain || planned.length) ? ruledRows([...(map.terrain ? latestLayers(cp.draft?.ops ?? []).rules : []), ...planned], (x, z) => map.shownFloor(x, z, Infinity)) : NO_RULED),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [map, cp.draft, planned, groundRead],
  );
  useEffect(() => {
    if (map && cp.shown) map.syncPlaces(ruled.length ? { ...cp.shown, ruled } : cp.shown, hiddenPlace);
  }, [map, cp.shown, hiddenPlace, ruled]);
  // Game draws the client's own world\<n>.wld: without one there is nothing for it to open.
  const gameFile = useMemo(() => (cp.read && archiveId !== null ? { archiveId, entry: cp.read.entry } : undefined), [cp.read, archiveId]);
  // The game draws the client half's edits of this tab too, as Save would stage them.
  const clientEdits = useMemo(() => gameEdits(cp.draft ?? { base: null, ops: [] }, cp.read?.file.sha256 ?? ""), [cp.draft, cp.read]);
  const gv = useGameView(game && number !== null && gameFile !== undefined, number ?? 0, stageBox, handle, size, gameFile, clientEdits);
  // The monsters and NPCs of the rows read, sent to the game view; none while a value typed is not written.
  const actorRows = useMemo<ActorRows | null>(() => (read && walls ? { revision: read.revision, size: read.view.size, walls, areas: read.view.areas, npcs: read.view.npcs, hiddenShown: read.view.hiddenShown } : null), [read, walls]);
  const ga = useGameActors(gv, useActorsSwitch(), actorRows, e.revision, e.busy || typed);
  const rows = useRowValues(tableId, archiveId, e.revision);
  useEffect(() => {
    if (refused) onRefused(refused);
  }, [refused, onRefused]);
  const { deselect } = cp;
  // A server row selected (here, in the panel or the grid) lets the client's place go.
  useEffect(() => {
    if (e.row !== null) deselect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [e.row]);
  const air = useAtmosphere(), heard = air.heard;
  const stageView = useMemo(() => ({ ...gv, drawn: (...at: Parameters<typeof gv.drawn>) => (gv.drawn(...at), cp.mv.follow(at[0], flatAway(handle.current)), groupFollow.current?.(at[0], flatAway(handle.current)), heard.current?.(at[0])) }), [gv, cp.mv.follow, heard]);

  // ---- what is drawn ----
  /** The server's rows by list, the hidden ones too; `layers` is what is drawn and picked. */
  const allServer = useMemo(() => (view ? layersOf(view, new Set(kinds)) : []), [view, kinds]);
  const layers = useMemo(() => shownServer(allServer, hidden), [allServer, hidden]);
  const shapeAt = (s: Spot | null) => s && shapeOf(layers.find((l) => l.list === s.list)?.shapes ?? [], s.row);
  const shape = shapeAt(selected); // the layers' own object, so the same one until they change
  const monsters = useMemo(() => (view && map && walls ? monstersOf(view, { size: view.size, bits: walls }, map) : { all: [], wanted: 0 }), [view, map, walls]);
  const areasOn = kinds.includes("monster_areas"), npcsOn = kinds.includes("npcs");
  const [grassOn, setGrassOn] = useKept("server-maps:grass", true);
  const [minimapOn, setMinimapOn] = useKept("server-maps:minimap", true);
  const [gridOn, setGridOn] = useKept("server-maps:grid", false);
  const [axesOn, setAxesOn] = useKept("server-maps:axes", true);
  const [modelsOn, setModelsOn] = useKept("server-maps:creature-models", true);
  const [npcModelsOn, setNpcModelsOn] = useKept("server-maps:npc-models", true);
  const [spawnsOn, setSpawnsOn] = useKept("server-maps:spawn-markers", true);
  const [crowdSaid, setCrowdSaid] = useState<{ found: number; total: number; problems: string[] } | null>(null);
  useEffect(() => {
    if (!map) return;
    map.grass.visible = grassOn;
    handle.current?.draw();
  }, [map, grassOn]);
  // Who stands where: the monsters as their areas give them, the NPCs where the game stands them.
  const crowd = useMemo(() => {
    if (!view || !map || !walls) return null;
    const placed = standingIn(view.areas, { size: view.size, bits: walls }).all;
    const monsterList: Standing[] = placed.flatMap((s, i) => {
      const id = view.areas[s.area]?.monsters[s.entry]?.[1], at = monsters.all[i];
      return id === undefined || !at ? [] : [{ key: id, at, angle: s.angle, npc: false }];
    });
    const npcList: Standing[] = (layersOf(view, new Set()).find((l) => l.list === "npcs")?.shapes ?? []).flatMap((s) => {
      const npc = view.npcs[s.row];
      return npc && s.at ? [{ key: (npc.kind << 16) | npc.id, at: standsAt(map, s.at, s.guard), angle: npc.angle ?? 0, npc: true }] : [];
    });
    return [...monsterList, ...npcList];
  }, [view, map, walls, monsters]);
  const crowdDrawn = useRef<Crowd | null>(null);
  /** The monsters' dots as drawn now, and the places of the monsters drawn with their models, which have no dot. */
  const monsterDots = useRef<ReturnType<typeof drawMonsters> | null>(null);
  const modelled = useRef<ReadonlySet<Standing["at"]>>(new Set());
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || refused || archiveId === null || !crowd || !(modelsOn || npcModelsOn)) return void setCrowdSaid(null);
    const drawn = new Crowd(stage.camera.position), stop = new AbortController();
    crowdDrawn.current = drawn;
    stage.scene.add(drawn.group);
    stage.scene.onBeforeRender = () => drawn.update(stage.mode === "studio"); // the game view draws its own
    drawn.onModels = (places) => void ((modelled.current = places), monsterDots.current?.leaveOut(places));
    // Only the kinds whose models are wanted are asked for: the other is not read from the client at all.
    drawn.load(archiveId, modelsOn ? crowd.filter((c) => !c.npc) : [], npcModelsOn ? crowd.filter((c) => c.npc) : [], map.own, stop.signal, () => stage.draw()).then(
      (said) => (setCrowdSaid(said), stage.draw()),
      (x: unknown) => !stop.signal.aborted && setCrowdSaid({ found: 0, total: 0, problems: [errorMessage(x)] }),
    );
    return () => {
      stop.abort();
      crowdDrawn.current = null;
      stage.scene.onBeforeRender = () => undefined;
      modelled.current = new Set();
      monsterDots.current?.leaveOut(modelled.current);
      drawn.dispose();
      stage.draw();
    };
  }, [map, refused, archiveId, crowd, modelsOn, npcModelsOn]);
  useEffect(() => {
    crowdDrawn.current?.showKinds(areasOn, npcsOn);
    handle.current?.draw();
  }, [areasOn, npcsOn, crowd, modelsOn, npcModelsOn]);
  // What moves on the map plays while this is on and the page is seen (anim/useMapMotion.ts).
  const [playOn, setPlayOn] = useKept("server-maps:play-animations", true);
  // The frames a second the game is taken to draw: the buildings and vertex models step by them (anim/frames.ts).
  const [playRate, setPlayRate] = useKept<GameRate>("server-maps:play-rate", 60);
  const motion = useMapMotion(handle, map, crowdDrawn, playOn, playRate);
  // How far the grass is drawn (Build > Performance): the stage leaves out what is farther from the camera.
  const [grassFar] = useShared<number>(GRASS_FAR_KEPT, GRASS_FAR_FIRST);
  useEffect(() => void handle.current?.setGrassFar(grassFar), [handle, map, grassFar]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || refused) return;
    const drawn = drawLayers(layers, map, FILL);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (drawn.dispose(), stage.draw());
  }, [layers, map, refused]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || refused || !areasOn) return;
    const drawn = drawMonsters(monsters.all);
    drawn.leaveOut(modelled.current);
    monsterDots.current = drawn;
    stage.scene.add(drawn.group);
    stage.draw();
    return () => ((monsterDots.current = null), drawn.dispose(), stage.draw());
  }, [map, monsters, areasOn, refused]);
  // A mark and a few words over each monster area: what the server's file holds, where the dots are the editor's places.
  const spawns = useMemo(() => (view && map && areasOn && spawnsOn ? spawnMarks(layers, view, map) : []), [view, map, layers, areasOn, spawnsOn]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || refused || spawns.length === 0) return;
    const drawn = drawSpawns(spawns);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (drawn.dispose(), stage.draw());
  }, [map, spawns, refused]);

  // ---- typed values ----
  const open: Drafts["open"] = useRef(new Map());
  const { typing } = e;
  const drafts = useMemo<Drafts>(() => ({ open, changed: () => (typing(open.current.size > 0), setTyped(open.current.size > 0)) }), [typing]);
  useEffect(() => () => typing(false), [typing]);
  const settled = useCallback(async () => {
    for (const save of [...open.current.values()]) if (!(await save())) return false;
    return true;
  }, []);

  // ---- moving ----
  const aim = (x: { clientX: number; clientY: number; target: EventTarget | null }): Aimed | null => {
    const stage = handle.current, camera = stage?.eye, canvas = x.target;
    if (!stage || !camera || !map || !(canvas instanceof HTMLCanvasElement)) return null;
    const box = mainBox(canvas), ndc = ndcAt(canvas, x), caster = new THREE.Raycaster();
    if (!ndc) return null; // on a look-only view
    camera.updateMatrixWorld();
    caster.setFromCamera(new THREE.Vector2(...ndc), camera);
    const { origin: o, direction: d } = caster.ray;
    return { ray: { from: [o.x, o.y, -o.z], way: [d.x, d.y, -d.z] }, pixel: stage.pixel(box.height) };
  };
  const toast = useApp((s) => s.toast), announce = useAnnounce();
  const name = `${TITLES[list]?.[0]} ${e.row}`;
  const write = async (change: Change): Promise<boolean> => {
    // A ladder or portal moved on its own takes its client object or box with it, as one step of both halves (tools/ladders.ts, tools/portals.ts).
    const both = list === "ladders" && selected ? t.moveLadder(selected.row, change) : list === "portals" && selected ? t.movePortal(selected.row, change) : null;
    if (both) return both;
    const ok = await tableWrite(tableId, view, selected, layers.find((l) => l.list === list)?.count, e.run)(change);
    if (ok) announce(`${name} changed`);
    return ok;
  };
  const refuse = () => {
    toast("warn", WAIT);
    // A text that cannot be saved gets the focus, with its reason. One that is being typed is left alone.
    if (!(document.activeElement instanceof HTMLInputElement)) void settled();
  };
  const locked = () => {
    const info = useApp.getState().tables[tableId], say = (why?: string | null) => toast("warn", `${name} cannot be moved${why ? `: ${why}` : ""}`);
    if (!info?.editable) return say(info?.readOnlyReason);
    api.tableView(tableId, [list], e.row ?? 0, 1, "", []).then((grid) => say(lockOf(grid)), (x: unknown) => say(errorMessage(x)));
  };
  const halves = useBothHalves({
    view, map, file: cp.file, doc: cp.doc, read: cp.read?.file.sha256 ?? "", server: selected, client: cp.sel, editClient: cp.mv.edit,
    writeServer: async (spot, change) => {
      const ok = await tableWrite(tableId, view, spot, layers.find((l) => l.list === spot.list)?.count, e.run)(change);
      if (ok) announce(`${TITLES[spot.list][0]} ${spot.row} moved with its other half`);
      return ok;
    },
  });
  const drag = useDrag({ view, map, shape, handle, aim, fresh, write, typing: () => open.current.size > 0, refuse, locked });
  const { shape: drawnShape, free } = drag;
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || !drawnShape || refused) return;
    const drawn = drawSelected(drawnShape, map, free);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (drawn.dispose(), stage.draw());
  }, [drawnShape, map, free, refused]);

  // ---- selecting and looking ----
  /** The middle of a shape on the ground, and how wide it is. */
  const spotOf = (s: Shape | null) => {
    if (!s || !map) return null;
    const foot = s.at && footOf(map, s.at, s.guard), boxes = foot ? [foot, ...s.path].map(([x, , z]) => ({ x0: x, x1: x, y0: foot[1], z0: z, z1: z })) : s.boxes;
    const low = (k: "x0" | "y0" | "z0") => boxes.reduce((n, b) => Math.min(n, b[k]), Infinity), high = (k: "x1" | "z1") => boxes.reduce((n, b) => Math.max(n, b[k]), -Infinity);
    const x = (low("x0") + high("x1")) / 2, z = (low("z0") + high("z1")) / 2;
    return { x, y: (map.field && !s.at ? map.floor(x, z, Infinity) : null) ?? low("y0"), z, size: Math.max(NEAR, high("x1") - low("x0"), high("z1") - low("z0")) };
  };
  const lookAt = (s: Shape | null) => {
    const at = spotOf(s);
    if (at) handle.current?.goTo(at.x, at.y, at.z, at.size);
  };
  const box = useRef<HTMLDivElement>(null), editable = useApp((s) => !!s.tables[tableId]?.editable);
  const canvas = useCallback(() => box.current?.querySelector("canvas"), []);
  const g = useGizmo({
    map, handle, canvas, typing: () => open.current.size > 0, refuse, lockedServer: locked, write,
    server: selected && shape && view ? { ...selected, at: shape.at, angle: list === "npcs" ? (view.npcs[selected.row]?.angle ?? null) : null, free: drag.free && editable, name } : null,
    say: (words) => toast("warn", words), snap,
  });
  // The tool row: Select, Move, Turn, Size, many things chosen, copy and paste, new areas (tools/useMapTools.ts).
  const t = useMapTools({
    tableId, view, map, layers, handle, aim, fresh, run: e.run, server: selected && shape ? selected : null, show: (to, row) => e.show(to, row),
    client: { sel: cp.sel, doc: cp.doc, file: cp.file, read: cp.read?.file.sha256 ?? "", draft: cp.draft ?? null, layers: cp.layers, visible: cp.visible, edit: cp.mv.edit, now: cp.mv.now, ready: cp.mv.ready, deselect: cp.deselect, choose: cp.choose },
    mode, setMode, transform, snap, hidden, setHidden, locked: lockedKeys, setLocked: setLockedKeys, own: { hidden: hiddenOwn.size, locked: lockedOwn.size }, corners: (s) => map?.cornersOf(s.layer, s.row) ?? null,
    typing: () => open.current.size > 0, refuse, busy: () => g.dragging() || drag.moving || cp.mv.pointer.moving,
    ring: (on) => void g.onKey({ key: on ? "e" : "w", code: on ? "KeyE" : "KeyW", ctrlKey: false, altKey: false, metaKey: false, preventDefault: () => undefined }),
    say: (words) => toast("warn", words), announce, clientFiles: { archiveId, entry: cp.read?.entry ?? null },
  });
  groupFollow.current = t.follow;
  const manyHandles = t.grouped;
  useEffect(() => setGrouped(manyHandles), [manyHandles]);
  const flown = useRef(0);
  const onMap = (map: ClientMap | null, loaded?: boolean) => {
    if (loaded) flown.current = -1; // what is selected is looked at again
    setMap(map);
  };
  useEffect(() => {
    if (e.row === null) flown.current = e.asked;
    if (flown.current === e.asked || !map || !fresh) return;
    flown.current = e.asked;
    lookAt(shape);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [e.asked, e.row, shape, map, fresh]);

  // ---- the list of everything placed (PlaceList) ----
  /** A row of the list: chosen as a click in the picture chooses it, of either half; `look`: looked at too, as the card's "Look at it". */
  const pickPlace = async (kind: PlaceKind, row: number, look: boolean) => {
    if (hidden.has(pickKey(pickOf({ kind, row })))) return toast("info", "It is hidden, so it is not chosen: its eye in the list shows it again");
    if (!(await settled())) return;
    if (!kind.client && !fresh) return toast("warn", WAIT); // the server's rows may be on the move
    t.clear(); // as a plain click in the picture lets the many chosen go
    if (kind.client && kind.id === ZONES) {
      // A zone of the client's TacticsZone.zon is shown and looked at; it is no row of the map's own files.
      (cp.deselect(), e.show(list, null), pieces.select(null), zones.select(row));
      const at = look ? zones.look(row) : null;
      if (at) handle.current?.goTo(at.at.x, map?.floor(at.at.x, at.at.z, Infinity) ?? 0, at.at.z, at.size);
      return;
    }
    if (kind.client && kind.id === PIECES) {
      // A piece of the dungeon is the dungeon builder's to change: here its box is drawn and it is looked at.
      (cp.deselect(), e.show(list, null), zones.select(null), pieces.select(row));
      const at = look ? pieces.look(row) : null;
      if (at) handle.current?.goTo(at.at.x, at.at.y, at.at.z, at.size);
      return;
    }
    (zones.select(null), pieces.select(null));
    if (kind.client) {
      (look ? cp.select : cp.choose)({ layer: kind.id, row });
      e.show(list, null);
    } else {
      const to = kind.id as Kind;
      e.show(to, row);
      if (look) lookAt(shapeAt({ list: to, row }));
    }
  };
  const zones = useTacticsZones({ archiveId, number, handle, ready: !!map && !refused, floor: map?.floor, hidden, files: ground });
  const pieces = useDungeonPieces({ archiveId, layout: cp.doc && !cp.doc.field ? cp.doc.layout : "", handle, ready: !!map && !refused, files: ground });
  const floors = useDungeonFloors({ archiveId, layout: cp.doc && !cp.doc.field ? cp.doc.layout : "", handle, map, ready: !!map && !refused, files: ground });
  const water = useWater({ archiveId, entry: cp.read?.entry ?? null, file: cp.file ?? null, doc: cp.doc ?? null, draft: cp.draft ?? null, read: cp.read?.file.sha256 ?? "", handle, map, ready: !!map && !refused, files: ground });
  const zoneSel = zones.sel, zoneOff = zones.select, pieceSel = pieces.sel, pieceOff = pieces.select;
  // A place or a row chosen in the picture lets the zone or the piece go.
  useEffect(() => {
    if (cp.sel || selected) (zoneOff(null), pieceOff(null));
  }, [cp.sel, selected, zoneOff, pieceOff]);
  const placed = useMemo(
    () => (cp.sel ? { key: kindKey({ client: true, id: cp.sel.layer }), row: cp.sel.row } : selected ? { key: kindKey({ client: false, id: selected.list }), row: selected.row } : zoneSel !== null ? { key: kindKey({ client: true, id: ZONES }), row: zoneSel } : pieceSel !== null ? { key: kindKey({ client: true, id: PIECES }), row: pieceSel } : null),
    [cp.sel, selected, zoneSel, pieceSel],
  );
  /** The kinds of everything placed, the hidden rows too: the list's, and what its folders and labels are found by. */
  const placeLists = cp.lists, allClient = cp.allLayers, zoneLayers = zones.layers, pieceLayers = pieces.layers;
  const outlineKinds = useMemo(() => placeKinds([...allClient, ...pieceLayers, ...zoneLayers], allServer, (l) => TITLES[l as Kind][1], (l) => COLOURS[l as Kind], placeLists), [allClient, pieceLayers, zoneLayers, allServer, placeLists]);
  // The editor's own folders and labels are the map's, whichever of its files is read first.
  const outlineMap = useMemo(() => (number !== null ? { tableId, archiveId, entry: null } : null), [tableId, archiveId, number]);
  const outline = useOutline(outlineMap, outlineKinds);
  const unsaved = useUnsaved(outlineMap);
  useEffect(() => setLayered(outline.layers), [outline.layers]);
  const lacking = useMissingFiles(archiveId, cp.doc ?? null), lackingDoc = cp.doc ?? null;
  const missingPlace = useCallback((kind: PlaceKind, i: number) => !!lackingDoc && kind.client && fileMissing(lackingDoc, kind.id, kind.rows[i]!, lacking.missing), [lackingDoc, lacking.missing]);
  const pickedKeys = useMemo(() => new Set(t.picks.map(pickKey)), [t.picks]);
  // The client's rows chosen, for the Content Browser's replace.
  const libraryPicks = useMemo(() => t.picks.flatMap((p) => (p.half === "client" ? [{ layer: p.layer, row: p.row }] : [])), [t.picks]);
  // The list is drawn again only for what it shows: what it calls is the same from one drawing of the page to the next.
  const listActs = useRef({ pickPlace, add: (_: readonly Placed[], __: "toggle" | "range", ___?: boolean) => {}, hide: (_: readonly Placed[], __: boolean) => {} });
  listActs.current = {
    pickPlace,
    add: (things, how, cut) => {
      if (!drawn) return;
      // A zone of the client's TacticsZone.zon is no row the tools change: it is chosen alone, by a plain click.
      const found = things.filter((p) => !(p.kind.client && (p.kind.id === ZONES || p.kind.id === PIECES))).map(pickOf).filter((p) => !hidden.has(pickKey(p)));
      if (cut) toast("info", rangeCutWords());
      if (how === "range") return void t.take(found);
      if (found[0]) t.take(toggled(t.picks, found[0]));
    },
    hide: (things, hide) => {
      const next = new Set<string>(hidden);
      // A part of one model the page draws whole (a dungeon's piece) is not hidden alone.
      for (const p of things) if (!p.kind.fixed) (hide ? next.add(pickKey(pickOf(p))) : next.delete(pickKey(pickOf(p))));
      setHidden(next);
      // A thing its folder hides is shown by showing the folder: said, so the eye that did nothing is not a puzzle.
      const held = hide ? 0 : things.filter((p) => layered.hidden.has(pickKey(pickOf(p)))).length;
      if (held) toast("info", `${held === 1 ? "It is" : `${formatCount(held)} of them are`} in a folder that is hidden: the folder's eye in the list (grouped by my folders) shows ${held === 1 ? "it" : "them"} again`);
    },
  };
  // ---- the Details panel: the file of the place chosen, the editor's own label and folder, many chosen at once ----
  const outlineThings = useMemo(() => thingsOf(outlineKinds), [outlineKinds]);
  /** A thing chosen as the list and its record know it; null when it is not listed. */
  const thingOf = useCallback((p: Picked) => thingAt(outlineThings, idOf(outlineThings, kindKey({ client: p.half === "client", id: p.half === "client" ? p.layer : p.list }), p.row)), [outlineThings]);
  const cardSel = cp.sel, cardDoc = cp.doc ?? null;
  const asset = useMemo(() => (cardSel && cardDoc ? assetLines(cardDoc, cardSel, lacking, pathsOf) : null), [cardSel, cardDoc, lacking]);
  /** The editor's own label and folder of these things, for the cards. */
  const ownOf = (of: readonly Picked[]): OwnProps => {
    const things = of.flatMap((p) => thingOf(p) ?? []), [first] = of, kept = first ? outline.by.get(pickKey(first)) : undefined;
    return {
      of: sameThings(of.map(pickKey)), ready: outline.ready && things.length > 0, label: kept?.label ?? "", folder: kept?.folder ?? null, folders: outline.folders,
      setLabel: (text) => (things[0] ? outline.label(things[0], text) : "It is not in the list"),
      setFolder: (id) => outline.putIn(things, id),
    };
  };
  // The card's actions and what its sections read are the same objects from one drawing of the page to the next.
  const cardActs = useRef({ move: cp.mv.move, look: cp.look, close: cp.deselect, like: t.selectLike });
  cardActs.current = { move: cp.mv.move, look: cp.look, close: cp.deselect, like: t.selectLike };
  const cardMove = useCallback<typeof cp.mv.move>((change) => cardActs.current.move(change), []);
  const cardLook = useCallback(() => cardActs.current.look(), []), cardClose = useCallback(() => cardActs.current.close(), []);
  const cardLike = useCallback<typeof t.selectLike>((...a) => cardActs.current.like(...a), []);
  const cardPicks = t.picks, cardDrawn = !!map && !refused;
  const cardInspect = useMemo(() => (cardSel && archiveId !== null && cardDoc ? { archiveId, doc: cardDoc, sel: cardSel, picks: cardPicks, onAll: cardDrawn ? cardLike : undefined } : null), [cardSel, archiveId, cardDoc, cardPicks, cardDrawn, cardLike]);
  const cardRead = cp.read, tabWrite = t.write;
  const cardEffect = useMemo(() => (cardSel?.layer === "effects" && archiveId !== null && cardDoc && cardRead
    ? { archiveId, entry: cardRead.entry, doc: cardDoc, row: cardSel.row, read: cardRead.file.sha256, write: ((next, about) => tabWrite([], next, about)) as PlacedEffectProps["write"] }
    : null), [cardSel, archiveId, cardDoc, cardRead, tabWrite]);
  const cardPick = useMemo(() => (cardSel ? [clientPick(cardSel)] : selected ? [serverPick(selected.list, selected.row)] : zoneSel !== null ? [clientPick({ layer: ZONES, row: zoneSel })] : pieceSel !== null ? [clientPick({ layer: PIECES, row: pieceSel })] : []), [cardSel, selected, zoneSel, pieceSel]);
  const oneOwn = useMemo(() => (cardPick.length ? ownOf(cardPick) : null),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [cardPick, outline, thingOf]);
  const manyPicks = t.picks.length > 1 ? t.picks : NO_PICKS, cardFile = cp.file ?? null, cardOps = cp.draft?.ops;
  const manyThings = useMemo(() => manyPicks.map((p) => {
    const thing = thingOf(p);
    return { spot: pickSpot(p, layers, cardDoc), place: p.half === "client" && cardDoc ? placeOf(cardDoc, p) : null, name: thing?.name ?? "", kind: thing ? `${thing.kind.name} (${thing.kind.client ? "client" : "server"})` : "not listed" };
  }), [manyPicks, thingOf, layers, cardDoc]);
  const manyShown = useMemo(() => (manyThings.length ? manyValues(manyThings) : null), [manyThings]);
  // Which values of the many are not their file's: what the card's small arrows put back.
  const manyBack = useMemo(() => {
    const known = cardFile && rowsKept(cardOps ?? []);
    return Object.fromEntries(MANY_FIELDS.map((f) => [f, !!known && manyPicks.some((p, i) => p.half === "client" && differs(manyThings[i]!.place, f, placeOf(cardFile!, p)))])) as Record<ManyField, boolean>;
  }, [manyPicks, manyThings, cardFile, cardOps]);
  const manyOwn = useMemo(() => (manyPicks.length ? ownOf(manyPicks) : null),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [manyPicks, outline, thingOf]);
  const manyOf = useMemo(() => sameThings(manyPicks.map(pickKey)), [manyPicks]);
  const manyMixed = useMemo(() => new Set(manyPicks.map((p) => outline.by.get(pickKey(p))?.folder ?? null)).size > 1, [manyPicks, outline.by]);
  const manyActs = useRef({ set: t.setTyped, reset: t.resetTyped, clear: t.clear });
  manyActs.current = { set: t.setTyped, reset: t.resetTyped, clear: t.clear };
  const manySet = useCallback((field: ManyField, text: string) => manyActs.current.set(field, text.trim() === "" ? NaN : Number(text)), []);
  const manyReset = useCallback((field: ManyField) => (manyBack[field] ? () => void manyActs.current.reset(field) : null), [manyBack]);
  const manyClose = useCallback(() => manyActs.current.clear(), []);

  const onListPick = useCallback((kind: PlaceKind, row: number, look: boolean) => void listActs.current.pickPlace(kind, row, look), []);
  const onListAdd = useCallback((things: readonly Placed[], how: "toggle" | "range", cut?: boolean) => listActs.current.add(things, how, cut), []);
  const onListHide = useCallback((things: readonly Placed[], hide: boolean) => listActs.current.hide(things, hide), []);

  /** The last click: where, from where, and what was selected before it. */
  const last = useRef<{ x: number; y: number; from: THREE.Matrix4; before: Spot | null } | null>(null);
  const [click, setClick] = useState<Click | null>(null);
  const waiting = useRef(false), flyAfter = useRef(false); // a click is not answered yet; a second one came meanwhile
  useEffect(() => {
    if (!click || !map || !fresh) return; // rows may be on the move: their numbers count once the view has them
    setClick(null);
    waiting.current = false;
    const hit = under(hitsOf(click.ray, layers, map, click.pixel), click.after);
    e.show(hit?.list ?? list, hit?.row ?? null);
    if (flyAfter.current && hit) lookAt(shapeAt(hit));
    flyAfter.current = false;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [click, map, fresh, layers]);

  // A monster or NPC clicked in the game's picture selects its row, once the picture is known to show these rows.
  const actorHit = gv.card?.list === ACTOR_LIST ? gv.card : null, actorPick = ga.pick;
  const actorChosen = useMemo(() => actorHit && actorPick(actorHit), [actorHit, actorPick]);
  useEffect(() => {
    if (!actorChosen || actorChosen === CATCHING_UP) return;
    e.show(actorChosen.list, actorChosen.row);
    gv.closeCard();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [actorChosen]);

  const down = useRef({ x: 0, y: 0 });
  const serverUnder = (x: MouseEvent<HTMLDivElement>) => {
    const s = aim(x);
    return s && map ? under(hitsOf(s.ray, layers, map, s.pixel)) : null;
  };
  /** Alt and the left button turn the camera about what is chosen, else about what it looks at. The press is the
   *  camera's: no tool or pick takes it. On a handle of what is chosen it is the handle's, and is left alone: where a
   *  drag moves the thing, it stays with Alt and a copy of it goes (tools/altCopy.ts); a turn or a size is as without Alt. */
  const orbit = (x: PointerEvent<HTMLDivElement>) => {
    const stage = handle.current;
    if (!stage || x.button !== 0 || !x.altKey || !(x.target instanceof HTMLCanvasElement)) return false;
    if (g.hot() || cp.mv.holds(x) || t.holds(x)) return false;
    x.stopPropagation();
    x.preventDefault();
    down.current = { x: x.clientX, y: x.clientY }; // the click after a turn is no pick; one where it was pressed still is
    const at = cp.sel ? cp.at() : spotOf(shape);
    stage.orbit(x.nativeEvent, at && new THREE.Vector3(at.x, at.y, -at.z));
    return true;
  };
  const onClick = async (x: MouseEvent<HTMLDivElement>) => {
    if (t.onClick(x, down.current)) return;
    if (x.buttons || drag.dragged.current || g.pressed() || !still(down.current, x)) return;
    // A client place under the pointer is selected before the server's shapes; the server's row is then let go.
    // The client's boxes (portals, zones, named boxes) are taken where no server shape is under the pointer.
    // A model is taken by its triangles (ClientMap `pickModels`) unless a mark of the server's is under the pointer.
    const server = serverUnder(x), mark = !!shapeAt(server)?.at;
    if (x.detail <= 1 && cp.pick(x, down.current, !server, !mark)) {
      last.current = null;
      if (await settled()) e.show(list, null);
      return;
    }
    // The placement clicked, in the card (read only); a server thing clicked is the studio's, never the game's pick.
    if (gv.look === "game" && x.detail <= 1 && !server && x.target instanceof HTMLCanvasElement) gv.choose(x);
    const aimed = aim(x), from = handle.current?.camera.matrixWorld.clone();
    if (!aimed || !from) return;
    if (x.detail > 1) {
      if (waiting.current) return void (flyAfter.current = true);
      const before = last.current?.before;
      if (!before || !fresh) return lookAt(shape);
      // The first click of the two took the next shape under the pointer: back to the one it was on.
      e.show(before.list, before.row);
      return lookAt(shapeAt(before));
    }
    const same = last.current && still(last.current, x) && last.current.from.equals(from) ? selected : null;
    last.current = { x: x.clientX, y: x.clientY, from, before: same };
    waiting.current = true;
    flyAfter.current = false;
    if (await settled()) setClick({ ...aimed, after: same });
    else waiting.current = false;
  };

  // ---- pointing ----
  const coords = useRef<HTMLSpanElement>(null);
  const [hover, setHover] = useState<{ x: number; y: number; right: boolean; /** The pointer would move the selected shape. */ holds: boolean; text: string | null } | null>(null);
  const frame = useRef(0);
  const leave = () => {
    cancelAnimationFrame(frame.current);
    setHover(null);
    gv.pointAt(null);
  };
  useEffect(() => () => cancelAnimationFrame(frame.current), []);
  const onMove = (x: PointerEvent<HTMLDivElement>) => {
    t.onMove(x);
    cp.mv.hover(x);
    cancelAnimationFrame(frame.current);
    const box = x.currentTarget.getBoundingClientRect(), at = { clientX: x.clientX, clientY: x.clientY, target: x.target, buttons: x.buttons };
    if (x.buttons || !(x.target instanceof HTMLCanvasElement)) return leave();
    frame.current = requestAnimationFrame(() => {
      const aimed = aim(at), hit = aimed && map && under(hitsOf(aimed.ray, layers, map, aimed.pixel));
      const on = aimed && map ? groundUnder(aimed, map) : null;
      if (coords.current) coords.current.textContent = on ? `${on.x.toFixed(1)}, ${on.y.toFixed(1)}, ${on.z.toFixed(1)}` : NO_GROUND;
      const text = shapeAt(hit)?.text, holds = !!aimed && drag.holds(aimed);
      // The game names and outlines only what no studio thing or gesture has: a server thing or client place is the studio's.
      const drawing = t.mode === "area" || t.mode === "respawn" || t.mode === "soundZone" || t.mode === "namedBox";
      const gesture = holds || drawing || drag.moving || cp.mv.pointer.moving || g.dragging();
      gv.pointAt(gameHovers({ buttons: at.buttons, gesture, studio: !!hit || (cp.on && cp.mv.under(at)) }) ? at : null);
      const said = hit ? `${TITLES[hit.list][0]} ${hit.row}${text ? `: ${text}` : ""}${view ? hoverWords(rows.values, view.areas, hit.list, hit.row) : ""}` : null;
      setHover(hit || holds || gv.look === "game" ? { x: at.clientX - box.left, y: at.clientY - box.top, right: at.clientX > box.left + box.width / 2, holds, text: said } : null);
    });
  };
  /** The map as new files in a chosen folder; a value still being typed on the panel is written first, or it stops. */
  const saveAs = () => void settled().then((ok) => (ok ? saveMapAs(tableId) : undefined));
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    // A dialog over the page has the keys: the map keeps the focus behind it, and nothing there is stepped or deleted.
    if (modalOpen()) return;
    // While a handle of many chosen is held no key steps, saves or changes anything: Escape gives the drag up
    // (useGroupGizmo's own listener, before this one).
    if (t.dragging()) return void (x.key !== "Escape" && (x.preventDefault(), x.stopPropagation()));
    // Undo and Redo on the map are the toolbar's: one step of the half changed last. The key stops here, because the
    // table editor's own listener on the window would step the server map as well as the client's.
    const onMap = x.target instanceof HTMLCanvasElement || x.target === x.currentTarget;
    // Ctrl+Shift+S with the keys on the map is the map's Save as; anywhere else it stays the studio's Save all, whose
    // listener on the window this key does not reach.
    if (onMap && (x.ctrlKey || x.metaKey) && x.shiftKey && !x.altKey && x.code === "KeyS") {
      x.preventDefault();
      x.stopPropagation();
      if (!x.repeat) saveAs();
      return;
    }
    const verb = matches(x, "undo") ? "Undo" : matches(x, "redo") || matches(x, "redoAlso") ? "Redo" : null;
    if (verb && onMap) {
      x.preventDefault();
      x.stopPropagation();
      if (!(verb === "Undo" ? undoWhy : redoWhy)) step(verb, verb === "Undo" ? undoHalf : redoHalf)();
      return;
    }
    if (t.onKey(x)) return;
    // A client place selected takes the keys as on the .wld page: arrows, Page Up and Down, [ and ], Ctrl+Z.
    if (cp.sel) cp.mv.pointer.onKeyDown(x);
    if (x.defaultPrevented) return;
    // The keys are those in force (lib/keyBindings.ts). Of the gizmo's, the keyboard has the one that puts the thing on
    // the ground; `g.onKey` is the tool row's message (`ring`).
    if (!(x.target instanceof HTMLCanvasElement) || g.onGround(x)) return;
    drag.onKey(x);
    if (!matches(x, "look")) return;
    x.preventDefault();
    lookAt(shape);
  };

  // ---- history, versions, problems and notes (WorldTools) ----
  const worldMap = useMemo(() => ({ tableId, archiveId, entry: cp.read?.entry ?? null }), [tableId, archiveId, cp.read?.entry]);
  const showServer = (to: string, row: number) => (e.show(to as Kind, row), lookAt(shapeAt({ list: to as Kind, row })));
  const namedTypes = cp.doc?.namedBoxes.map((b) => b.type) ?? [];
  const here = () => {
    const b = shape?.boxes[0], c = cp.sel && cp.doc && lookOf(cp.doc, cp.sel);
    return shape?.at ? { x: shape.at[0], z: shape.at[2] } : b ? { x: (b.x0 + b.x1) / 2, z: (b.z0 + b.z1) / 2 } : c ? { x: c.at.x, z: c.at.z } : null;
  };

  /** What the pointer is on: a server thing (the studio's), else the game's placement. */
  const named = hover && (hover.text ?? hoverLabel(gv.hit, ga.known(gv.hit)));
  const focusMap = useCallback(() => canvas()?.focus({ preventScroll: true }), [canvas]);

  // ---- the workspace: menus, toolbar, docks and status bar (features/workspace) ----
  const ws = useWorkspace("data-studio:world-workspace", PANELS, settled);
  useSharedVersion(); // a tool's window opened or closed: the menus' marks
  const state = useApp((s) => s.tables[tableId]?.state), clientPending = useApp((s) => !!s.pending[clientKey(tableId)]);
  const [keysOpen, setKeysOpen] = useState(false);
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null);
  const closeMenu = useCallback(() => (setMenuAt(null), focusMap()), [focusMap]);
  // Undo and Redo step the half that changed last; a gesture of both halves steps whole (t.step).
  const clientMark = `${cp.mv.edits}:${cp.mv.redos}:${cp.mv.back}`;
  useGrid(handle, map, !!map && !refused && gridOn, size);
  // The list's folders and labels (the editor's own record, useOutline) have steps of their own: a third "half".
  const [changed, setChanged] = useState({ half: "server" as StepHalf, client: clientMark, server: e.revision, list: outline.steps });
  if (changed.client !== clientMark || changed.server !== e.revision || changed.list !== outline.steps)
    setChanged({ half: changed.client !== clientMark ? "client" : changed.server !== e.revision ? "server" : "list", client: clientMark, server: e.revision, list: outline.steps });
  if (!view)
    return (
      <div className="relative min-h-0 flex-1">
        <div className="absolute top-3 left-3 z-10">{tools}</div>
        {problem ? <p role="alert" className="p-16 text-center text-sm text-err">{problem}</p> : <Loading />}
      </div>
    );

  const drawn = !!map && !refused, none = t.count === 0;
  const key = (tool: string) => `map:${tableId}:${tool}`;
  const shown = (tool: string, value: string | true = true) => sharedValue<unknown>(key(tool), false) === value;
  /** A tool's window, opened and closed by its menu item. `value`: which of a tool's windows. */
  const win = (name: string, tool: string, value: string | true = true): Act => ({ name, on: shown(tool, value), run: () => setShared(key(tool), shown(tool, value) ? false : value) });
  const tool = (name: string, mode: ToolMode, keys?: string): Act => ({ name, keys, on: t.mode === mode, run: () => t.setMode(keys || t.mode !== mode ? mode : "move") });
  // The half that changed last steps first, while it has a step; then the client's, the server's, the list's.
  const halfOf = (client: boolean, server: boolean, list: boolean): StepHalf | null => ({ client, server, list }[changed.half] ? changed.half : client ? "client" : server ? "server" : list ? "list" : null);
  // The client's half has a step to take back while the tab holds an edit, or a save of its edits Undo can step back over.
  const undoHalf = halfOf(cp.mv.edits > 0 || cp.mv.back > 0, !!state?.canUndo, outline.steps.undo.length > 0), redoHalf = halfOf(cp.mv.redos > 0, !!state?.canRedo, outline.steps.redo.length > 0);
  const stepList = (verb: "Undo" | "Redo") => {
    const about = (verb === "Undo" ? outline.steps.undo : outline.steps.redo).at(-1)?.about;
    if (!about) return;
    (verb === "Undo" ? outline.undo : outline.redo)();
    announce(`${verb === "Undo" ? "Undone" : "Redone"}: ${about}`);
  };
  // Undo with no edit left steps back over the last save first (useMove3D `ready`): its edits are the tab's again, and
  // a gesture of both halves among them is then taken whole, as before the save.
  const stepClient = (verb: "Undo" | "Redo"): Promise<unknown> =>
    verb === "Undo" ? cp.mv.ready().then((ok) => ok && t.step(verb).then((both) => both || cp.mv.undo())) : t.step(verb).then((both) => both || cp.mv.redo());
  const step = (verb: "Undo" | "Redo", half: StepHalf | null) => () => void (half === "server" ? (verb === "Undo" ? e.undo() : e.redo()) : half === "list" ? stepList(verb) : stepClient(verb));
  const stepping = cp.mv.busy || e.busy;
  const undoWhy = stepping ? WRITING : undoHalf ? null : "Nothing to undo", redoWhy = stepping ? WRITING : redoHalf || t.canRedo() ? null : "Nothing to redo";
  const halfWords = (half: StepHalf | null) => (half === "server" ? "change of the server map" : half === "list" ? "change of the list's folders and labels" : "edit of the client's map");
  // The buttons name the step they take, in the History panel's words: the client's by the tab's lists, the server
  // map's by its table (`undoName`, session/step_words.rs).
  const nextClient = nextWords({ draft: cp.draft ?? null, log: logOf(tableId), revision: state?.revision ?? e.revision });
  // A gesture of both halves is named by its own words (the client's list has them), whichever half steps it.
  const stepName = (half: StepHalf | null, client: string | undefined, server: string | undefined, list: string | undefined, both: boolean) => (half === "list" ? list : half === "server" && !both ? server : client);
  const undoName = stepName(undoHalf, nextClient.undo, state?.undoName, outline.steps.undo.at(-1)?.about, !!nextClient.bothUndo);
  const redoName = stepName(redoHalf, nextClient.redo, state?.redoName, outline.steps.redo.at(-1)?.about, !!nextClient.bothRedo);
  const undoTitle = undoName
    ? `${undoHalf === "client" && nextClient.overSave ? "Steps back over the last save of the client's map, then takes back" : "Takes back"}: ${undoName} (${keyOf("undo")})`
    : `Takes back the last ${halfWords(undoHalf)} (${keyOf("undo")})`;
  const redoTitle = redoName ? `Makes again: ${redoName} (${keyOf("redo")})` : `Makes the last ${halfWords(redoHalf)} that was taken back again (${keyOf("redo")})`;
  const notSaved = [state?.dirty && "the server map", (clientPending || cp.mv.edits > 0) && `${formatCount(cp.mv.edits)} edit${cp.mv.edits === 1 ? "" : "s"} of the client's map`].filter(Boolean).join(" and ");
  const lookChosen = () => (cp.sel ? cp.look() : lookAt(shape));
  const flip = (l: (typeof layers)[number]) => setKinds((now) => (l.on ? now.filter((k) => k !== l.list) : [...now, l.list]));
  const chosenWhy = none ? NOTHING_CHOSEN : null;

  const flatWhy = gv.look === "game" ? FLAT_IN_STUDIO : null;
  const menus = mapMenus({
    file: [
      { name: "Save", keys: "Ctrl+S", run: e.save },
      { name: "Save as…", keys: "Ctrl+Shift+S", run: saveAs },
      game && number !== null && { name: "Save the game's picture…", run: gv.save, why: gv.look === "game" ? null : NOT_SHOWN },
      ...views.modes.map((m): Act => ({ name: m === "Table" ? "Show the map as a table" : m === "Client map" ? "Show the client's map file" : `Show the map as ${m}`, run: () => views.pick(m) })),
    ],
    edit: [
      { name: "Undo", keys: keyOf("undo"), why: undoWhy, run: step("Undo", undoHalf) },
      { name: "Redo", keys: keyOf("redo"), why: redoWhy, run: step("Redo", redoHalf) },
      drawn && { name: "Copy", keys: keyOf("copy"), why: chosenWhy, run: t.copy },
      drawn && { name: "Paste under the pointer", keys: keyOf("paste"), why: t.canPaste() ? null : "Nothing was copied", run: t.paste },
      drawn && { name: "Duplicate", keys: keyOf("duplicate"), why: chosenWhy, run: t.duplicate },
      drawn && { name: "Delete", keys: keyOf("remove"), why: chosenWhy, run: t.remove },
      cp.read && cp.file && archiveId !== null && map && !refused && win("Find and replace", "replace"),
      drawn && { name: "Choose all like this", why: chosenWhy, run: t.selectLike },
      drawn && { name: "Choose all but what is chosen", run: t.invert },
      drawn && { name: "Hide what is chosen", why: chosenWhy, run: t.hide },
      drawn && { name: "Show only what is chosen", why: chosenWhy, run: t.isolate },
      drawn && { name: "Show everything hidden", why: hiddenOwn.size ? null : layered.hidden.size ? "Only folders hide things now: a folder's eye in the list shows it again" : "Nothing is hidden", run: t.showAll },
      drawn && { name: "Lock what is chosen", why: chosenWhy, run: t.lock },
      drawn && { name: "Unlock everything", why: lockedOwn.size ? null : layered.locked.size ? "Only folders lock things now: a folder's lock in the list unlocks it" : "Nothing is locked", run: t.unlockAll },
      drawn && { name: "Put what is chosen on the ground", why: chosenWhy, run: () => t.toGround(false) },
      drawn && { name: "Stand what is chosen on the ground's slope", why: chosenWhy, run: () => t.toGround(true) },
      drawn && { name: "Let go of what is chosen", keys: "Escape", why: t.many.length ? null : "Not more than one thing is chosen", run: t.clear },
      { name: "Snap", on: snap, run: () => setSnap(!snap) },
      drawn && { name: "Handles along the place's own directions", on: transform.local, run: () => setTransformKept({ ...transform, local: !transform.local }) },
      drawn && { name: "Move over the ground", on: transform.surface, run: () => setTransformKept({ ...transform, surface: !transform.surface }) },
      drawn && { name: "Choose with a line drawn round things", on: t.marquee === "lasso", run: () => t.setMarquee(t.marquee === "lasso" ? "rect" : "lasso") },
      drawn && { name: "Set the pivot on the ground", on: t.mode === "pivot", run: () => t.setMode(t.mode === "pivot" ? "turn" : "pivot") },
      { name: "Settings…", run: () => useApp.getState().openScreen("settings", "Settings") },
    ],
    view: [
      { name: "The game's picture", on: game, why: views.gameWhy, run: () => views.setGame(true) },
      { name: "The studio's picture", on: !game, run: () => views.setGame(false) },
      game && number !== null && win("The game picture's light, time and season", "picture"),
      { name: "Look at what is chosen", keys: keyOf("look"), why: shape || cp.sel ? null : NOTHING_CHOSEN, run: lookChosen },
      { name: "From above", run: () => handle.current?.above() },
      ...SPLITS.map((c): Act => ({ name: c.name, on: split === c.split, why: gv.look === "game" ? ONE_VIEW_ONLY : null, run: () => (storeSplit(c.split), setSplit(c.split)) })),
    ],
    camera: lens ? [
      { name: "Perspective", on: lens.projection === "perspective" && !lens.walk, run: () => (handle.current?.setWalk(false), handle.current?.setProjection("perspective")) },
      { name: "Orthographic", on: lens.projection === "orthographic" && !lens.view, why: flatWhy, run: () => handle.current?.setProjection("orthographic") },
      ...AXIS_VIEWS.map((v): Act => ({ name: `${VIEW_WORDS[v]} view`, on: lens.view === v, why: flatWhy, run: () => handle.current?.setView(v) })),
      { name: "Walk on the ground", on: lens.walk, why: map?.field || floors.index ? null : NO_WALK, run: () => handle.current?.setWalk(!lens.walk) },
      { name: "Camera faster", why: lens.speed >= SPEED.most ? "It is as fast as it goes" : null, run: () => handle.current?.setSpeed(lens.speed * SPEED.step) },
      { name: "Camera slower", why: lens.speed <= SPEED.least ? "It is as slow as it goes" : null, run: () => handle.current?.setSpeed(lens.speed / SPEED.step) },
      { name: "Camera speed as at first", why: lens.speed === 1 ? "It is" : null, run: () => handle.current?.setSpeed(1) },
      number !== null && win("Camera bookmarks", "proof", "spots"),
      { name: "Show the small map", on: minimapOn, run: () => setMinimapOn(!minimapOn) },
      { name: "Show the ground grid", on: gridOn, run: () => setGridOn(!gridOn) },
      { name: "Show the axes", on: axesOn, run: () => setAxesOn(!axesOn) },
    ] : [],
    layers: [
      cp.read && { name: "Show the client's places", on: cp.on, run: cp.turn },
      ...cp.switches.map((k): Act => ({ name: `Show the client's ${k.name}`, on: k.on, run: () => cp.flip(k.id) })),
      ...layers.map((l): Act => ({ name: `Show ${TITLES[l.list][1]}`, on: l.on, run: () => flip(l) })),
      map && { name: "Show the grass", on: grassOn, run: () => setGrassOn(!grassOn) },
      map && { name: "Play animations", on: playOn, run: () => setPlayOn(!playOn) },
      map && { name: "Animations as at 30 frames a second", on: playRate === 30, run: () => setPlayRate(playRate === 30 ? 60 : 30) },
      { name: "Show a mark and a name over each monster area", on: spawnsOn, run: () => setSpawnsOn(!spawnsOn) },
      archiveId !== null && { name: "Draw monsters with their models", on: modelsOn, run: () => setModelsOn(!modelsOn) },
      archiveId !== null && { name: "Draw NPCs with their models", on: npcModelsOn, run: () => setNpcModelsOn(!npcModelsOn) },
      cp.read && { name: "Hear the map", on: air.hear, run: () => (air.turnHear(), handle.current?.draw()) },
    ],
    tools: drawn ? [tool("Select", "select", keyOf("select")), tool("Move", "move", keyOf("move")), tool("Rotate", "turn", keyOf("turn")), tool("Size", "size", keyOf("size")), tool("Draw a new monster area", "area"), tool("Draw a new respawn area", "respawn"), tool("Draw a new sound zone", "soundZone"), tool("Draw a new named box", "namedBox")] : [],
    windows: [
      cp.read && cp.file && archiveId !== null && map?.terrain && !refused && win("Terrain", "terrain"),
      number !== null && drawn && win("Stamps", "stamps"),
      cp.read && cp.file && archiveId !== null && map && !refused && win("Generator", "generate"),
      cp.doc && !cp.doc.field && !!cp.doc.layout && archiveId !== null && win("Dungeon builder", "dungeon"),
      cp.doc && !cp.doc.field && !!cp.doc.layout && archiveId !== null && win("Dungeon floors", "floors"),
      number !== null && win("Walls", "walls"),
      number !== null && win("Measure distance", "measure"),
    ],
    world: [
      cp.read && cp.doc && archiveId !== null && number !== null && win("Water and environment", "water"),
      cp.read && cp.file && archiveId !== null && number !== null && { name: "Atmosphere and sound", on: air.open, run: air.toggle },
      number !== null && win("Notes", "world", "notes"),
      number !== null && win("History of the saves", "world", "history"),
      number !== null && win("Versions", "world", "versions"),
      number !== null && drawn && win("Proposals", "proposals"),
    ],
    build: number !== null ? [win("Check the map for problems", "world", "problems"), win("Heat", "proof", "heat"), win("Load", "proof", "load"), win("Slope of the ground", "proof", "slope"), win("Collision of the placed models", "proof", "collision"), win("Dependencies of the models", "proof", "depends"), win("Performance", "proof", "perf"), win("Changes between two versions", "proof", "diff"), win("Camera spots", "proof", "spots"), win("Say the map was walked in the game", "proof", "walked")] : [],
    window: ws.windowItems,
    help: [{ name: "Keys of the 3D map", run: () => setKeysOpen(true) }, { name: "Keys of the table and the editor", keys: "F1", run: e.shortcuts }],
  });

  const library = (dock: "all" | "here" | "favorites" | "recent") =>
    cp.read && cp.file && archiveId !== null && map && !refused ? (
      <Suspense fallback={null}>
        <PlacePanel
          dock={dock} archiveId={archiveId} entry={cp.read.entry} handle={handle} canvas={canvas} floor={map.floor} rayFloor={map.rayFloor} doc={cp.doc} read={cp.read.file.sha256} edit={cp.mv.edit}
          select={(s) => (cp.choose(s), e.show(list, null))} say={(words) => toast("warn", words)} ladder={t.placeLadder} title={`Map ${number ?? ""}`.trim()} map={worldMap}
          // What a button here did is the map's: the keys go back to it, so Ctrl+Z after a replace is the map's Undo.
          acts={{ picks: libraryPicks, take: (rows) => (focusMap(), void t.take(rows.map(clientPick))), write: (next, about) => (focusMap(), t.write([], next, about)) }}
        />
      </Suspense>
    ) : (
      <p className="p-3 text-xs text-text-2">Nothing can be placed here: the client's file of this map is not open, or the map is not drawn.</p>
    );
  const bodies: Record<string, ReactNode> = {
    outliner: (
      <div className="flex min-h-0 flex-1 flex-col text-xs">
        <details open className="max-h-[40%] shrink-0 overflow-y-auto border-b border-line">
          <summary className="cursor-pointer px-2 py-1 text-2xs font-medium tracking-wide text-text-2 uppercase select-none">Layers</summary>
          <div role="group" aria-label="Shown in the map" className="flex flex-col px-1 pb-1 [&>*]:shrink-0">
            {cp.read && <h4 className={HALF_TITLE} title="Rows of the client's map file: what a player's game draws and plays">Client's map · {number === null ? "" : `${number}`}.wld</h4>}
            {cp.read && <MapSwitch on={cp.on} name="Client's places" more={formatCount(cp.count)} title={cp.on ? "Hide the places of the client's map" : "Show the places of the client's map"} turn={cp.turn} />}
            {cp.switches.map((k) => (
              <MapSwitch key={`client:${k.id}`} on={k.on} name={k.name} colour={k.colour} more={formatCount(k.count)} title={k.on ? "Hide them" : "Show them"} turn={() => cp.flip(k.id)} />
            ))}
            <h4 className={HALF_TITLE} title="Rows of the server's map file: what the game server spawns, guards and lets through">Server's map · {number === null ? "" : `${number}`}.svmap</h4>
            {layers.map((l) => (
              <MapSwitch key={l.list} on={l.on} name={TITLES[l.list][1]} colour={COLOURS[l.list]} more={formatCount(l.count)} title={l.on ? "Hide them" : "Show them"} turn={() => flip(l)} />
            ))}
            <h4 className={HALF_TITLE}>The picture</h4>
            {cp.read && <MapSwitch on={air.hear} name="Hear the map" more={air.missing.length ? `${formatCount(air.missing.length)} missing` : undefined} title={air.missing.length ? `Not in the client: ${air.missing.join(", ")}` : air.hear ? "Stop the map's music and sounds" : "Play the music and nearby sounds of the client's map where the camera flies"} turn={() => (air.turnHear(), handle.current?.draw())} />}
            {map && <MapSwitch on={grassOn} name="Grass" title={grassOn ? "Hide the grass" : "Show the grass"} turn={() => setGrassOn(!grassOn)} />}
            {map && <MapSwitch on={playOn} name="Play animations" title={playOn ? "Stand the moving buildings, the vertex models and the creatures as the game starts them" : "Play the map's moving buildings, its vertex models and the standing clips of its monsters and NPCs, while this page is seen"} turn={() => setPlayOn(!playOn)} />}
            {map && playOn && gv.look !== "game" && <PlayRate rate={playRate} set={setPlayRate} />}
            {map && motion && <MotionNote said={motion} on={playOn} game={gv.look === "game"} />}
            {layers.some((l) => l.list === "monster_areas") && (
              <MapSwitch on={spawnsOn} name="Spawn marks" colour={COLOURS.monster_areas} title={spawnsOn ? "Hide the mark and the name over each monster area" : "Show a mark over the middle of each monster area, with its first monster and how many kinds it gives. The dots inside an area are places the editor picked: the server picks each monster's place in its area itself."} turn={() => setSpawnsOn(!spawnsOn)} />
            )}
            {archiveId !== null && <MapSwitch on={modelsOn} name="Monster models" title={modelsOn ? "Draw the monsters as dots only" : "Draw the monsters with the models the client's monster table names for them"} turn={() => setModelsOn(!modelsOn)} />}
            {archiveId !== null && <MapSwitch on={npcModelsOn} name="NPC models" title={npcModelsOn ? "Draw the NPCs as pins only" : "Draw the NPCs with the models the client's NPC table names for them"} turn={() => setNpcModelsOn(!npcModelsOn)} />}
            {crowdSaid && crowdSaid.total > 0 && (
              <p className={cx("px-2 py-1 text-2xs", crowdSaid.problems.length ? "text-warn" : "text-text-2")} title={crowdSaid.problems.slice(0, 12).join("\n") || undefined}>
                Models: {formatCount(crowdSaid.found)} of {formatCount(crowdSaid.total)} looks found in the client
              </p>
            )}
            {areasOn && monsters.wanted > monsters.all.length && <p className="px-2 py-1 text-xs text-warn">Only {formatCount(monsters.all.length)} of {formatCount(monsters.wanted)} monsters are drawn</p>}
          </div>
        </details>
        {drawn ? (
          <Suspense fallback={null}>
            <PlaceList kinds={outlineKinds} chosen={placed} picked={pickedKeys} hidden={hidden} locked={lockedKeys} missing={missingPlace} outline={outline} onPick={onListPick} onAdd={onListAdd} onHide={onListHide} />
          </Suspense>
        ) : (
          <p className="p-3 text-text-2">The map is not drawn, so what is placed on it is not listed.</p>
        )}
      </div>
    ),
    details: (
      <div className="flex min-h-0 flex-1 flex-col">
        {manyShown && (
          <div className="flex max-h-[60%] shrink-0 flex-col overflow-y-auto border-b border-line text-xs text-text-1" role="group" aria-label="The things chosen">
            <Suspense fallback={null}>
              <ManyCard of={manyOf} values={manyShown} set={manySet} reset={manyReset} own={manyOwn} mixedFolder={manyMixed} onClose={manyClose} />
            </Suspense>
          </div>
        )}
        {cp.read && (cp.sel || cp.mv.edits > 0) && (
          <div className="flex max-h-[60%] shrink-0 flex-col gap-1 overflow-y-auto border-b border-line text-xs text-text-1" role="group" aria-label="The client's place">
            {cp.card && !manyShown && (
              <Suspense fallback={null}>
                <ClientCard card={cp.card} place={cp.place} saved={cp.saved} whyNotSaved={cp.whyNotSaved} asset={asset} own={oneOwn} onMove={cardMove} onLook={cardLook} onClose={cardClose} inspect={cardInspect} effect={cardEffect} />
              </Suspense>
            )}
            <p className="px-3 pb-2 text-2xs text-text-2" role="status">
              {cp.mv.edits ? `${formatCount(cp.mv.edits)} edit${cp.mv.edits === 1 ? "" : "s"} of the client's map, not saved: Save keeps them with the server map` : "No edits of the client's map"}
            </p>
            {cp.mv.why && <p className="px-3 pb-2 text-2xs text-text-2" role="note">{cp.mv.why}</p>}
          </div>
        )}
        {zones.card && zoneSel !== null && !manyShown && (
          <ReadCard
            what="Zone of the client's TacticsZone.zon" title={`${zones.card.title}${zones.restricted ? " (restricted)" : ""}`} own={oneOwn} onClose={() => zones.select(null)}
            rows={[["Placement type", "Tactics zone"], ["Row", String(zoneSel)], ["Asset path", "world\\TacticsZone.zon"], ...zones.card.values]}
            note="One file holds the zones of all the client's maps; it is edited on its own page (the client's archive, world\TacticsZone.zon)."
          />
        )}
        {pieces.card && pieceSel !== null && !manyShown && (
          <ReadCard
            what="Piece of the dungeon" title={pieces.card.title} own={oneOwn} onClose={() => pieces.select(null)}
            rows={[["Placement type", "Dungeon piece"], ["Row", String(pieceSel)], ["Asset path", `World\\Dungeon\\${cp.doc?.layout ?? ""}`], ...pieces.card.values]}
            note="A piece is moved, turned, copied and taken out in the dungeon builder (Tools, Dungeon); this list follows what it keeps."
          />
        )}
        {pieces.problem && <p className="shrink-0 border-b border-line px-3 py-2 text-2xs wrap-anywhere text-warn" role="note">{pieces.problem}</p>}
        {zones.problem && <p className="shrink-0 border-b border-line px-3 py-2 text-2xs wrap-anywhere text-warn" role="note">{zones.problem}</p>}
        {selected && !cp.sel && !manyShown && oneOwn && <div className="shrink-0 border-b border-line px-5 pb-2 text-xs"><OwnFields own={oneOwn} /></div>}
        <MapPanel
          tableId={tableId} e={e} list={list} view={view} layers={layers} fresh={fresh} drafts={drafts} settled={settled} focusMap={focusMap} below={shape && map && list === "npcs" ? sunk(map, shape) : 0}
          goTo={(to, row) => (e.show(to, row), lookAt(shapeAt({ list: to, row })))}
        />
      </div>
    ),
    content: library("all"),
    assets: library("here"),
    favorites: library("favorites"),
    recent: library("recent"),
    history: (
      <Suspense fallback={null}>
        <HistoryPanel draft={cp.draft ?? null} log={logOf(tableId)} revision={state?.revision ?? e.revision} server={state ?? null} busy={stepping} tabKey={cp.read && archiveId !== null ? clientKey(tableId) : null} onUndo={() => stepClient("Undo")} onRedo={() => stepClient("Redo")}
          // The server map's own steps, by the table's Undo and Redo (a gesture of both halves is taken whole there too: stepLinks.ts).
          tableId={tableId} onServerUndo={e.undo} onServerRedo={e.redo}
          list={outline.ready ? { steps: outline.steps, onUndo: () => stepList("Undo"), onRedo: () => stepList("Redo") } : undefined}
        />
      </Suspense>
    ),
    validation: (
      <Suspense fallback={null}>
        <ProblemsDialog
          docked map={worldMap} draft={cp.draft ?? null} stamp={e.revision}
          onGo={(p) => {
            if (p.half === "server") return showServer(p.list, p.row);
            const layer = clientLayer(p, namedTypes);
            if (layer) cp.select({ layer, row: p.row });
          }}
        />
      </Suspense>
    ),
    output: (
      <Suspense fallback={null}>
        <SessionPanel tab="logs" />
      </Suspense>
    ),
  };
  const panels: PanelView[] = PANELS.map((p) => ({ ...p, body: bodies[p.id] }));
  const objects = cp.switches.reduce((n, k) => n + k.count, 0) + layers.reduce((n, l) => n + l.count, 0); // as the outliner counts them

  return (
    <Workspace
      ws={ws} menus={menus} panels={panels} focusBack={focusMap}
      toolbar={
        <MapToolbar
          save={e.save} dirty={notSaved !== ""} saveTitle={notSaved ? `Not saved: ${notSaved}. Saves both (Ctrl+S)` : "Everything is saved (Ctrl+S)"}
          undo={step("Undo", undoHalf)} undoWhy={undoWhy} undoTitle={undoTitle} redo={step("Redo", redoHalf)} redoWhy={redoWhy} redoTitle={redoTitle}
          snap={snap} setSnap={setSnap} views={tools}
          tools={drawn && (
            <Suspense fallback={null}>
              <ToolRow t={t} focusMap={focusMap} />
              <TransformBar t={t} s={transform} set={setTransformKept} snap={snap} kinds={kindsOf(t.shownAll(), Object.fromEntries(Object.entries(TITLES).map(([k, v]) => [k, v[1]])))} focusMap={focusMap} />
            </Suspense>
          )}
        />
      }
      status={<MapStatus handle={handle} on={drawn} objects={objects} coords={coords} saved={notSaved ? `Not saved: ${notSaved}` : ""} lens={lens} game={gv.look === "game" ? gv.counters : null} />}
    >
      <div
        ref={box}
        className={cx("relative flex min-w-0 flex-1 flex-col", t.mode === "area" || t.mode === "respawn" ? "cursor-crosshair" : drag.moving || hover?.holds || cp.mv.pointer.moving ? "cursor-move" : named && "cursor-pointer")}
        onPointerDownCapture={(x) => orbit(x) || (cp.mv.pointer.onPointerDownCapture(x), x.isPropagationStopped() || t.onPointerDownCapture(x))}
        onPointerDown={(x) => ((down.current = { x: x.clientX, y: x.clientY }), leave(), g.dragging() || t.mode === "select" || drag.onDown(x))}
        onPointerMove={onMove}
        onPointerLeave={leave}
        onWheel={leave}
        onClick={(x) => void onClick(x)}
        // The right button let go where it went down (the camera was not turned; its menu event is the fly camera's):
        // what is under it is chosen as a click chooses it, and its menu opens.
        onPointerUp={(x) => x.button === 2 && x.target instanceof HTMLCanvasElement && still(down.current, x) && (void onClick(x), setMenuAt({ x: x.clientX, y: x.clientY }))}
        onKeyDown={onKey}
      >
        {number !== null && source && <MapStage number={number} handle={handle} onMap={onMap} source={source} box={stageBox} view={stageView} onStudio={onStudio} side={size} split={split} />}
        <Minimap handle={handle} map={map} side={size} on={drawn && minimapOn} />
        <AxisWidget handle={handle} on={drawn && axesOn} top={minimapOn ? MINIMAP_SIZE + 20 : undefined} />
        {/* What the picture itself says: a placement clicked, a note, an offer. The tools are the menus' and the toolbar's. */}
        <div className="pointer-events-none absolute top-2 right-2 left-2 flex flex-col items-start gap-2 *:pointer-events-auto">
          <UnsavedOffer offer={unsaved} sha={cp.read?.file.sha256 ?? null} />
          {gv.card && <PlacementCard hit={gv.card} onClose={gv.closeCard} at={actorChosen === CATCHING_UP ? null : ga.known(gv.card)} words={actorChosen === CATCHING_UP ? CATCHING_UP : null} />}
          {gv.note && <p role="note" className="max-w-xl rounded-sm bg-bg-0/90 px-2 py-1 text-xs text-text-1">{gv.note}</p>}
          {cp.problem && <p role="note" className="max-w-xl rounded-sm bg-bg-0/90 px-2 py-1 text-xs text-warn">{cp.problem}</p>}
          {halves.offer && (
            <div role="group" aria-label="Both halves" className="flex max-w-xl flex-wrap items-center gap-2 rounded-sm border border-line bg-bg-0/90 px-2 py-1.5 text-xs text-text-1">
              <span>{halves.offer.words}</span>
              <Button onClick={() => void halves.apply()}>Move it too</Button>
            </div>
          )}
          {air.hear && cp.doc && archiveId !== null && (
            <Suspense fallback={null}>
              <HearTheMap archiveId={archiveId} doc={cp.doc} listen={heard} missing={air.miss} />
            </Suspense>
          )}
        </div>
        {/* The tools' windows, each opened by its menu item (its `tool` key) and floating over the picture. */}
        <div className="pointer-events-none absolute inset-0">
          {number !== null && (
            <Suspense fallback={null}>
              <WorldTools
                tool={key("world")} map={worldMap} handle={handle} floor={map?.floor} draft={cp.draft ?? null} here={here} showClient={cp.select} namedTypes={namedTypes}
                showServer={showServer}
              />
            </Suspense>
          )}
          {number !== null && (
            <Suspense fallback={null}>
              <MeasureTool tool={key("measure")} handle={handle} box={box} map={map} />
            </Suspense>
          )}
          {number !== null && (
            <Suspense fallback={null}>
              <WallsTools tool={key("walls")} tableId={tableId} view={view} map={map} walls={walls} setWalls={setWalls} handle={handle} box={box} values={rows.values} valuesProblem={rows.problem} />
            </Suspense>
          )}
          {number !== null && map && !refused && (
            <Suspense fallback={null}>
              <StampsPanel
                tool={key("stamps")} map={worldMap} view={view} layers={layers} ground={map} doc={cp.doc ?? null} read={cp.read?.file.sha256 ?? ""} handle={handle} canvas={canvas} aim={aim}
                tools={t} say={(words) => toast("warn", words)} announce={announce}
              />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && map && !refused && (
            <Suspense fallback={null}>
              <FindReplacePanel
                tool={key("replace")} archiveId={archiveId} doc={cp.doc ?? null} read={cp.read.file.sha256}
                acts={{ picks: libraryPicks, take: (rows) => (focusMap(), void t.take(rows.map(clientPick))), write: (next, about) => (focusMap(), t.write([], next, about)) }}
              />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && map && !refused && (
            <Suspense fallback={null}>
              <GeneratePanel
                tool={key("generate")} map={map} archiveId={archiveId} entry={cp.read.entry} doc={cp.doc ?? null} read={cp.read.file.sha256} draft={cp.draft ?? null} edit={(next, about) => cp.mv.edit(next, about, true)} handle={handle} canvas={canvas} aim={aim} onPreview={(rules, on) => (setPlanned((was) => (was.length || rules.length ? rules : was)), setLooking(on), cp.mv.hold(on ? PLAN_HELD : null))}
                area={view?.editable.includes("monster_areas") ? (box) => t.drawn(box, "monster_areas") : null} say={(words) => toast("warn", words)} announce={announce}
              />
            </Suspense>
          )}
          {number !== null && (
            <Suspense fallback={null}>
              <ProofTools tool={key("proof")} map={worldMap} view={view} floor={map} handle={handle} values={rows.values} doc={cp.doc ?? null} placed={map?.drawnRows ?? null} game={gv.counters} />
            </Suspense>
          )}
          {number !== null && map && !refused && (
            <Suspense fallback={null}>
              <ProposalsPanel
                tool={key("proposals")} map={worldMap} view={view} ground={map} doc={cp.doc ?? null} file={cp.file ?? null} read={cp.read?.file.sha256 ?? ""} draft={cp.draft ?? null} walls={walls} revision={read?.revision ?? -1} fresh={fresh} handle={handle}
                tools={t} say={(words) => toast("warn", words)} announce={announce}
              />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && number !== null && air.open && (
            <Suspense fallback={null}>
              <AtmospherePanel tableId={tableId} archiveId={archiveId} number={number} entry={cp.read.entry} read={cp.read.file.sha256} file={cp.file} draft={cp.draft ?? null} select={cp.select} onClose={air.close} />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && map?.terrain && !refused && (
            <Suspense fallback={null}>
              <TerrainPanel
                tool={key("terrain")} map={map} handle={handle} canvas={canvas} archiveId={archiveId} entry={cp.read.entry} read={cp.read.file.sha256} draft={cp.draft ?? null} edit={cp.mv.edit} deselect={cp.deselect}
                doc={cp.file} lists={cp.read.file.view.placementLists} undo={() => void stepClient("Undo")} edits={cp.mv.edits} back={cp.mv.back} redo={() => void stepClient("Redo")} redos={cp.mv.redos}
                onGround={() => setGroundRead((n) => n + 1)}
                held={looking ? PLAN_HELD : null}
              />
            </Suspense>
          )}
          {cp.doc && !cp.doc.field && cp.doc.layout && archiveId !== null && (
            <Suspense fallback={null}>
              <DungeonPanel tool={key("dungeon")} archiveId={archiveId} layout={cp.doc.layout} handle={handle} />
            </Suspense>
          )}
          {cp.doc && !cp.doc.field && cp.doc.layout && archiveId !== null && (
            <Suspense fallback={null}>
              <FloorsPanel
                tool={key("floors")} archiveId={archiveId} floors={floors} handle={handle} at={cp.place?.position ?? null} whyNot={cp.mv.why ?? null}
                put={(y) => void cp.mv.move((was) => ({ dx: 0, dy: y - was.position.y, dz: 0, turn: 0 }))}
              />
            </Suspense>
          )}
          {cp.read && cp.doc && archiveId !== null && number !== null && (
            <Suspense fallback={null}>
              <WaterPanel tool={key("water")} number={number} doc={cp.doc} draft={cp.draft ?? null} read={cp.read.file.sha256} water={water} edit={cp.mv.edit} />
            </Suspense>
          )}
          {game && number !== null && shown("picture") && (
            <Floating id={key("picture")} title="The game's picture" onClose={() => setShared(key("picture"), false)}>
              <GameViewBar look={gv.picture} onLook={gv.setPicture} onSave={gv.save} saveWhy={gv.look === "game" ? null : NOT_SHOWN} actors={ga} />
            </Floating>
          )}
        </div>
        {t.rect && box.current && (
          <div aria-hidden className="pointer-events-none absolute z-10 border border-gold bg-gold/10" style={{ left: t.rect.x0 - box.current.getBoundingClientRect().left, top: t.rect.y0 - box.current.getBoundingClientRect().top, width: t.rect.x1 - t.rect.x0, height: t.rect.y1 - t.rect.y0 }} />
        )}
        {t.lasso && box.current && (
          <svg aria-hidden className="pointer-events-none absolute inset-0 z-10 size-full">
            <polygon points={t.lasso.map((p) => `${p.x - box.current!.getBoundingClientRect().left},${p.y - box.current!.getBoundingClientRect().top}`).join(" ")} style={{ fill: "color-mix(in srgb, var(--color-gold) 12%, transparent)", stroke: "var(--color-gold)" }} strokeWidth={1} />
          </svg>
        )}
        {hover && named && (
          <p className="pointer-events-none absolute z-10 max-w-[70%] truncate rounded-sm border border-line bg-bg-0/95 px-2 py-1 text-xs text-text-0" style={{ left: hover.x, top: hover.y, transform: `translate(${hover.right ? "calc(-100% - 12px)" : "14px"}, 14px)` }}>
            {named}
          </p>
        )}
      </div>
      {menuAt && <ContextMenu at={menuAt} onClose={closeMenu} items={[...(menus[1]?.items ?? []).filter((c) => c === null || !/^(Undo|Redo|Snap)$/.test(c.name)), null, ...(menus[2]?.items ?? []).filter((c) => c !== null && /^(Look at what is chosen|From above)$/.test(c.name))]} />}
      {keysOpen && <MapKeysDialog onClose={() => setKeysOpen(false)} />}
    </Workspace>
  );
}
