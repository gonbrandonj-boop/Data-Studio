// A server map in 3D, in the place of its grid: every kind of row as shapes on the client's own map, a click selects one, and
// the panel beside it edits it through the table editor. The client's world\<n>.wld is the map's other half: its places
// are drawn too, and a click selects either; a client place is moved as on the .wld page (useClientPlaces), its edits
// kept in this tab and saved with it (clientHalf.ts). A portal or NPC moved on one side offers to move its other half.

import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode } from "react";
import * as THREE from "three";
import { CloudFog, ListTree, Redo2, Undo2 } from "lucide-react";
import { api, errorMessage, type ServerMapView } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { Loading } from "../AssetTab";
import { useAnnounce } from "../table/Announcer";
import { WAIT } from "../table/useChange";
import type { StageProps } from "../table/useStage";
import { COLOURS, drawLayers, drawMonsters, drawSelected, pixelOf } from "./drawShapes";
import { GameViewBar } from "../gameview/GameViewBar";
import { gameHovers, hoverLabel, NOT_SHOWN, still } from "../gameview/gameView";
import type { Drafts } from "./MapField";
import { legacyGround, type ClientMap } from "./legacyGround";
import { groundId } from "../../lib/legacy/mapsApi";
import { useChanges } from "../../lib/legacy/editApi";
import { lockOf, MapPanel, TITLES } from "./MapPanel";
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

