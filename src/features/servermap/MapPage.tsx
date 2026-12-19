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
import { COLOURS, drawLayers, drawMonsters, drawSelected } from "./drawShapes";
import { GameViewBar } from "../gameview/GameViewBar";
import { gameHovers, hoverLabel, NOT_SHOWN, still } from "../gameview/gameView";
import type { Drafts } from "./MapField";
import { legacyGround, type ClientMap } from "./legacyGround";
import { groundId } from "../../lib/legacy/mapsApi";
import { useChanges } from "../../lib/legacy/editApi";
import { lockOf, MapPanel, TITLES } from "./MapPanel";
import { saveMapAs } from "./saveAs";
import MapStage, { type MapSource, type StageHandle } from "./MapStage";
import { PlacementCard } from "../gameview/PlacementCard";
import { footOf, hitsOf, layersOf, monstersOf, shapeOf, standing as standingIn, standsAt, sunk, under, type Change, type Hit, type Kind, type Shape } from "./shapes";
import { Crowd, type Standing } from "./crowd";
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
import { kindKey, type PlaceKind } from "./placeLines";
import { useMapTools } from "./tools/useMapTools";
import { useRowValues } from "./walls/useRowValues";
import { hoverWords } from "./walls/values";
import { useAtmosphere } from "./atmosphere/useAtmosphere";
import { groundUnder } from "./tools/groundHit";
import { logOf } from "./tools/gestureLog";
import type { Mode as ToolMode } from "./tools/useMapTools";
import { ContextMenu } from "../workspace/ContextMenu";
import { modalOpen } from "../workspace/commands";
import { Floating } from "../workspace/Floating";
import { setShared, sharedValue, useSharedVersion } from "../workspace/shared";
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
const WorldTools = lazy(() => import("./WorldTools"));
const ToolRow = lazy(() => import("./tools/ToolRow"));
const WallsTools = lazy(() => import("./walls/WallsTools"));
const MeasureTool = lazy(() => import("./measure/MeasureTool"));
const ProofTools = lazy(() => import("./proof/ProofTools"));
const AtmospherePanel = lazy(() => import("./atmosphere/AtmospherePanel"));
const HearTheMap = lazy(() => import("./atmosphere/HearTheMap"));
const TerrainPanel = lazy(() => import("./terrain/TerrainPanel"));
const PlacePanel = lazy(() => import("./library/PlacePanel"));
const DungeonPanel = lazy(() => import("./dungeon/DungeonPanel"));
const StampsPanel = lazy(() => import("./stamps/StampsPanel"));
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
  { id: "history", name: "History", home: "bottom" },
  { id: "validation", name: "Validation", home: "bottom" },
  { id: "output", name: "Output", home: "bottom" },
];
const NOTHING_CHOSEN = "Nothing is chosen";
/** The distance a perspective picture as large as the stage's orthographic one is taken from; null for a perspective one. */
const flatAway = (s: StageHandle | null) => (s && s.lens.projection === "orthographic" ? awayAt(s.lens.half, s.camera.fov) : null);
const NO_WALK = "Only a field has ground to walk on";
const FLAT_IN_STUDIO = "The game's own picture is a perspective one: choose the studio's picture for this view";
const WRITING = "A change is being written";
const NO_GROUND = "no ground";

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
  const cp = useClientPlaces({ tableId, archiveId, number, ground, handle, ready: !!map && !refused, floor: map?.floor, snap });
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
  const stageView = useMemo(() => ({ ...gv, drawn: (...at: Parameters<typeof gv.drawn>) => (gv.drawn(...at), cp.mv.follow(at[0], flatAway(handle.current)), heard.current?.(at[0])) }), [gv, cp.mv.follow, heard]);

  // ---- what is drawn ----
  const layers = useMemo(() => (view ? layersOf(view, new Set(kinds)) : []), [view, kinds]);
  const shapeAt = (s: Spot | null) => s && shapeOf(layers.find((l) => l.list === s.list)?.shapes ?? [], s.row);
  const shape = shapeAt(selected); // the layers' own object, so the same one until they change
  const monsters = useMemo(() => (view && map && walls ? monstersOf(view, { size: view.size, bits: walls }, map) : { all: [], wanted: 0 }), [view, map, walls]);
  const areasOn = kinds.includes("monster_areas"), npcsOn = kinds.includes("npcs");
  const [grassOn, setGrassOn] = useKept("server-maps:grass", true);
  const [minimapOn, setMinimapOn] = useKept("server-maps:minimap", true);
  const [gridOn, setGridOn] = useKept("server-maps:grid", false);
  const [axesOn, setAxesOn] = useKept("server-maps:axes", true);
  const [modelsOn, setModelsOn] = useKept("server-maps:creature-models", true);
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
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || refused || archiveId === null || !crowd || !modelsOn) return void setCrowdSaid(null);
    const drawn = new Crowd(stage.camera.position), stop = new AbortController();
    crowdDrawn.current = drawn;
    stage.scene.add(drawn.group);
    stage.scene.onBeforeRender = () => drawn.update(stage.mode === "studio"); // the game view draws its own
    drawn.load(archiveId, crowd.filter((c) => !c.npc), crowd.filter((c) => c.npc), map.own, stop.signal, () => stage.draw()).then(
      (said) => (setCrowdSaid(said), stage.draw()),
      (x: unknown) => !stop.signal.aborted && setCrowdSaid({ found: 0, total: 0, problems: [errorMessage(x)] }),
    );
    return () => {
      stop.abort();
      crowdDrawn.current = null;
      stage.scene.onBeforeRender = () => undefined;
      drawn.dispose();
      stage.draw();
    };
  }, [map, refused, archiveId, crowd, modelsOn]);
  useEffect(() => {
    crowdDrawn.current?.showKinds(areasOn, npcsOn);
    handle.current?.draw();
  }, [areasOn, npcsOn, crowd, modelsOn]);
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
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (drawn.dispose(), stage.draw());
  }, [map, monsters, areasOn, refused]);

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
    client: { sel: cp.sel, doc: cp.doc, file: cp.file, read: cp.read?.file.sha256 ?? "", draft: cp.draft ?? null, layers: cp.layers, visible: cp.visible, edit: cp.mv.edit, deselect: cp.deselect },
    typing: () => open.current.size > 0, refuse, busy: () => g.dragging() || drag.moving || cp.mv.pointer.moving,
    ring: (on) => void g.onKey({ key: on ? "e" : "w", code: on ? "KeyE" : "KeyW", ctrlKey: false, altKey: false, metaKey: false, preventDefault: () => undefined }),
    say: (words) => toast("warn", words), announce, clientFiles: { archiveId, entry: cp.read?.entry ?? null },
  });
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
    if (!(await settled())) return;
    if (!kind.client && !fresh) return toast("warn", WAIT); // the server's rows may be on the move
    t.clear(); // as a plain click in the picture lets the many chosen go
    if (kind.client) {
      (look ? cp.select : cp.choose)({ layer: kind.id, row });
      e.show(list, null);
    } else {
      const to = kind.id as Kind;
      e.show(to, row);
      if (look) lookAt(shapeAt({ list: to, row }));
    }
  };
  const placed = cp.sel ? { key: kindKey({ client: true, id: cp.sel.layer }), row: cp.sel.row } : selected ? { key: kindKey({ client: false, id: selected.list }), row: selected.row } : null;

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
    return !!s && !!map && !!under(hitsOf(s.ray, layers, map, s.pixel));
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
    const server = serverUnder(x);
    if (x.detail <= 1 && cp.pick(x, down.current, !server)) {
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
  const hasProject = useApp((s) => !!s.project);
  useSharedVersion(); // a tool's window opened or closed: the menus' marks
  const state = useApp((s) => s.tables[tableId]?.state), clientPending = useApp((s) => !!s.pending[clientKey(tableId)]);
  const [keysOpen, setKeysOpen] = useState(false);
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null);
  const closeMenu = useCallback(() => (setMenuAt(null), focusMap()), [focusMap]);
  // Undo and Redo step the half that changed last; a gesture of both halves steps whole (t.step).
  const clientMark = `${cp.mv.edits}:${cp.mv.redos}`;
  useGrid(handle, map, !!map && !refused && gridOn, size);
  const [changed, setChanged] = useState({ half: "server" as "server" | "client", client: clientMark, server: e.revision });
  if (changed.client !== clientMark || changed.server !== e.revision) setChanged({ half: changed.client !== clientMark ? "client" : "server", client: clientMark, server: e.revision });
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
  const halfOf = (client: boolean, server: boolean) => (client && (changed.half === "client" || !server) ? "client" : server ? "server" : null);
  const undoHalf = halfOf(cp.mv.edits > 0, !!state?.canUndo), redoHalf = halfOf(cp.mv.redos > 0, !!state?.canRedo);
  const stepClient = (verb: "Undo" | "Redo") => t.step(verb).then((both) => both || (verb === "Undo" ? cp.mv.undo() : cp.mv.redo()));
  const step = (verb: "Undo" | "Redo", half: "client" | "server" | null) => () => void (half === "server" ? (verb === "Undo" ? e.undo() : e.redo()) : stepClient(verb));
  const stepping = cp.mv.busy || e.busy;
  const undoWhy = stepping ? WRITING : undoHalf ? null : "Nothing to undo", redoWhy = stepping ? WRITING : redoHalf || t.canRedo() ? null : "Nothing to redo";
  const halfWords = (half: "client" | "server" | null) => (half === "server" ? "change of the server map" : "edit of the client's map");
  const undoTitle = `Takes back the last ${halfWords(undoHalf)} (${keyOf("undo")})`, redoTitle = `Makes the last ${halfWords(redoHalf)} that was taken back again (${keyOf("redo")})`;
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
      drawn && { name: "Choose all like this", why: chosenWhy, run: t.selectLike },
      drawn && { name: "Let go of what is chosen", keys: "Escape", why: t.many.length ? null : "Not more than one thing is chosen", run: t.clear },
      { name: "Snap", on: snap, run: () => setSnap(!snap) },
      { name: "Settings…", why: hasProject ? null : "Settings are kept with a project: on Home, keep this client as a project first", run: () => useApp.getState().openScreen("settings", "Settings") },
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
      { name: "Walk on the ground", on: lens.walk, why: map?.field ? null : NO_WALK, run: () => handle.current?.setWalk(!lens.walk) },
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
      archiveId !== null && { name: "Draw monsters and NPCs with their models", on: modelsOn, run: () => setModelsOn(!modelsOn) },
      cp.read && { name: "Hear the map", on: air.hear, run: () => (air.turnHear(), handle.current?.draw()) },
    ],
    tools: drawn ? [tool("Select", "select", keyOf("select")), tool("Move", "move", keyOf("move")), tool("Rotate", "turn", keyOf("turn")), tool("Size", "size", keyOf("size")), tool("Draw a new monster area", "area"), tool("Draw a new respawn area", "respawn"), tool("Draw a new sound zone", "soundZone"), tool("Draw a new named box", "namedBox")] : [],
    windows: [
      cp.read && cp.file && archiveId !== null && map?.terrain && !refused && win("Terrain", "terrain"),
      number !== null && drawn && win("Stamps", "stamps"),
      cp.doc && !cp.doc.field && !!cp.doc.layout && archiveId !== null && win("Dungeon builder", "dungeon"),
      number !== null && win("Walls", "walls"),
      number !== null && win("Measure distance", "measure"),
    ],
    world: [
      cp.read && cp.file && archiveId !== null && number !== null && { name: "Atmosphere and sound", on: air.open, run: air.toggle },
      number !== null && win("Notes", "world", "notes"),
      number !== null && win("History of the saves", "world", "history"),
      number !== null && win("Versions", "world", "versions"),
      number !== null && drawn && win("Proposals", "proposals"),
    ],
    build: number !== null ? [win("Check the map for problems", "world", "problems"), win("Heat", "proof", "heat"), win("Load", "proof", "load"), win("Changes between two versions", "proof", "diff"), win("Camera spots", "proof", "spots"), win("Say the map was walked in the game", "proof", "walked")] : [],
    window: ws.windowItems,
    help: [{ name: "Keys of the 3D map", run: () => setKeysOpen(true) }, { name: "Keys of the table and the editor", keys: "F1", run: e.shortcuts }],
  });

  const library = (dock: "all" | "here" | "favorites") =>
    cp.read && cp.file && archiveId !== null && map && !refused ? (
      <Suspense fallback={null}>
        <PlacePanel
          dock={dock} archiveId={archiveId} entry={cp.read.entry} handle={handle} canvas={canvas} floor={map.floor} doc={cp.doc} read={cp.read.file.sha256} edit={cp.mv.edit}
          select={(s) => (cp.choose(s), e.show(list, null))} say={(words) => toast("warn", words)} ladder={t.placeLadder}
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
            {cp.read && <MapSwitch on={cp.on} name="Client's places" more={formatCount(cp.count)} title={cp.on ? "Hide the places of the client's map" : "Show the places of the client's map"} turn={cp.turn} />}
            {cp.switches.map((k) => (
              <MapSwitch key={`client:${k.id}`} on={k.on} name={k.name} colour={k.colour} more={formatCount(k.count)} title={k.on ? "Hide them" : "Show them"} turn={() => cp.flip(k.id)} />
            ))}
            {layers.map((l) => (
              <MapSwitch key={l.list} on={l.on} name={TITLES[l.list][1]} colour={COLOURS[l.list]} more={formatCount(l.count)} title={l.on ? "Hide them" : "Show them"} turn={() => flip(l)} />
            ))}
            {cp.read && <MapSwitch on={air.hear} name="Hear the map" more={air.missing.length ? `${formatCount(air.missing.length)} missing` : undefined} title={air.missing.length ? `Not in the client: ${air.missing.join(", ")}` : air.hear ? "Stop the map's music and sounds" : "Play the music and nearby sounds of the client's map where the camera flies"} turn={() => (air.turnHear(), handle.current?.draw())} />}
            {map && <MapSwitch on={grassOn} name="Grass" title={grassOn ? "Hide the grass" : "Show the grass"} turn={() => setGrassOn(!grassOn)} />}
            {archiveId !== null && (
              <MapSwitch
                on={modelsOn}
                name="Monster models"
                more={crowdSaid && crowdSaid.total > 0 ? `${formatCount(crowdSaid.found)} of ${formatCount(crowdSaid.total)}` : undefined}
                title={crowdSaid?.problems.length ? crowdSaid.problems.slice(0, 12).join("\n") : modelsOn ? "Draw the monsters and NPCs as dots and pins only" : "Draw the monsters and NPCs with their models"}
                turn={() => setModelsOn(!modelsOn)}
              />
            )}
            {areasOn && monsters.wanted > monsters.all.length && <p className="px-2 py-1 text-xs text-warn">Only {formatCount(monsters.all.length)} of {formatCount(monsters.wanted)} monsters are drawn</p>}
          </div>
        </details>
        {drawn ? (
          <Suspense fallback={null}>
            <PlaceList client={cp.layers} server={layers} chosen={placed} onPick={(kind, row, look) => void pickPlace(kind, row, look)} />
          </Suspense>
        ) : (
          <p className="p-3 text-text-2">The map is not drawn, so what is placed on it is not listed.</p>
        )}
      </div>
    ),
    details: (
      <div className="flex min-h-0 flex-1 flex-col">
        {cp.read && (cp.sel || cp.mv.edits > 0) && (
          <div className="flex max-h-[60%] shrink-0 flex-col gap-1 overflow-y-auto border-b border-line text-xs text-text-1" role="group" aria-label="The client's place">
            {cp.card && (
              <Suspense fallback={null}>
                <ClientCard card={cp.card} place={cp.place} onMove={cp.mv.move} onLook={cp.look} onClose={cp.deselect} inspect={cp.sel && archiveId !== null ? { archiveId, doc: cp.doc, sel: cp.sel, picks: t.picks, onAll: drawn ? t.selectLike : undefined } : null} />
              </Suspense>
            )}
            <p className="px-3 pb-2 text-2xs text-text-2" role="status">
              {cp.mv.edits ? `${formatCount(cp.mv.edits)} edit${cp.mv.edits === 1 ? "" : "s"} of the client's map, not saved: Save keeps them with the server map` : "No edits of the client's map"}
            </p>
            {cp.mv.why && <p className="px-3 pb-2 text-2xs text-text-2" role="note">{cp.mv.why}</p>}
          </div>
        )}
        <MapPanel
          tableId={tableId} e={e} list={list} view={view} layers={layers} fresh={fresh} drafts={drafts} settled={settled} focusMap={focusMap} below={shape && map && list === "npcs" ? sunk(map, shape) : 0}
          goTo={(to, row) => (e.show(to, row), lookAt(shapeAt({ list: to, row })))}
        />
      </div>
    ),
    content: library("all"),
    assets: library("here"),
    favorites: library("favorites"),
    history: (
      <Suspense fallback={null}>
        <HistoryPanel draft={cp.draft ?? null} log={logOf(tableId)} revision={state?.revision ?? e.revision} server={state ?? null} busy={stepping} onUndo={() => stepClient("Undo")} onRedo={() => stepClient("Redo")} />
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
            </Suspense>
          )}
        />
      }
      status={<MapStatus handle={handle} on={drawn} objects={objects} coords={coords} saved={notSaved ? `Not saved: ${notSaved}` : ""} lens={lens} />}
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
          {number !== null && (
            <Suspense fallback={null}>
              <ProofTools tool={key("proof")} map={worldMap} view={view} floor={map} handle={handle} values={rows.values} doc={cp.doc ?? null} />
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
              <AtmospherePanel tableId={tableId} archiveId={archiveId} number={number} entry={cp.read.entry} read={cp.read.file.sha256} file={cp.file} draft={cp.draft ?? null} handle={handle} select={cp.select} onClose={air.close} />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && map?.terrain && !refused && (
            <Suspense fallback={null}>
              <TerrainPanel
                tool={key("terrain")} map={map} handle={handle} canvas={canvas} archiveId={archiveId} entry={cp.read.entry} read={cp.read.file.sha256} draft={cp.draft ?? null} edit={cp.mv.edit} deselect={cp.deselect}
                doc={cp.file} lists={cp.read.file.view.placementLists} undo={cp.mv.undo} edits={cp.mv.edits} redo={cp.mv.redo} redos={cp.mv.redos}
              />
            </Suspense>
          )}
          {cp.doc && !cp.doc.field && cp.doc.layout && archiveId !== null && (
            <Suspense fallback={null}>
              <DungeonPanel tool={key("dungeon")} archiveId={archiveId} layout={cp.doc.layout} handle={handle} />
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
