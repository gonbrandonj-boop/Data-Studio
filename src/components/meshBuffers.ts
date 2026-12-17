// The buffers of a mesh that is drawn in pose after pose. Pure three.js: no React, no window.

import { BufferAttribute, DynamicDrawUsage, type BufferGeometry } from "three";

/** Gives `geometry` these numbers. The attribute stays and takes the new array: three.js frees only the buffers of the
 *  attributes a geometry has when it is disposed, so one put in another's place would leave that one's buffer behind. */
export function put(geometry: BufferGeometry, name: "position" | "normal" | "uv" | "index", array: Float32Array | Uint32Array, size: number) {
  const held = name === "index" ? geometry.index : (geometry.getAttribute(name) as BufferAttribute | undefined);
  if (held?.array.length === array.length) {
    held.array = array;
    held.needsUpdate = true;
    return;
  }
  if (held) geometry.dispose(); // a buffer never grows; the next picture makes them anew
  const made = new BufferAttribute(array, size).setUsage(DynamicDrawUsage);
  if (name === "index") geometry.setIndex(made);
  else geometry.setAttribute(name, made);
}
