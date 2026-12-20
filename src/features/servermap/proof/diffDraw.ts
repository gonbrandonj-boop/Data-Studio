// What changed between two versions, drawn on the map: a dot where each row stands now (or stood, for one gone) in the
// colour of how it changed, and a line from where a moved row stood; a placed model is drawn itself too, see-through
// and in that colour (diffModels.ts). Three's z is the game's -z.
import * as THREE from "three";
import type { Floor } from "../shapes.ts";
import { drawn, heightOf, type Drawn } from "../walls/overlay.ts";
import type { Stand } from "./diffModels.ts";
import type { How, Moved } from "./proofApi.ts";

export const HOW_COLOURS: Record<How, string> = { moved: "#4aa3ff", appeared: "#4fdc7a", gone: "#ff5a4a", changed: "#ffc94a" };
export const HOW_WORDS: Record<How, string> = { moved: "moved", appeared: "appeared", gone: "went away", changed: "changed" };
/** How far over the ground the marks float. */
const LIFT = 2;
const ORDER = 24;

/** Where the item is shown: where it stands now, else where it stood. */
export const whereOf = (m: Moved): [number, number] | null => m.to ?? m.from;

export function drawDiff(items: readonly Moved[], map: Floor, ground: number): Drawn {
  const out = drawn();
  const at = ([x, z]: [number, number]) => new THREE.Vector3(x, heightOf(map, x, z, ground) + LIFT, -z);
  for (const how of Object.keys(HOW_COLOURS) as How[]) {
    const mine = items.filter((m) => m.how === how), points = mine.flatMap((m) => (whereOf(m) ? [at(whereOf(m)!)] : []));
    if (!points.length) continue;
    const dots = new THREE.Points(new THREE.BufferGeometry().setFromPoints(points), new THREE.PointsMaterial({ color: HOW_COLOURS[how], size: 10, sizeAttenuation: false, depthTest: false }));
    dots.renderOrder = ORDER + 1;
    out.group.add(dots);
    const trails = mine.flatMap((m) => (how === "moved" && m.from && m.to ? [at(m.from), at(m.to)] : []));
    if (trails.length) {
      const lines = new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(trails), new THREE.LineBasicMaterial({ color: HOW_COLOURS[how], depthTest: false, transparent: true, opacity: 0.85 }));
      lines.renderOrder = ORDER;
      out.group.add(lines);
    }
  }
  // The shared dispose knows meshes, lines and sprites, not points.
  const dispose = () => {
    out.group.traverse((o) => o instanceof THREE.Points && (o.geometry.dispose(), (o.material as THREE.Material).dispose()));
    out.dispose();
  };
  return { group: out.group, dispose };
}

/** How much of a changed model's colour shows over the picture. */
export const MODEL_OPACITY = 0.6;

/** The changed models themselves: every mesh of each file, once per row and per way of changing, in that way's colour.
 *  They stand in the picture as the placed models do (the ground and what is in front hide them; the dots are what is
 *  seen through everything), drawn a hair nearer so the colour lies on a model that still stands there. The shapes
 *  are the caller's (useModelShapes.ts) and are not freed here. */
export function drawModels(stands: ReadonlyMap<string, readonly Stand[]>, shapes: ReadonlyMap<string, readonly THREE.BufferGeometry[] | null>): Drawn {
  const group = new THREE.Group(), meshes: THREE.InstancedMesh[] = [];
  const materials = new Map<How, THREE.MeshBasicMaterial>();
  const materialOf = (how: How) => {
    let m = materials.get(how);
    if (!m) materials.set(how, (m = new THREE.MeshBasicMaterial({ color: HOW_COLOURS[how], transparent: true, opacity: MODEL_OPACITY, depthWrite: false, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 })));
    return m;
  };
  for (const [file, rows] of stands) {
    const parts = shapes.get(file);
    if (!parts?.length) continue;
    for (const how of Object.keys(HOW_COLOURS) as How[]) {
      const mine = rows.filter((r) => r.how === how);
      if (!mine.length) continue;
      for (const geometry of parts) {
        const mesh = new THREE.InstancedMesh(geometry, materialOf(how), mine.length);
        mine.forEach((r, i) => mesh.instanceMatrix.array.set(r.matrix, i * 16));
        mesh.instanceMatrix.needsUpdate = true;
        mesh.frustumCulled = false;
        mesh.renderOrder = ORDER - 1;
        (meshes.push(mesh), group.add(mesh));
      }
    }
  }
  return { group, dispose: () => (group.removeFromParent(), meshes.forEach((m) => m.dispose()), materials.forEach((m) => m.dispose())) };
}
