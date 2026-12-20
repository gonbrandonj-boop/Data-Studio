// The ground under an old client's server map: the same client's world\<n>.wld, the file the client reads for map n, drawn
// with its slots' textures and its water, then the models it places, loaded behind it a few at a time (clientScene.ts).
// Nothing is guessed: a map whose client has no field for it is shown without ground, and says why.

import * as THREE from "three";
import { errorMessage, type MapTerrain } from "../../lib/api";
import { coverApi, type Coverage, type Lights } from "../../lib/legacy/coverApi.ts";
import { mapsApi, type GroundTextures } from "../../lib/legacy/mapsApi";
import { readMapValue, type V3, type WorldDoc } from "../world/mapModel";
import { groundMaterial, groupsIn, liveModels, owner, waterPlane, type LiveModels, type Motion } from "./clientScene";
import { coverGround, covers, type CoverGround } from "./coverGround";
import { patchGeometry, patchIndex } from "./ground";
import { CELL, fieldNormals, heightAt, PATCH } from "./place";
import type { Band, FloorIndex } from "./dungeon/floors";
import type { DrawnRow, Footprint, Seen } from "./livePlaces";
import type { RuledRows } from "./clientModels";
import type { Ground } from "./tools/groundHit";

/** What is still not drawn for an old client. */
const NOT_DRAWN = "its effects are marked by points here, not played";

/** Where the models stand: `done` of `total` files read. */
export interface Loading { part: string; done: number; total: number }

export interface ClientMap {
  /** Its shapes are on the graphics card only, so a raycaster finds nothing in them: ask `floor`. */
  group: THREE.Group;
  /** The grass, a group of its own: its switch. */
  grass: THREE.Group;
  field: boolean;
  /** A field's heights and slots as drawn: the terrain tools change them in place and redraw (terrain/live.ts). */
  terrain: MapTerrain | null;
  /** The ground blended as the game blends it, where the client has coverage textures for the field: the coverage
   *  brush paints its pictures (coverGround.ts). Null: the ground is drawn one slot a sample. */
  cover: CoverGround | null;
  /** A field's side in the game's steps; 0 for a dungeon. */
  extent: number;
  /** The height of the ground at the game's x and z: a field's, or the highest floor of a dungeon at or below `below`
   *  (`floors`); null without one. */
  floor: (x: number, z: number, below: number) => number | null;
  /** The map's own heights and slots while another tool's plan is drawn on `terrain` (the generator's, looked at before
   *  it is kept): `floor` answers from these, so that nothing, on either half of the map, is measured from ground that
   *  is not the map's. Null: what is drawn is the map's. */
  beneath: MapTerrain | null;
  /** The height of the ground as it is drawn: `floor`'s, but for a plan drawn over it. For what is drawn on the plan. */
  shownFloor: (x: number, z: number, below: number) => number | null;
  /** A dungeon's floors (dungeon/floors.ts) once they are read (dungeon/useDungeonFloors.ts): `floor` and `rayFloor`
   *  answer from them. Null for a field, and for a dungeon whose floors are not read: it has no ground then. */
  floors: FloorIndex | null;
  /** The heights of a dungeon shown alone (a storey); null: all. A ray meets only the floors in it, and only the placed
   *  models it reaches in it are picked. */
  band: Band | null;
  /** A dungeon: the floor a ray meets first from above, in `band`. Null for a field, whose ground `floor` gives. */
  rayFloor: Ground["rayFloor"];
  /** Said over the map: where its ground came from, or why there is none. */
  note: string;
  /** The files that are not there or do not open, with why. */
  missing: string[];
  /** The models still loading; null once all are there. */
  loading: Loading | null;
  /** Called after each model and once all are there: draw again. */
  onChange: () => void;
  /** The models follow `doc` (the file with the tab's edits and a drag drawn over it): moved rows move, added rows are
   *  drawn (their model loaded when new), removed rows go. `hidden`: rows not drawn. Calls `onChange` when the picture
   *  changed, and again once a model it had to read is drawn. */
  syncPlaces(doc: WorldDoc & { ruled?: readonly RuledRows[] }, hidden?: (layer: string, row: number) => boolean): void;
  /** The placed models `ray` (client space) passes through, by the triangle it hits first, nearest first. Rows hidden by
   *  the last sync, thinned grass that is not drawn, and the models of a group switched off are never returned. */
  pickModels(ray: { from: V3; way: V3 }): { layer: string; row: number; distance: number }[];
  /** What `camera` sees of the placed models is what the next picture draws of them: a model wholly outside the view is
   *  left out, and grass farther than `grassFar` steps from the camera (Infinity: however far). Gives the instances
   *  drawn of those there are; null with no models. The stage asks it before each picture (MapStage). */
  seen(camera: THREE.Camera, grassFar: number): Seen | null;
  /** Models, textures, motions and frames asked of the program and not answered yet. */
  pending(): number;
  /** How long the last pick of a placed model and the last redrawing of the ground took, in milliseconds; null before
   *  the first. */
  timed: { pick: number | null; terrain: number | null };
  /** The eight corners (client space) of the box around row's model as it is placed now; null when it draws no model
   *  (missing file, not loaded yet, degenerate basis). */
  cornersOf(layer: string, row: number): V3[] | null;
  /** The rows drawn with a model, seen from above (livePlaces.ts `footprints`). */
  footprints(): Footprint[];
  /** The rows drawn with a model, each with its file, its triangles and its scene matrix (livePlaces.ts `drawnRows`). */
  drawnRows(): DrawnRow[];
  /** A frame of `ms` milliseconds has passed: the moving buildings (MANI rows) and the vertex-frame models of lists 4
   *  and 5 take it by the game's own rules (anim/). True when the picture changed: draw again. */
  animate(ms: number): boolean;
  /** All that moves stands as the game starts it; calls `onChange` when the picture changed. */
  rest(): void;
  /** What of the map moves, of what is read so far. */
  moving(): Motion;
  /** Frees what it is given with the map. */
  own: <T extends { dispose: () => void }>(x: T) => T;
  dispose: () => void;
}

