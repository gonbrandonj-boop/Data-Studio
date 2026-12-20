// The floors of the map's dungeon (the .DG its .wld names) on a server map's 3D page: read by the backend
// (floorsApi.ts) and looked up here (floors.ts), so the pointer finds the floor it points at, End and the Place tool
// put a thing on the floor under it, and the camera walks and measures its height on the floors. What is shown of them
// is kept here too, so it stays while the panel is closed: a storey alone (the stage cuts the picture to its band and
// rays meet only its floors), the ceilings left out, and the collision's own picture. Only read: nothing here writes
// the .DG, and a placed thing put on a floor is an edit of the map's .wld.

import { useCallback, useEffect, useMemo, useState } from "react";
import * as THREE from "three";
import { errorMessage } from "../../../lib/api";
import { floorsApi, type DungeonFloors, type FloorSource } from "../../../lib/legacy/floorsApi.ts";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import { DUNGEON_KEPT } from "../useDungeonPieces";
import { floorIndex, kindPicture, withoutCeilings, type Band, type FloorIndex } from "./floors.ts";

/** What the collision's picture shows: nothing, the floors that can be stood on, or every triangle. */
export type KindsShown = "off" | "floors" | "all";

interface Read { of: string; entry: number; floors: DungeonFloors; index: FloorIndex }
/** What is shown of the floors of dungeon `of`. */
interface Shown { of: string; band: Band | null; level: number | null; ceilings: boolean; kinds: KindsShown; through: boolean }
const ALL: Omit<Shown, "of"> = { band: null, level: null, ceilings: false, kinds: "off", through: false };
/** How far the collision's picture stands off its triangles, so one lying in a drawn floor is seen on it. */
const LIFT = 0.04;

/** The layout's meshes with their ceilings left out (`open`) or whole. A mesh keeps both shapes: the one without
 *  ceilings shares the whole one's corners and has its own list of triangles, and is the map's to free (`own`). */
function setCeilings(group: THREE.Object3D | undefined, open: boolean, own: ClientMap["own"]): boolean {
  let changed = false;
  group?.traverse((o) => {
    if (!(o instanceof THREE.Mesh)) return;
    const kept = o.userData as { whole?: THREE.BufferGeometry; open?: THREE.BufferGeometry };
    const whole = (kept.whole ??= o.geometry as THREE.BufferGeometry);
    if (open && !kept.open) {
      const index = whole.getIndex(), normals = whole.getAttribute("normal");
      if (!index || !normals) return;
      const without = new THREE.BufferGeometry();
      for (const [name, corners] of Object.entries(whole.attributes)) without.setAttribute(name, corners);
      without.setIndex(new THREE.BufferAttribute(withoutCeilings(index.array, normals.array), 1));
      [without.boundingBox, without.boundingSphere] = [whole.boundingBox, whole.boundingSphere];
      kept.open = own(without);
    }
    const want = open ? (kept.open ?? whole) : whole;
    if (o.geometry !== want) ((o.geometry = want), (changed = true));
  });
  return changed;
}

/** The collision's picture: each triangle in its kind's colour, see-through, with its edges. `through`: seen through
 *  what is drawn too, as collision under a drawn floor or inside a wall is hidden otherwise. */
function drawKinds(floors: DungeonFloors, only: boolean, through: boolean) {
  const { positions, colours } = kindPicture(floors.triangles, floors.kinds, only, LIFT);
  const geometry = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(positions, 3)).setAttribute("color", new THREE.BufferAttribute(colours, 3));
  const fill = new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.38, depthWrite: false, depthTest: !through, side: THREE.DoubleSide });
  const edges = new THREE.WireframeGeometry(geometry), line = new THREE.LineBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.35, depthWrite: false, depthTest: !through });
  const root = new THREE.Group();
  root.name = "dungeon floors";
  root.add(new THREE.Mesh(geometry, fill), new THREE.LineSegments(edges, line));
  root.renderOrder = 5;
  return { root, dispose: () => (geometry.dispose(), edges.dispose(), fill.dispose(), line.dispose()) };
}

