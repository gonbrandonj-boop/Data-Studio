// The map tab's ground drawn again after the terrain tools change its heights or slots in place: only the samples of
// the box changed (and one around it, for the light) are written to the patches that hold them, only those samples
// are sent to the graphics card again, and only those patches get their bounds worked out again.

import * as THREE from "three";
import type { MapTerrain } from "../../../lib/api";
import type { CoverGround } from "../coverGround";
import type { ClientMap } from "../legacyGround";
import type { Footprint } from "../livePlaces";
import { CELL, heightAt, PATCH } from "../place.ts";
import type { Box } from "./brush";

/** The patch meshes of `map`'s ground, by patch: z * patches + x. */
const meshesOf = (map: ClientMap) => (map.group.getObjectByName("ground")?.children ?? []).filter((o): o is THREE.Mesh => o instanceof THREE.Mesh);

/** The attributes all of which waits to be sent. three.js sends an attribute when its mesh is next drawn, so a patch out
 *  of view waits; and it sends only the ranges that wait when there are any. So "all of it" drops the ranges waiting,
 *  and stays "all of it" until it is sent: a range asked for meanwhile would otherwise be all that goes. */
const waitsWhole = new WeakSet<THREE.BufferAttribute>();

/** Marks the vertices `first..last` of `attribute` as the only ones to send to the graphics card again, or all of it. */
function changed(attribute: THREE.BufferAttribute, first: number, last: number, whole: boolean) {
  if (whole && !waitsWhole.has(attribute)) {
    waitsWhole.add(attribute);
    attribute.onUpload(() => void waitsWhole.delete(attribute)); // called after each sending (WebGLAttributes)
  }
  if (waitsWhole.has(attribute)) attribute.clearUpdateRanges();
  else attribute.addUpdateRange(first * attribute.itemSize, (last - first + 1) * attribute.itemSize);
  attribute.needsUpdate = true;
}

/** The bounds three.js culls and picks by, from the vertices as they are now. */
function bound(geometry: THREE.BufferGeometry) {
  geometry.computeBoundingSphere();
  if (geometry.boundingBox) geometry.computeBoundingBox();
}

/** Writes `t`'s heights and the light they give to patch (`px`, `pz`) of `mesh` over samples `c0..c1`, `r0..r1`. How
 *  many samples it wrote. */
function writePatch(mesh: THREE.Mesh, t: MapTerrain, px: number, pz: number, [c0, c1, r0, r1]: [number, number, number, number]): number {
  const position = mesh.geometry.getAttribute("position") as THREE.BufferAttribute, normal = mesh.geometry.getAttribute("normal") as THREE.BufferAttribute | undefined;
  const row = PATCH + 1, last = t.side - 1;
  const h = (x: number, z: number) => t.heights[Math.min(Math.max(z, 0), last) * t.side + Math.min(Math.max(x, 0), last)]!;
  const rA = Math.max(r0, pz * PATCH), rB = Math.min(r1, pz * PATCH + PATCH), cA = Math.max(c0, px * PATCH), cB = Math.min(c1, px * PATCH + PATCH);
  if (rB < rA || cB < cA) return 0;
  for (let r = rA; r <= rB; r++)
    for (let c = cA; c <= cB; c++) {
      const k = (r - pz * PATCH) * row + (c - px * PATCH);
      position.setY(k, h(c, r));
      if (!normal) continue;
      // As place.ts fieldNormals: the cross of the two slopes.
      const nx = h(c - 1, r) - h(c + 1, r), ny = 2 * CELL, nz = h(c, r + 1) - h(c, r - 1), length = Math.hypot(nx, ny, nz);
      normal.setXYZ(k, nx / length, ny / length, nz / length);
    }
  // From the box's first sample in this patch to its last: the rows between are sent whole.
  const first = (rA - pz * PATCH) * row + (cA - px * PATCH), end = (rB - pz * PATCH) * row + (cB - px * PATCH);
  const whole = first === 0 && end === position.count - 1;
  changed(position, first, end, whole);
  if (normal) changed(normal, first, end, whole);
  bound(mesh.geometry);
  return (rB - rA + 1) * (cB - cA + 1);
}