/** The .wld's own value, for its placements and water; null when it is not a map. */
const worldOf = (archiveId: number, entry: number) =>
  mapsApi.open(archiveId, entry).then((m) => (m.view.kind === "world" ? (readMapValue("world", m.view.value) as WorldDoc | null) : null));

/** Map `number` of the old client `archiveId`, `size` steps wide: its ground, or none and why (`note`). `null`: a map of
 *  a linked server folder whose client is not open. The models follow, until the map is disposed. */
export async function legacyGround(archiveId: number | null, number: number, size: number, stop: AbortSignal): Promise<ClientMap> {
  const file = `world\\${number}.wld`;
  let ground: MapTerrain | null = null, textures: GroundTextures | null = null, doc: WorldDoc | null = null, note: string;
  let blend: { coverage: Coverage; lights: Lights } | null = null, unblended: string | null = null;
  if (archiveId === null) note = `The client linked to this server's Data folder is not open, so this map has no ground here: open that client to draw its ${file}.`;
  else {
    const entry = await mapsApi.world(archiveId, number);
    if (entry === null) note = `The client has no ${file}, so this map has no ground here.`;
    else
      try {
        ground = await mapsApi.terrain(archiveId, entry);
        [textures, doc] = await Promise.all([ground ? mapsApi.groundTextures(archiveId, entry) : null, worldOf(archiveId, entry)]);
        // The coverage and light textures are the client's own files beside the map; without them the ground is
        // still drawn, one slot a sample, and says why.
        if (ground && textures)
          try {
            const [coverage, lights] = await Promise.all([coverApi.coverage(archiveId, entry, []), coverApi.lights(archiveId, entry)]);
            if (covers(coverage, ground.extent)) blend = { coverage, lights };
          } catch (e) {
            unblended = `the coverage textures of ${file}: ${errorMessage(e)}`;
          }
        note = ground ? `The ground is the client's ${file}: ${NOT_DRAWN}.` : doc && !doc.field && doc.layout ? `A dungeon has no ground: its floors are those of its layout ${doc.layout} (Tools, Dungeon floors); ${NOT_DRAWN}.` : `The client's ${file} has no whole height grid, so this map has no ground here: ${NOT_DRAWN}.`;
      } catch (e) {
        note = `The client's ${file} could not be read, so this map has no ground here: ${errorMessage(e)}`;
      }
  }
  stop.throwIfAborted();
  const { own, free } = owner(), field = ground, group = new THREE.Group(), quit = new AbortController();
  const groupOf = groupsIn(group);
  let live: LiveModels | null = null;
  const map: ClientMap = {
    group,
    grass: groupOf("grass"),
    field: field !== null,
    terrain: field,
    cover: null,
    extent: field?.extent ?? 0,
    floor: field ? (x, z) => heightAt(map.beneath ?? field, x, z) : (x, z, below) => map.floors?.under(x, z, below) ?? null,
    beneath: null,
    shownFloor: field ? (x, z) => heightAt(field, x, z) : (x, z, below) => map.floors?.under(x, z, below) ?? null,
    floors: null,
    band: null,
    rayFloor: field ? null : (from, way) => map.floors?.ray(from, way, map.band) ?? null,
    note,
    missing: [...(textures?.missing ?? []), ...(blend?.lights.unread ?? []), ...(unblended ? [unblended] : [])],
    loading: null,
    onChange: () => undefined,
    syncPlaces: (d, hidden) => void (live?.sync(d, hidden) && map.onChange()),
    seen: (camera, grassFar) => live?.cull(camera, group, grassFar) ?? null,
    pending: () => live?.pending() ?? 0,
    timed: { pick: null, terrain: null },
    pickModels: (ray) => {
      const began = performance.now(), hits = live?.pick(ray) ?? [], band = map.band, long = Math.hypot(ray.way.x, ray.way.y, ray.way.z);
      map.timed.pick = performance.now() - began;
      // A storey shown alone: what the ray reaches outside its heights is not drawn, so it is not picked.
      return band && long > 0 ? hits.filter((h) => ((y) => y >= band[0] && y < band[1])(ray.from.y + (ray.way.y / long) * h.distance)) : hits;
    },
    cornersOf: (layer, row) => live?.corners(layer, row) ?? null,
    footprints: () => live?.footprints() ?? [],
    drawnRows: () => live?.drawnRows() ?? [],
    animate: (ms) => (!quit.signal.aborted && live?.animate(ms)) || false,
    rest: () => void (!quit.signal.aborted && live?.rest() && map.onChange()),
    moving: () => live?.moving() ?? { buildings: 0, named: 0, reading: 0, vertex: 0, any: false },
    own,
    dispose: () => {
      quit.abort();
      group.removeFromParent();
      group.clear();
      free();
    },
  };
  if (field) {
    const patches = Math.floor(field.extent / (PATCH * CELL)), index = patchIndex(), drawn = groupOf("ground");
    map.cover = textures && blend ? coverGround(textures, blend.coverage, blend.lights, field.materials, field.side, true, own) : null;
    const material = own(map.cover?.material ?? (textures ? groundMaterial(textures, field.materials, field.side, true, own) : new THREE.MeshLambertMaterial({ color: 0x8a8f74 })));
    for (let z = 0; z < patches; z++)
      for (let x = 0; x < patches; x++) {
        const geometry = own(patchGeometry(field, x, z, index));
        geometry.setAttribute("normal", new THREE.BufferAttribute(fieldNormals(field, x, z), 3));
        drawn.add(new THREE.Mesh(geometry, material));
      }
    if (doc?.water) groupOf("water").add(waterPlane(field.extent, own));
  } else {
    // Not drawn: the map's own size, for the camera.
    const extent = new THREE.Mesh(own(new THREE.PlaneGeometry(size, size).rotateX(-Math.PI / 2).translate(size / 2, 0, -size / 2)));
    extent.visible = false;
    group.add(extent);
  }
  if (archiveId !== null && doc) {
    map.loading = { part: "models", done: 0, total: 0 };
    const miss = (f: string, why?: unknown) => void map.missing.push(why === undefined ? f : `${f}: ${errorMessage(why)}`);
    const on = (done: number, total: number) => ((map.loading = { part: "models", done, total }), map.onChange());
    const end = () => ((map.loading = null), map.onChange());
    live = liveModels(archiveId, doc, groupOf, own, miss, quit.signal, on, () => map.onChange());
    void live.ready.then(end, (e: unknown) => (quit.signal.aborted || miss("the models", e), end()));
  }
  return map;
}