export function useDungeonFloors({ archiveId, layout, handle, map, ready, files }: {
  archiveId: number | null;
  /** The .DG the map's .wld names; empty for a field. */
  layout: string;
  handle: React.RefObject<StageHandle | null>;
  /** The map the stage shows; its floors are set here. */
  map: ClientMap | null;
  ready: boolean;
  /** Counts the client's files changing: the floors are read again. */
  files: unknown;
}) {
  const dg = layout ? `World\\Dungeon\\${layout}` : "";
  /** The triangles asked for; null: the backend's choice (the collision where any can be stood on). */
  const [asked, setAsked] = useState<FloorSource | null>(null);
  const [read, setRead] = useState<Read | null>(null), [problem, setProblem] = useState<string | null>(null), [reading, setReading] = useState(false);
  const [kept, setKept] = useState(0), of = `${archiveId}|${dg}`, key = `${of}|${asked}`;
  useEffect(() => {
    const again = () => setKept((n) => n + 1);
    window.addEventListener(DUNGEON_KEPT, again);
    return () => window.removeEventListener(DUNGEON_KEPT, again);
  }, []);
  useEffect(() => {
    if (archiveId === null || !dg) return void (setRead(null), setProblem(null), setReading(false));
    let live = true; // the latest answer wins
    setReading(true);
    (async (): Promise<Read | null> => {
      const [entry] = await mapsApi.files(archiveId, [dg]);
      if (entry === null || entry === undefined) return null;
      const floors = await floorsApi.read(archiveId, entry, asked);
      return { of: key, entry, floors, index: floorIndex(floors.triangles, floors.kinds) };
    })().then(
      (got) => live && (setRead(got), setReading(false), setProblem(got ? null : `The client has no ${dg}, so this dungeon has no floor here: nothing can be put on one.`)),
      (e: unknown) => live && (setRead(null), setReading(false), setProblem(`The floors of ${dg} could not be read, so this dungeon has no floor here: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, dg, asked, files, kept]);
  const now = read?.of === key ? read : null;

  // The map answers from the floors while they are these.
  useEffect(() => {
    if (!map || map.field) return;
    map.floors = now?.index ?? null;
    handle.current?.draw();
    return () => void (map.floors = null);
  }, [map, now, handle]);

  const [stored, setShown] = useState<Shown>({ of, ...ALL }), mine = stored.of === of ? stored : { of, ...ALL };
  const set = useCallback((next: Partial<Omit<Shown, "of">>) => setShown((was) => ({ ...(was.of === of ? was : { of, ...ALL }), ...next })), [of]);
  // A storey shown alone is one of the floors as read: read otherwise (another source, the file changed), its band
  // stays as a band of heights and names no storey.
  const storey = mine.level === null ? undefined : now?.floors.levels[mine.level];
  const shown = useMemo(() => (mine.level === null || (storey && mine.band && storey.from === mine.band[0] && storey.to === mine.band[1]) ? mine : { ...mine, level: null }), [mine, storey]);
  /** Asks for other triangles: every floor is shown again, as the storeys are then others. */
  const ask = useCallback((source: FloorSource | null) => (setAsked(source), set({ level: null, band: null })), [set]);

  // A storey alone: the stage cuts the picture to its band, and rays and picks keep to it.
  const band = now && shown.band;
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || !ready || !band) return;
    map.band = band;
    stage.setBand(band);
    return () => ((map.band = null), stage.setBand(null));
  }, [handle, map, ready, band]);

  // The ceilings left out of the layout's meshes, which come in behind the map: looked at after every picture.
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || !ready || !shown.ceilings) return;
    const layoutMeshes = () => map.group.getObjectByName("dungeon");
    const apply = () => void (setCeilings(layoutMeshes(), true, map.own) && stage.draw());
    apply();
    const stop = stage.watch(apply);
    return () => (stop(), setCeilings(layoutMeshes(), false, map.own), stage.draw());
  }, [handle, map, ready, shown.ceilings]);

  // The collision's picture.
  const floors = now?.floors ?? null;
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !ready || !floors || shown.kinds === "off") return;
    const drawn = drawKinds(floors, shown.kinds === "floors", shown.through);
    stage.scene.add(drawn.root);
    stage.draw();
    return () => (stage.scene.remove(drawn.root), drawn.dispose(), stage.draw());
  }, [handle, ready, floors, shown.kinds, shown.through]);

  return useMemo(
    () => ({
      /** The .DG in the client's words; empty for a field. */
      dg,
      /** The floors as read: null while they are read, for a field, and when they cannot be (`problem`). */
      floors,
      index: now?.index ?? null,
      entry: now?.entry ?? null,
      reading,
      problem,
      /** The triangles asked for (null: the backend's choice), and asking for others. */
      asked,
      ask,
      shown,
      set,
    }),
    [dg, floors, now, reading, problem, asked, ask, shown, set],
  );
}

export type DungeonFloorsState = ReturnType<typeof useDungeonFloors>;