/** Draws `map`'s ground again over `box` (null: all of it), and its slots. How many patches and samples it wrote. */
export function redrawGround(map: ClientMap, box: Box | null): { patches: number; samples: number } {
  const t = map.terrain, wrote = { patches: 0, samples: 0 }, began = performance.now();
  if (!t) return wrote;
  const patches = Math.floor(t.extent / (PATCH * CELL)), meshes = meshesOf(map);
  const span: [number, number, number, number] = box ? [box.x - 1, box.x + box.w, box.z - 1, box.z + box.h] : [0, t.side - 1, 0, t.side - 1];
  meshes.forEach((mesh, i) => {
    const px = i % patches, pz = Math.floor(i / patches);
    if (span[1] < px * PATCH || span[0] > px * PATCH + PATCH || span[3] < pz * PATCH || span[2] > pz * PATCH + PATCH) return;
    const samples = writePatch(mesh, t, px, pz, span);
    if (samples) (wrote.patches++, (wrote.samples += samples));
  });
  const slots = (meshes[0]?.material as THREE.ShaderMaterial | undefined)?.uniforms?.slots?.value as THREE.DataTexture | undefined;
  if (slots) slots.needsUpdate = true;
  if (map.timed) map.timed.terrain = performance.now() - began;
  return wrote;
}

/** A field's ground as a 3D view draws it: its arrays, which the tools change in place, the ground's height at the
 *  game's x and z, and what draws it again over a box of samples (null: all). */
export interface GroundView {
  terrain: Pick<MapTerrain, "side" | "heights" | "materials">;
  floor: (x: number, z: number) => number | null;
  redraw: (box: Box | null) => void;
  /** The ground blended as the game blends it, where the client has coverage for the field: the coverage brush
   *  paints its pictures. */
  cover?: CoverGround | null;
  /** What stands on the map, seen from above, where the page knows it (the 3D map page): a foliage rule keeps clear
   *  of it. */
  obstacles?: () => Footprint[];
}

/** The map tab's ground. */
export const clientGround = (map: ClientMap): GroundView | null =>
  map.terrain && { terrain: map.terrain, floor: (x, z) => map.floor(x, z, Infinity), redraw: (box) => void redrawGround(map, box), cover: map.cover, obstacles: () => map.footprints() };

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
  const a = Math.max(0, r0) * t.side + Math.max(0, c0), b = Math.min(last, r1) * t.side + Math.min(last, c1);
  if (b >= a) {
    changed(position, a, b, !box);
    if (normal) changed(normal, a, b, !box);
  }
  bound(m.geometry);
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

/** The samples in which `to` is not what `now` holds: the box around them, and whether a slot is among them. null:
 *  none. The picture is always drawn from `now`'s arrays, so only this box has to be drawn again. */
export function changedBox(now: GroundView["terrain"], to: Pick<MapTerrain, "heights" | "materials">): (Box & { slots: boolean }) | null {
  const side = now.side, a = now.heights, b = to.heights, m = now.materials, n = to.materials;
  let x0 = side, x1 = -1, z0 = -1, z1 = -1, slots = false;
  for (let r = 0, i = 0; r < side; r++) {
    for (let c = 0; c < side; c++, i++) {
      const slot = m[i] !== n[i];
      // A height that is not a number (never one the game reads) differs from itself: it is drawn again, which is no harm.
      if (!slot && a[i] === b[i]) continue;
      if (slot) slots = true;
      if (z0 < 0) z0 = r;
      z1 = r;
      if (c < x0) x0 = c;
      if (c > x1) x1 = c;
    }
  }
  return z0 < 0 ? null : { x: x0, z: z0, w: x1 - x0 + 1, h: z1 - z0 + 1, slots };
}

/** Puts `edited`'s heights and slots in `view`'s own arrays, where its floor and its drawing read them, and draws again
 *  the part of the ground they change (after a stroke the program's answer is what the stroke already drew: nothing).
 *  False when it is not the same field. */
export function takeGround(view: GroundView, edited: MapTerrain): boolean {
  const t = view.terrain;
  if (t.side !== edited.side || t.heights.length !== edited.heights.length || t.materials.length !== edited.materials.length) return false;
  const box = changedBox(t, edited);
  if (!box) return true;
  t.heights.set(edited.heights);
  t.materials.set(edited.materials);
  view.redraw(box);
  if (box.slots) view.cover?.regrid();
  return true;
}
