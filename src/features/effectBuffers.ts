// The buffers an emitter of EffectPlay.tsx draws from, kept from picture to picture. Pure three.js: no React, no window.

import { BufferAttribute, BufferGeometry, DynamicDrawUsage } from "three";
import type { Shape } from "./effectMath.ts";

function put(attribute: BufferAttribute, values: number[]) {
  attribute.array.set(values);
  attribute.clearUpdateRanges();
  attribute.addUpdateRange(0, values.length);
  attribute.needsUpdate = true;
}

/** `shape` in `geometry`, turned to three.js's space (z the other way round), or in a larger one that takes its place. */
export function fill(geometry: BufferGeometry, shape: Shape): BufferGeometry {
  const [corners, places] = [shape.positions.length / 3, shape.indices.length];
  let into = geometry;
  if (corners > (geometry.getAttribute("position")?.count ?? 0) || places > (geometry.index?.count ?? 0)) {
    geometry.dispose();
    into = new BufferGeometry();
    // Twice what is asked for: a growing effect does not ask again at every picture.
    const held = (array: Float32Array | Uint8Array | Uint32Array, size: number, bytes = false) => new BufferAttribute(array, size, bytes).setUsage(DynamicDrawUsage);
    into.setAttribute("position", held(new Float32Array(corners * 6), 3));
    into.setAttribute("uv", held(new Float32Array(corners * 4), 2));
    into.setAttribute("color", held(new Uint8Array(corners * 8), 4, true));
    into.setIndex(held(new Uint32Array(places * 2), 1));
  }
  put(into.getAttribute("position") as BufferAttribute, shape.positions.map((v, i) => (i % 3 === 2 ? -v : v)));
  put(into.getAttribute("uv") as BufferAttribute, shape.uvs);
  put(into.getAttribute("color") as BufferAttribute, shape.colors);
  put(into.index!, shape.indices);
  into.setDrawRange(0, places);
  return into;
}
