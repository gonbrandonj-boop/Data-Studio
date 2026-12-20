// The ghost of a placement: what a click on the ground or a drop would place, drawn see-through where it would
// stand, before anything is written. A model is its own parts; an effect, a sound or a file the client lacks is a
// marker. The ghost is the studio's own picture only (three.js): it is in no file, no edit and no list.

import * as THREE from "three";
import { placed } from "../clientModels.ts";
import type { Spot } from "./library";

/** How much of the ghost shows: the ground and what stands there stay readable through it. */
export const GHOST_OPACITY = 0.55;
/** The ghost's tint: the studio's gold, so it is not taken for a placed thing. */
export const GHOST_TINT = 0xffd27a;
/** A marker's height and radius, in the map's units, for what has no model to show. */
export const MARKER_HEIGHT = 6, MARKER_RADIUS = 1.5;

/** three.js's matrix of a new placement at `at`: facing +z and standing up, as `placedAt` writes it (library.ts). */
export const ghostMatrix = (at: Spot): number[] | null => placed({ position: at, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } });

/** `material` as the ghost draws it: see-through, tinted, and not hiding what is behind it. A copy: the one given is
 *  left as it is. */
export function ghostly<M extends THREE.Material>(material: M): M {
  const m = material.clone();
  m.transparent = true;
  m.opacity = GHOST_OPACITY;
  m.depthWrite = false;
  const colour = (m as unknown as { color?: THREE.Color }).color;
  if (colour) colour.set(GHOST_TINT);
  return m;
}

/** The marker of what has no model: a pin standing on the spot, its point down. */
export function marker(own: <T extends { dispose: () => void }>(x: T) => T): THREE.Object3D {
  const cone = own(new THREE.ConeGeometry(MARKER_RADIUS, MARKER_HEIGHT, 12));
  cone.rotateX(Math.PI).translate(0, MARKER_HEIGHT / 2, 0);
  return new THREE.Mesh(cone, own(new THREE.MeshBasicMaterial({ color: GHOST_TINT, transparent: true, opacity: GHOST_OPACITY, depthWrite: false })));
}

/** Puts `ghost` at `at` and shows it; hides it where there is no ground (`at` null). True when it is shown. */
export function standAt(ghost: THREE.Object3D, at: Spot | null): boolean {
  const m = at && ghostMatrix(at);
  ghost.visible = !!m;
  if (!m) return false;
  ghost.matrixAutoUpdate = false;
  ghost.matrix.fromArray(m);
  ghost.matrixWorldNeedsUpdate = true;
  return true;
}
