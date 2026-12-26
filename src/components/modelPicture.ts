// A picture of what a 3D view shows, for an icon: the scene drawn once more off screen, see-through around the model
// and without the view's own helpers, then cut and made square by lib/legacy/iconPicture.ts.
import * as THREE from "three";
import { frameOf, squareOf } from "../lib/legacy/iconPicture";

/** The longer side of the off-screen drawing: several of its pixels make one of the picture's. */
const LONG_SIDE = 1024;

/** Rows bottom up (as a graphics card reads them out) put top down, in place. */
function flipRows(pixels: Float32Array | Uint8Array, width: number, height: number) {
  const row = width * 4;
  const held = pixels.slice(0, row);
  for (let y = 0; y < height >> 1; y++) {
    const top = y * row, bottom = (height - 1 - y) * row;
    held.set(pixels.subarray(top, top + row));
    pixels.copyWithin(top, bottom, bottom + row);
    pixels.set(held, bottom);
  }
}

/** One off-screen drawing read back; `exact` keeps colour as fractions, which a dark model needs. */
function drawn(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, width: number, height: number, exact: boolean, side: number, margin?: number | "framed") {
  const target = new THREE.WebGLRenderTarget(width, height, { type: exact ? THREE.FloatType : THREE.UnsignedByteType });
  const pixels = exact ? new Float32Array(width * height * 4) : new Uint8Array(width * height * 4);
  try {
    renderer.setRenderTarget(target);
    renderer.clear();
    renderer.render(scene, camera);
    renderer.readRenderTargetPixels(target, 0, 0, width, height, pixels);
  } finally {
    renderer.setRenderTarget(null);
    target.dispose();
  }
  flipRows(pixels, width, height);
  if (margin !== "framed") return squareOf(pixels, width, height, exact ? 1 : 255, side, margin);
  // As it is framed: nothing drawn is "nothing" here too, so the other way of reading is tried.
  const framed = frameOf(pixels, width, height, exact ? 1 : 255, side);
  return framed && framed.some((v, i) => i % 4 === 3 && v > 0) ? framed : null;
}

/**
 * What `scene` shows through `camera` as a `side` x `side` picture of plain RGBA bytes, the model cut out and in its
 * middle (`margin` of the side left clear around it; an icon's own when not given); `hidden` (the grid, the axes, a
 * selection's lines) is left out of it. With `"framed"` for the margin nothing is cut or moved: the picture is the
 * view's middle square as the camera frames it (the icon capture). Null when nothing is drawn or the
 * graphics card has let the view go. The view on screen is not changed.
 */
export function viewPicture(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, hidden: THREE.Object3D[], side: number, margin?: number | "framed"): Uint8ClampedArray | null {
  if (renderer.getContext().isContextLost()) return null;
  const size = renderer.getDrawingBufferSize(new THREE.Vector2());
  if (size.x < 1 || size.y < 1) return null;
  const by = Math.min(LONG_SIDE, renderer.capabilities.maxTextureSize) / Math.max(size.x, size.y);
  const [width, height] = [Math.max(1, Math.round(size.x * by)), Math.max(1, Math.round(size.y * by))];
  const shown = hidden.map((o) => o.visible);
  const colour = renderer.getClearColor(new THREE.Color());
  const alpha = renderer.getClearAlpha();
  try {
    hidden.forEach((o) => (o.visible = false));
    renderer.setClearColor(0x000000, 0);
    // Fractions where the card can draw to them; bytes otherwise, and when fractions gave nothing.
    const exact = renderer.extensions.has("EXT_color_buffer_float");
    return (exact ? drawn(renderer, scene, camera, width, height, true, side, margin) : null) ?? drawn(renderer, scene, camera, width, height, false, side, margin);
  } finally {
    hidden.forEach((o, i) => (o.visible = shown[i] ?? true));
    renderer.setClearColor(colour, alpha);
  }
}
