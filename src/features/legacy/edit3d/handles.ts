// What the 3D views of the model editor are drawn with in common: the colours of a view, and the shapes of the
// handles that move, turn and scale (gizmo.ts has their numbers).

import * as THREE from "three";
import type { Handle, Tool } from "./gizmo.ts";

/** The colours of the X, Y and Z handles. */
export const COLOURS = [0xe5534b, 0x57ab5a, 0x539bf5];
export const SELECTED = 0xffb020;
/** A handle under the pointer. */
export const HOT = 0xfff2c4;
/** How thick a handle's line is, and how long its end, of its length. */
const SHAFT = 0.014;
const TIP = 0.2;
export const FOV = 40;
/** How long a handle is drawn, in pixels. */
export const HANDLE_PIXELS = 84;
export const BACKDROP = { dark: { clear: 0x0e0f12, grid: 0x3a3f4a, fine: 0x22252b, solid: 0x8d949f, wire: 0x1b1d22, dot: 0x1b1d22 }, light: { clear: 0xe7eaee, grid: 0x8a929c, fine: 0xc5cad1, solid: 0xb8bec7, wire: 0x2b3038, dot: 0x2b3038 } };
export const lookNow = (): keyof typeof BACKDROP => (document.documentElement.classList.contains("light") ? "light" : "dark");

export interface HandleShape { handle: Handle; geometry: THREE.BufferGeometry; color: number }

/** The shapes of `tool`'s handles, one unit long, about the origin along the three axes; none for Select. Whoever
 *  takes them disposes of them. */
export function handleShapes(tool: Tool): HandleShape[] {
  if (tool === "select") return [];
  const out: HandleShape[] = [];
  // A shape made along Y, laid along axis k.
  const along = (g: THREE.BufferGeometry, k: 0 | 1 | 2) => (k === 0 ? g.rotateZ(-Math.PI / 2) : k === 2 ? g.rotateX(Math.PI / 2) : g);
  for (const k of [0, 1, 2] as const) {
    const color = COLOURS[k]!;
    if (tool === "turn") {
      // A ring in the plane across axis k (a torus is made across Z).
      const g = new THREE.TorusGeometry(1, SHAFT, 6, 72);
      out.push({ handle: k, geometry: k === 0 ? g.rotateY(Math.PI / 2) : k === 1 ? g.rotateX(Math.PI / 2) : g, color });
      continue;
    }
    out.push({ handle: k, geometry: along(new THREE.CylinderGeometry(SHAFT, SHAFT, 1 - TIP, 8).translate(0, (1 - TIP) / 2, 0), k), color });
    const end = tool === "scale" ? new THREE.BoxGeometry(TIP * 0.7, TIP * 0.7, TIP * 0.7) : new THREE.ConeGeometry(TIP * 0.36, TIP, 14);
    out.push({ handle: k, geometry: along(end.translate(0, 1 - TIP / 2, 0), k), color });
  }
  if (tool === "scale") out.push({ handle: "all", geometry: new THREE.BoxGeometry(TIP * 0.9, TIP * 0.9, TIP * 0.9), color: SELECTED });
  return out;
}

/** A handle's shape as something to draw: over everything else, whichever way it is seen. */
export function handleMesh(shape: HandleShape): THREE.Mesh<THREE.BufferGeometry, THREE.MeshBasicMaterial> {
  const o = new THREE.Mesh(shape.geometry, new THREE.MeshBasicMaterial({ color: shape.color, depthTest: false, transparent: true, side: THREE.DoubleSide }));
  o.renderOrder = 10;
  o.frustumCulled = false;
  return o;
}
