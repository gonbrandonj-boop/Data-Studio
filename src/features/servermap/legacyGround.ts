// The ground under an old client's server map: the same client's world\<n>.wld, the file the client reads for map n, drawn
// with its slots' textures and its water, then the models it places, loaded behind it a few at a time (clientScene.ts).
// Nothing is guessed: a map whose client has no field for it is shown without ground, and says why.

import * as THREE from "three";
import { errorMessage, type MapTerrain } from "../../lib/api";
import { mapsApi, type GroundTextures } from "../../lib/legacy/mapsApi";
import { readMapValue, type WorldDoc } from "../world/mapModel";
import { groundMaterial, groupsIn, owner, placeModels, waterPlane } from "./clientScene";
import { patchGeometry, patchIndex } from "./ground";
import { CELL, fieldNormals, heightAt, PATCH } from "./place";

/** What is still not drawn for an old client. */
const NOT_DRAWN = "its effects and moving parts are not drawn for an old client";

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
  /** A field's side in the game's steps; 0 for a dungeon. */
  extent: number;
  /** The height of the ground at the game's x and z; null without one. */
  floor: (x: number, z: number, below: number) => number | null;
  /** Said over the map: where its ground came from, or why there is none. */
  note: string;
  /** The files that are not there or do not open, with why. */
  missing: string[];
  /** The models still loading; null once all are there. */
  loading: Loading | null;
  /** Called after each model and once all are there: draw again. */
  onChange: () => void;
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
  if (archiveId === null) note = `The client linked to this server's Data folder is not open, so this map has no ground here: open that client to draw its ${file}.`;
  else {
    const entry = await mapsApi.world(archiveId, number);
    if (entry === null) note = `The client has no ${file}, so this map has no ground here.`;
    else
      try {
        ground = await mapsApi.terrain(archiveId, entry);
        [textures, doc] = await Promise.all([ground ? mapsApi.groundTextures(archiveId, entry) : null, worldOf(archiveId, entry)]);
        note = ground ? `The ground is the client's ${file}: ${NOT_DRAWN}.` : `The client's ${file} has no whole height grid (a dungeon has none), so this map has no ground here: ${NOT_DRAWN}.`;
      } catch (e) {
        note = `The client's ${file} could not be read, so this map has no ground here: ${errorMessage(e)}`;
      }
  }
  stop.throwIfAborted();
  const { own, free } = owner(), field = ground, group = new THREE.Group(), quit = new AbortController();
  const groupOf = groupsIn(group);
  const map: ClientMap = {
    group,
    grass: groupOf("grass"),
    field: field !== null,
    terrain: field,
    extent: field?.extent ?? 0,
    floor: field ? (x, z) => heightAt(field, x, z) : () => null,
    note,
    missing: [...(textures?.missing ?? [])],
    loading: null,
    onChange: () => undefined,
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
    const material = own(textures ? groundMaterial(textures, field.materials, field.side, true, own) : new THREE.MeshLambertMaterial({ color: 0x8a8f74 }));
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
    void placeModels(archiveId, doc, groupOf, own, miss, quit.signal, on).then(end, end);
  }
  return map;
}
