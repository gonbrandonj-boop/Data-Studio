// The shape of a field's ground, patch by patch.

import * as THREE from "three";
import { CELL, PATCH } from "./place";

/** The triangles of every patch, as `heightAt` reads them. */
export function patchIndex(): THREE.BufferAttribute {
  const index = new Uint32Array(PATCH * PATCH * 6), row = PATCH + 1;
  for (let r = 0, k = 0; r < PATCH; r++)
    for (let c = 0; c < PATCH; c++) {
      const a = r * row + c;
      for (const i of [a, a + 1, a + row, a + 1, a + row + 1, a + row]) index[k++] = i;
    }
  return new THREE.BufferAttribute(index, 1);
}

export function patchGeometry(ground: { side: number; heights: Float32Array }, patchX: number, patchZ: number, index: THREE.BufferAttribute): THREE.BufferGeometry {
  const row = PATCH + 1, positions = new Float32Array(row * row * 3);
  for (let r = 0, k = 0; r < row; r++)
    for (let c = 0; c < row; c++) {
      const x = patchX * PATCH + c, z = patchZ * PATCH + r;
      positions[k++] = x * CELL;
      positions[k++] = ground.heights[z * ground.side + x]!;
      positions[k++] = -z * CELL;
    }
  return new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(positions, 3)).setIndex(index);
}
