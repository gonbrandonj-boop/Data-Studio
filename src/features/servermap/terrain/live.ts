// The map tab's ground drawn again after the terrain tools change its heights or slots in place: only the samples of
// the box changed (and one around it, for the light) are written to the patches that hold them.

import * as THREE from "three";
import type { MapTerrain } from "../../../lib/api";
import type { ClientMap } from "../legacyGround";
import { CELL, heightAt, PATCH } from "../place.ts";
import type { Box } from "./brush";

/** The patch meshes of `map`'s ground, by patch: z * patches + x. */
const meshesOf = (map: ClientMap) => (map.group.getObjectByName("ground")?.children ?? []).filter((o): o is THREE.Mesh => o instanceof THREE.Mesh);

/** Writes `t`'s heights and the light they give to patch (`px`, `pz`) of `mesh` over samples `c0..c1`, `r0..r1`. */
function writePatch(mesh: THREE.Mesh, t: MapTerrain, px: number, pz: number, [c0, c1, r0, r1]: [number, number, number, number]) {
  const position = mesh.geometry.getAttribute("position") as THREE.BufferAttribute, normal = mesh.geometry.getAttribute("normal") as THREE.BufferAttribute | undefined;
  const row = PATCH + 1, last = t.side - 1;
  const h = (x: number, z: number) => t.heights[Math.min(Math.max(z, 0), last) * t.side + Math.min(Math.max(x, 0), last)]!;
  for (let r = Math.max(r0, pz * PATCH); r <= Math.min(r1, pz * PATCH + PATCH); r++)
    for (let c = Math.max(c0, px * PATCH); c <= Math.min(c1, px * PATCH + PATCH); c++) {
      const k = (r - pz * PATCH) * row + (c - px * PATCH);
      position.setY(k, h(c, r));
      if (!normal) continue;
      // As place.ts fieldNormals: the cross of the two slopes.
      const nx = h(c - 1, r) - h(c + 1, r), ny = 2 * CELL, nz = h(c, r + 1) - h(c, r - 1), length = Math.hypot(nx, ny, nz);
      normal.setXYZ(k, nx / length, ny / length, nz / length);
    }
  position.needsUpdate = true;
  if (normal) normal.needsUpdate = true;
  mesh.geometry.computeBoundingSphere();
}

/** Draws `map`'s ground again over `box` (null: all of it), and its slots. */
export function redrawGround(map: ClientMap, box: Box | null): void {
  const t = map.terrain;
  if (!t) return;
  const patches = Math.floor(t.extent / (PATCH * CELL)), meshes = meshesOf(map);
  const span: [number, number, number, number] = box ? [box.x - 1, box.x + box.w, box.z - 1, box.z + box.h] : [0, t.side - 1, 0, t.side - 1];
  meshes.forEach((mesh, i) => {
    const px = i % patches, pz = Math.floor(i / patches);
    if (span[1] < px * PATCH || span[0] > px * PATCH + PATCH || span[3] < pz * PATCH || span[2] > pz * PATCH + PATCH) return;
    writePatch(mesh, t, px, pz, span);
  });
  const slots = (meshes[0]?.material as THREE.ShaderMaterial | undefined)?.uniforms?.slots?.value as THREE.DataTexture | undefined;
  if (slots) slots.needsUpdate = true;
}

/** A field's ground as a 3D view draws it: its arrays, which the tools change in place, the ground's height at the
 *  game's x and z, and what draws it again over a box of samples (null: all). */
export interface GroundView {
  terrain: Pick<MapTerrain, "side" | "heights" | "materials">;
  floor: (x: number, z: number) => number | null;
  redraw: (box: Box | null) => void;
}

/** The map tab's ground. */
export const clientGround = (map: ClientMap): GroundView | null =>
  map.terrain && { terrain: map.terrain, floor: (x, z) => map.floor(x, z, Infinity), redraw: (box) => redrawGround(map, box) };

/** Writes `t`'s heights and the light they give over `box` (null: all) to the .wld page's ground mesh (TerrainViewport:
 *  one vertex a sample, in the client's space), and its slots to the textured look. */
function redrawMesh(scene: THREE.Object3D, t: GroundView["terrain"], box: Box | null) {
  let mesh: THREE.Mesh | null = null;
  scene.traverse((o) => {
    if (!mesh && o instanceof THREE.Mesh && o.geometry.getAttribute("position")?.count === t.side * t.side) mesh = o;
  });
  const m = mesh as THREE.Mesh | null;
  if (!m) return;
  const position = m.geometry.getAttribute("position") as THREE.BufferAttribute, normal = m.geometry.getAttribute("normal") as THREE.BufferAttribute | undefined;
  const last = t.side - 1, h = (x: number, z: number) => t.heights[Math.min(Math.max(z, 0), last) * t.side + Math.min(Math.max(x, 0), last)]!;
  const [c0, c1, r0, r1] = box ? [box.x - 1, box.x + box.w, box.z - 1, box.z + box.h] : [0, last, 0, last];
  for (let r = Math.max(0, r0); r <= Math.min(last, r1); r++)
    for (let c = Math.max(0, c0); c <= Math.min(last, c1); c++) {
      const k = r * t.side + c;
      position.setY(k, h(c, r));
      // Its z is the client's, so the slope along z turns the other way to place.ts's.
      const nx = h(c - 1, r) - h(c + 1, r), ny = 2 * CELL, nz = h(c, r - 1) - h(c, r + 1), length = Math.hypot(nx, ny, nz);
      normal?.setXYZ(k, nx / length, ny / length, nz / length);
    }
  position.needsUpdate = true;
  if (normal) normal.needsUpdate = true;
  m.geometry.computeBoundingSphere();
  const look = m.material as THREE.ShaderMaterial;
  const slots = look.uniforms?.slots?.value as THREE.DataTexture | undefined;
  if (slots) slots.needsUpdate = true;
}

/** The .wld page's ground: `terrain` drawn by TerrainViewport in `stage`'s scene. */
export const meshGround = (stage: { current: { scene: THREE.Object3D } | null }, terrain: GroundView["terrain"]): GroundView => ({
  terrain,
  floor: (x, z) => heightAt(terrain, x, z),
  redraw: (box) => stage.current && redrawMesh(stage.current.scene, terrain, box),
});

/** Puts `edited`'s heights and slots in `view`'s own arrays, where its floor and its drawing read them. False when it is
 *  not the same field. */
export function takeGround(view: GroundView, edited: MapTerrain): boolean {
  const t = view.terrain;
  if (t.side !== edited.side || t.heights.length !== edited.heights.length) return false;
  t.heights.set(edited.heights);
  t.materials.set(edited.materials);
  view.redraw(null);
  return true;
}