const ClientCard = lazy(() => import("./ClientCard"));
const PlaceList = lazy(() => import("./PlaceList"));
const WorldTools = lazy(() => import("./WorldTools"));
const ToolRow = lazy(() => import("./tools/ToolRow"));
const WallsTools = lazy(() => import("./walls/WallsTools"));
const ProofTools = lazy(() => import("./proof/ProofTools"));
const AtmospherePanel = lazy(() => import("./atmosphere/AtmospherePanel"));
const HearTheMap = lazy(() => import("./atmosphere/HearTheMap"));
const TerrainPanel = lazy(() => import("./terrain/TerrainPanel"));
const PlacePanel = lazy(() => import("./library/PlacePanel"));
const DungeonPanel = lazy(() => import("./dungeon/DungeonPanel"));
const StampsPanel = lazy(() => import("./stamps/StampsPanel"));
const ProposalsPanel = lazy(() => import("./commands/ProposalsPanel"));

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
export default function MapPage({ tableId, archiveId, e, tools, onRefused, game, onStudio }: { tableId: number; archiveId: number | null; e: StageProps; tools: ReactNode; onRefused: (why: string) => void; game: boolean; onStudio: () => void }) {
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
  const cp = useClientPlaces({ tableId, archiveId, number, ground, handle, ready: !!map && !refused, floor: map?.floor });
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
  const stageView = useMemo(() => ({ ...gv, drawn: (...at: Parameters<typeof gv.drawn>) => (gv.drawn(...at), cp.mv.follow(at[0]), heard.current?.(at[0])) }), [gv, cp.mv.follow, heard]);

  // ---- what is drawn ----
  const layers = useMemo(() => (view ? layersOf(view, new Set(kinds)) : []), [view, kinds]);
  const shapeAt = (s: Spot | null) => s && shapeOf(layers.find((l) => l.list === s.list)?.shapes ?? [], s.row);
  const shape = shapeAt(selected); // the layers' own object, so the same one until they change
  const monsters = useMemo(() => (view && map && walls ? monstersOf(view, { size: view.size, bits: walls }, map) : { all: [], wanted: 0 }), [view, map, walls]);
  const areasOn = kinds.includes("monster_areas"), npcsOn = kinds.includes("npcs");
  const [grassOn, setGrassOn] = useKept("server-maps:grass", true);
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
    const camera = handle.current?.camera, canvas = x.target;
    if (!camera || !map || !(canvas instanceof HTMLCanvasElement)) return null;
    const box = canvas.getBoundingClientRect(), caster = new THREE.Raycaster();
    camera.updateMatrixWorld();
    caster.setFromCamera(new THREE.Vector2(((x.clientX - box.left) / box.width) * 2 - 1, 1 - ((x.clientY - box.top) / box.height) * 2), camera);
    const { origin: o, direction: d } = caster.ray;
    return { ray: { from: [o.x, o.y, -o.z], way: [d.x, d.y, -d.z] }, pixel: pixelOf(camera, box.height) };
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
  const lookAt = (s: Shape | null) => {
    if (!s || !map) return;
    const foot = s.at && footOf(map, s.at, s.guard), boxes = foot ? [foot, ...s.path].map(([x, , z]) => ({ x0: x, x1: x, y0: foot[1], z0: z, z1: z })) : s.boxes;
    const low = (k: "x0" | "y0" | "z0") => boxes.reduce((n, b) => Math.min(n, b[k]), Infinity), high = (k: "x1" | "z1") => boxes.reduce((n, b) => Math.max(n, b[k]), -Infinity);
    const x = (low("x0") + high("x1")) / 2, z = (low("z0") + high("z1")) / 2;
    handle.current?.goTo(x, (map.field && !s.at ? map.floor(x, z, Infinity) : null) ?? low("y0"), z, Math.max(NEAR, high("x1") - low("x0"), high("z1") - low("z0")));
  };
  const box = useRef<HTMLDivElement>(null), editable = useApp((s) => !!s.tables[tableId]?.editable);
  const canvas = useCallback(() => box.current?.querySelector("canvas"), []);
  const g = useGizmo({
    map, handle, canvas, typing: () => open.current.size > 0, refuse, lockedServer: locked, write,
    server: selected && shape && view ? { ...selected, at: shape.at, angle: list === "npcs" ? (view.npcs[selected.row]?.angle ?? null) : null, free: drag.free && editable, name } : null,
    say: (words) => toast("warn", words),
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
  const [listed, setListed] = useKept("server-maps:place-list", false);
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
      const text = shapeAt(hit)?.text, holds = !!aimed && drag.holds(aimed);
      // The game names and outlines only what no studio thing or gesture has: a server thing or client place is the studio's.
      const drawing = t.mode === "area" || t.mode === "respawn" || t.mode === "soundZone" || t.mode === "namedBox";
      const gesture = holds || drawing || drag.moving || cp.mv.pointer.moving || g.dragging();
      gv.pointAt(gameHovers({ buttons: at.buttons, gesture, studio: !!hit || (cp.on && cp.mv.under(at)) }) ? at : null);
      const said = hit ? `${TITLES[hit.list][0]} ${hit.row}${text ? `: ${text}` : ""}${view ? hoverWords(rows.values, view.areas, hit.list, hit.row) : ""}` : null;
      setHover(hit || holds || gv.look === "game" ? { x: at.clientX - box.left, y: at.clientY - box.top, right: at.clientX > box.left + box.width / 2, holds, text: said } : null);
    });
  };
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    if (t.onKey(x)) return;
    // A client place selected takes the keys as on the .wld page: arrows, Page Up and Down, [ and ], Ctrl+Z.
    if (cp.sel) cp.mv.pointer.onKeyDown(x);
    if (x.defaultPrevented) return;
    if (!(x.target instanceof HTMLCanvasElement) || g.onKey(x)) return;
    drag.onKey(x);
    if (x.code !== "KeyF" || x.ctrlKey || x.altKey || x.metaKey || x.shiftKey) return;
    x.preventDefault();
    lookAt(shape);
  };

  // ---- history, versions, problems and notes (WorldTools) ----
  const worldMap = useMemo(() => ({ tableId, archiveId, entry: cp.read?.entry ?? null }), [tableId, archiveId, cp.read?.entry]);
  const here = () => {
    const b = shape?.boxes[0], c = cp.sel && cp.doc && lookOf(cp.doc, cp.sel);
    return shape?.at ? { x: shape.at[0], z: shape.at[2] } : b ? { x: (b.x0 + b.x1) / 2, z: (b.z0 + b.z1) / 2 } : c ? { x: c.at.x, z: c.at.z } : null;
  };

  /** What the pointer is on: a server thing (the studio's), else the game's placement. */
  const named = hover && (hover.text ?? hoverLabel(gv.hit, ga.known(gv.hit)));
  const focusMap = useCallback(() => canvas()?.focus({ preventScroll: true }), [canvas]);
  if (!view)
    return (
      <div className="relative min-h-0 flex-1">
        <div className="absolute top-3 left-3 z-10">{tools}</div>
        {problem ? <p role="alert" className="p-16 text-center text-sm text-err">{problem}</p> : <Loading />}
      </div>
    );
  return (
    <div className="flex min-h-0 flex-1">
      {listed && map && !refused && (
        <Suspense fallback={null}>
          <PlaceList client={cp.layers} server={layers} chosen={placed} onPick={(kind, row, look) => void pickPlace(kind, row, look)} onClose={() => setListed(false)} />
        </Suspense>
      )}
      <div
        ref={box}
        className={cx("relative flex min-w-0 flex-1 flex-col", t.mode === "area" || t.mode === "respawn" ? "cursor-crosshair" : drag.moving || hover?.holds || cp.mv.pointer.moving ? "cursor-move" : named && "cursor-pointer")}
        onPointerDownCapture={(x) => (cp.mv.pointer.onPointerDownCapture(x), x.isPropagationStopped() || t.onPointerDownCapture(x))}
        onPointerDown={(x) => ((down.current = { x: x.clientX, y: x.clientY }), leave(), g.dragging() || t.mode === "select" || drag.onDown(x))}
        onPointerMove={onMove}
        onPointerLeave={leave}
        onWheel={leave}
        onClick={(x) => void onClick(x)}
        onKeyDown={onKey}
      >
        {number !== null && source && <MapStage number={number} handle={handle} onMap={onMap} source={source} box={stageBox} view={stageView} onStudio={onStudio} side={size} />}
        {/* right-72: the switches beside it are that wide with the client's kinds, and the tool row wraps short of them. */}
        <div className="pointer-events-none absolute top-3 right-72 left-3 flex flex-col items-start gap-2 rounded-md *:pointer-events-auto">
          {tools}
          {map && !refused && (
            <Suspense fallback={null}>
              <ToolRow t={t} focusMap={focusMap} />
            </Suspense>
          )}
          {map && !refused && (
            <Button icon={ListTree} aria-pressed={listed} onClick={() => setListed(!listed)} title="Everything placed on the map, by kind, with its row and its name or file: filter it, choose a row, look at it">
              Placed on the map
            </Button>
          )}
          {number !== null && (
            <Suspense fallback={null}>
              <WorldTools
                map={worldMap} handle={handle} floor={map?.floor} draft={cp.draft ?? null} here={here} showClient={cp.select} namedTypes={cp.doc?.namedBoxes.map((b) => b.type) ?? []}
                showServer={(to, row) => (e.show(to as Kind, row), lookAt(shapeAt({ list: to as Kind, row })))}
              />
            </Suspense>
          )}
          {number !== null && (
            <Suspense fallback={null}>
              <WallsTools tableId={tableId} view={view} map={map} walls={walls} setWalls={setWalls} handle={handle} box={box} values={rows.values} valuesProblem={rows.problem} />
            </Suspense>
          )}
          {number !== null && map && !refused && (
            <Suspense fallback={null}>
              <StampsPanel
                map={worldMap} view={view} layers={layers} ground={map} doc={cp.doc ?? null} read={cp.read?.file.sha256 ?? ""} handle={handle} canvas={canvas} aim={aim}
                tools={t} say={(words) => toast("warn", words)} announce={announce}
              />
            </Suspense>
          )}
          {number !== null && (
            <Suspense fallback={null}>
              <ProofTools map={worldMap} view={view} floor={map} handle={handle} values={rows.values} doc={cp.doc ?? null} />
            </Suspense>
          )}
          {number !== null && map && !refused && (
            <Suspense fallback={null}>
              <ProposalsPanel
                map={worldMap} view={view} ground={map} doc={cp.doc ?? null} file={cp.file ?? null} read={cp.read?.file.sha256 ?? ""} draft={cp.draft ?? null} walls={walls} revision={read?.revision ?? -1} fresh={fresh} handle={handle}
                tools={t} say={(words) => toast("warn", words)} announce={announce}
              />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && number !== null && (
            <>
              <Button icon={CloudFog} onClick={air.toggle} title="The map's fog and sky, its music zones and ambient sounds, and its time of day">
                Atmosphere and sound
              </Button>
              {air.open && (
                <Suspense fallback={null}>
                  <AtmospherePanel tableId={tableId} archiveId={archiveId} number={number} entry={cp.read.entry} read={cp.read.file.sha256} file={cp.file} draft={cp.draft ?? null} handle={handle} select={cp.select} onClose={air.close} />
                </Suspense>
              )}
            </>
          )}
          {cp.read && cp.file && archiveId !== null && map?.terrain && !refused && (
            <Suspense fallback={null}>
              <TerrainPanel
                map={map} handle={handle} canvas={canvas} archiveId={archiveId} entry={cp.read.entry} read={cp.read.file.sha256} draft={cp.draft ?? null} edit={cp.mv.edit} deselect={cp.deselect}
                doc={cp.file} lists={cp.read.file.view.placementLists} undo={cp.mv.undo} edits={cp.mv.edits} redo={cp.mv.redo} redos={cp.mv.redos}
              />
            </Suspense>
          )}
          {cp.doc && !cp.doc.field && cp.doc.layout && archiveId !== null && (
            <Suspense fallback={null}>
              <DungeonPanel archiveId={archiveId} layout={cp.doc.layout} handle={handle} />
            </Suspense>
          )}
          {cp.read && cp.file && archiveId !== null && map && !refused && (
            <Suspense fallback={null}>
              <PlacePanel
                archiveId={archiveId} entry={cp.read.entry} handle={handle} canvas={canvas} floor={map.floor} doc={cp.doc} read={cp.read.file.sha256} edit={cp.mv.edit}
                select={(s) => (cp.choose(s), e.show(list, null))} say={(words) => toast("warn", words)} ladder={t.placeLadder}
              />
            </Suspense>
          )}
          {game && number !== null && <GameViewBar look={gv.picture} onLook={gv.setPicture} onSave={gv.save} saveWhy={gv.look === "game" ? null : NOT_SHOWN} actors={ga} />}
          {gv.card && <PlacementCard hit={gv.card} onClose={gv.closeCard} at={actorChosen === CATCHING_UP ? null : ga.known(gv.card)} words={actorChosen === CATCHING_UP ? CATCHING_UP : null} />}
          {gv.note && <p role="note" className="max-w-xl rounded-md bg-bg-0/90 px-2 py-1 text-xs text-text-1">{gv.note}</p>}
          {cp.problem && <p role="note" className="max-w-xl rounded-md bg-bg-0/90 px-2 py-1 text-xs text-warn">{cp.problem}</p>}
          {halves.offer && (
            <div role="group" aria-label="Both halves" className="flex max-w-xl flex-wrap items-center gap-2 rounded-md border border-line bg-bg-0/90 px-2 py-1.5 text-xs text-text-1">
              <span>{halves.offer.words}</span>
              <Button onClick={() => void halves.apply()}>Move it too</Button>
            </div>
          )}
          {cp.read && (cp.sel || cp.mv.edits > 0) && (
            <div className="flex max-w-xl flex-col gap-1 rounded-md border border-line bg-bg-0/90 px-2 py-1.5 text-xs text-text-1" role="group" aria-label="The client's place">
              {cp.card && (
                <Suspense fallback={null}>
                  <ClientCard card={cp.card} place={cp.place} onMove={cp.mv.move} onLook={cp.look} onClose={cp.deselect} />
                </Suspense>
              )}
              <div className="flex flex-wrap items-center gap-2">
                <Button icon={Undo2} disabled={!cp.mv.edits || cp.mv.busy} onClick={() => void t.step("Undo").then((both) => both || cp.mv.undo())} title="Takes the last edit of the client's map back, with the server's half of a gesture of both (Ctrl+Z)">
                  Undo
                </Button>
                {(t.canRedo() || cp.mv.redos > 0) && <Button icon={Redo2} disabled={cp.mv.busy} onClick={() => void t.step("Redo").then((both) => both || cp.mv.redo())} title="Makes the edit Undo took back again, with the server's half of a gesture of both (Ctrl+Y)">Redo</Button>}
                <span className="text-2xs text-text-2" role="status">
                  {cp.mv.edits ? `${formatCount(cp.mv.edits)} edit${cp.mv.edits === 1 ? "" : "s"} of the client's map, not saved: Save keeps them with the server map` : "No edits of the client's map"}
                </span>
              </div>
              {cp.mv.why && <p className="text-2xs text-text-2" role="note">{cp.mv.why}</p>}
            </div>
          )}
        </div>
        <div className="absolute top-3 right-3 flex max-h-[calc(100%-5rem)] flex-col overflow-y-auto rounded-md border border-line bg-bg-0/90 p-1 [&>*]:shrink-0" role="group" aria-label="Shown in the map">
          {cp.read && <MapSwitch on={cp.on} name="Client's places" more={formatCount(cp.count)} title={cp.on ? "Hide the places of the client's map" : "Show the places of the client's map"} turn={cp.turn} />}
          {cp.switches.map((k) => (
            <MapSwitch key={`client:${k.id}`} on={k.on} name={k.name} colour={k.colour} more={formatCount(k.count)} title={k.on ? "Hide them" : "Show them"} turn={() => cp.flip(k.id)} />
          ))}
          {layers.map((l) => (
            <MapSwitch key={l.list} on={l.on} name={TITLES[l.list][1]} colour={COLOURS[l.list]} more={formatCount(l.count)} title={l.on ? "Hide them" : "Show them"} turn={() => setKinds((now) => (l.on ? now.filter((k) => k !== l.list) : [...now, l.list]))} />
          ))}
          {cp.read && <MapSwitch on={air.hear} name="Hear the map" more={air.missing.length ? `${formatCount(air.missing.length)} missing` : undefined} title={air.missing.length ? `Not in the client: ${air.missing.join(", ")}` : air.hear ? "Stop the map's music and sounds" : "Play the music and nearby sounds of the client's map where the camera flies"} turn={() => (air.turnHear(), handle.current?.draw())} />}
          {air.hear && cp.doc && archiveId !== null && (
            <Suspense fallback={null}>
              <HearTheMap archiveId={archiveId} doc={cp.doc} listen={heard} missing={air.miss} />
            </Suspense>
          )}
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
          {areasOn && monsters.wanted > monsters.all.length && <p className="max-w-44 px-2 py-1 text-xs text-warn">Only {formatCount(monsters.all.length)} of {formatCount(monsters.wanted)} monsters are drawn</p>}
        </div>
        {t.rect && box.current && (
          <div aria-hidden className="pointer-events-none absolute z-10 border border-gold bg-gold/10" style={{ left: t.rect.x0 - box.current.getBoundingClientRect().left, top: t.rect.y0 - box.current.getBoundingClientRect().top, width: t.rect.x1 - t.rect.x0, height: t.rect.y1 - t.rect.y0 }} />
        )}
        {hover && named && (
          <p className="pointer-events-none absolute z-10 max-w-[70%] truncate rounded-md border border-line bg-bg-0/95 px-2 py-1 text-xs text-text-0" style={{ left: hover.x, top: hover.y, transform: `translate(${hover.right ? "calc(-100% - 12px)" : "14px"}, 14px)` }}>
            {named}
          </p>
        )}
      </div>
      <MapPanel
        tableId={tableId} e={e} list={list} view={view} layers={layers} fresh={fresh} drafts={drafts} settled={settled} focusMap={focusMap} below={shape && map && list === "npcs" ? sunk(map, shape) : 0}
        goTo={(to, row) => (e.show(to, row), lookAt(shapeAt({ list: to, row })))}
      />
    </div>
  );
}
