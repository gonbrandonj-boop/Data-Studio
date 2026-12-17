// The ground under an old client's server map: the same client's world\<n>.wld, the file the client reads for map n, its
// heights drawn plain. Nothing is guessed: a map whose client has no field for it is shown without ground, and says why.

import * as THREE from "three";
import { errorMessage, type MapTerrain } from "../../lib/api";
import { mapsApi } from "../../lib/legacy/mapsApi";
import { patchGeometry, patchIndex } from "./ground";
import { CELL, fieldNormals, heightAt, PATCH } from "./place";

/** What is not drawn for an old client. */
const PLAIN = "its textures, water, buildings and trees are not drawn for an old client";

export interface ClientMap {
  /** Its shapes are on the graphics card only, so a raycaster finds nothing in them: ask `floor`. */
  group: THREE.Group;
  field: boolean;
  /** A field's side in the game's steps; 0 for a dungeon. */
  extent: number;
  /** The height of the ground at the game's x and z; null without one. */
  floor: (x: number, z: number, below: number) => number | null;
  /** Said over the map: where its ground came from, or why there is none. */
  note: string;
  dispose: () => void;
}

/** Map `number` of the old client `archiveId`, `size` steps wide: its ground, or none and why (`note`). `null`: a map of
 *  a linked server folder whose client is not open. */
export async function legacyGround(archiveId: number | null, number: number, size: number, stop: AbortSignal): Promise<ClientMap> {
  const file = `world\\${number}.wld`;
  let ground: MapTerrain | null = null, note: string;
  if (archiveId === null) note = `The client linked to this server's Data folder is not open, so this map has no ground here: open that client to draw its ${file}.`;
  else {
    const entry = await mapsApi.world(archiveId, number);
    if (entry === null) note = `The client has no ${file}, so this map has no ground here.`;
    else
      try {
        ground = await mapsApi.terrain(archiveId, entry);
        note = ground ? `The ground is the client's ${file}, its heights only: ${PLAIN}.` : `The client's ${file} has no whole height grid (a dungeon has none), so this map has no ground here: ${PLAIN}.`;
      } catch (e) {
        note = `The client's ${file} could not be read, so this map has no ground here: ${errorMessage(e)}`;
      }
  }
  stop.throwIfAborted();
  const made = new Set<{ dispose: () => void }>(), field = ground, group = new THREE.Group();
  const own = <T extends { dispose: () => void }>(x: T) => (made.add(x), x);
  const map: ClientMap = {
    group,
    field: field !== null,
    extent: field?.extent ?? 0,
    floor: field ? (x, z) => heightAt(field, x, z) : () => null,
    note,
    dispose: () => {
      group.removeFromParent();
      group.clear();
      made.forEach((x) => x.dispose());
      made.clear();
    },
  };
  if (field) {
    const patches = Math.floor(field.extent / (PATCH * CELL)), index = patchIndex(), material = own(new THREE.MeshLambertMaterial({ color: 0x8a8f74 }));
    for (let z = 0; z < patches; z++)
      for (let x = 0; x < patches; x++) {
        const geometry = own(patchGeometry(field, x, z, index));
        geometry.setAttribute("normal", new THREE.BufferAttribute(fieldNormals(field, x, z), 3));
        group.add(new THREE.Mesh(geometry, material));
      }
  } else {
    // Not drawn: the map's own size, for the camera.
    const extent = new THREE.Mesh(own(new THREE.PlaneGeometry(size, size).rotateX(-Math.PI / 2).translate(size / 2, 0, -size / 2)));
    extent.visible = false;
    group.add(extent);
  }
  return map;
}
