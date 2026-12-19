// The ground grid of the 3D map: grid.ts's lines in the stage's scene while it is switched on. They are laid once for
// a map and taken out and freed when the grid is switched off, the map changes or the page is left; a picture only
// sets how strong the fine lines are.

import { useEffect, type RefObject } from "react";
import * as THREE from "three";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import type { StageHandle } from "../MapStage";
import type { ClientMap } from "../legacyGround";
import { flatPixelOf, pixelOf } from "../drawShapes";
import { CELL } from "../place";
import { fineStrength, gridLines } from "./grid.ts";

/** White reads on grass, sand and a dungeon's dark; a ruling. How strong each kind of line is, and the heavy one's
 *  width in pixels (a fine one is one pixel). */
const COLOUR = 0xffffff, FINE = 0.3, HEAVY = 0.6, HEAVY_WIDTH = 2;
/** After the ground, before the map's shapes (drawShapes.ts draws from 3 on): those are drawn over the grid. */
const ORDER = 2;
/** The least distance the fine lines are counted to be from a camera, in steps: it can stand among them. */
const NEAREST = 1;

/** The grid of `map` as three.js objects, for a scene: `dispose` takes it out and frees it. `size`: the side of a map
 *  without ground, in steps. */
export function drawGrid(map: Pick<ClientMap, "field" | "terrain" | "extent" | "floor">, size: number): { group: THREE.Group; dispose: () => void } {
  // The steps between two samples, from the ground itself; a dungeon has none, and its lines are as far apart as a field's.
  const cell = map.terrain ? map.terrain.extent / (map.terrain.side - 1) : CELL;
  const { spacing, fine, heavy } = gridLines({ size: map.field ? map.extent : size, cell, floor: map.field ? (x, z) => map.floor(x, z, Infinity) : null });
  const group = new THREE.Group(), free: { dispose: () => void }[] = [];
  // On a field a hill hides the lines behind it; a dungeon's flat grid is seen through everything, as its walls' sheet is.
  const look = { color: COLOUR, transparent: true, depthWrite: false, depthTest: map.field };
  const put = (lines: THREE.Object3D, geometry: THREE.BufferGeometry, material: THREE.Material) => {
    lines.renderOrder = ORDER;
    lines.frustumCulled = false; // it is all over the map
    group.add(lines);
    free.push(geometry, material);
  };
  if (heavy.length) {
    const geometry = new LineSegmentsGeometry().setPositions(heavy), material = new LineMaterial({ ...look, opacity: HEAVY, linewidth: HEAVY_WIDTH, fog: true });
    put(new LineSegments2(geometry, material), geometry, material);
  }
  if (fine.length) {
    const geometry = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(fine, 3)), material = new THREE.LineBasicMaterial({ ...look, opacity: FINE });
    const lines = new THREE.LineSegments(geometry, material), view = new THREE.Vector4();
    geometry.computeBoundingBox();
    const box = geometry.boundingBox!;
    // Each view of a picture has its own camera: the fine lines fade where they would be too near each other in it.
    lines.onBeforeRender = (renderer, _scene, camera) => {
      const high = renderer.getViewport(view).w; // the height of the view being drawn, not of the canvas
      // The size of a pixel on the lines: the same all over an orthographic picture, and in a perspective one the
      // largest where they are nearest.
      const pixel = camera instanceof THREE.OrthographicCamera ? flatPixelOf(camera, high)
        : camera instanceof THREE.PerspectiveCamera ? pixelOf(camera, high) * Math.max(NEAREST, box.distanceToPoint(camera.position))
        : NaN;
      material.opacity = FINE * fineStrength(spacing / pixel);
    };
    put(lines, geometry, material);
  }
  return { group, dispose: () => (group.removeFromParent(), free.forEach((f) => f.dispose())) };
}

/** Shows the ground grid on the map while `on`. `size`: the map's side as the page knows it, in steps: a map without
 *  ground (a dungeon) has no other, and gets a flat grid of that size at grid.ts's `FLAT_LEVEL`.
 *  shortcut: the lines are laid when the grid is switched on or the map changes, so ground that a terrain tool moves
 *  under them leaves them where they were until the grid is switched off and on; give this a count of the strokes to
 *  lay them by when that disturbs. */
export function useGrid(handle: RefObject<StageHandle | null>, map: ClientMap | null, on: boolean, size: number): void {
  useEffect(() => {
    const stage = handle.current;
    if (!on || !stage || !map) return;
    const grid = drawGrid(map, size);
    stage.scene.add(grid.group);
    stage.draw();
    return () => {
      grid.dispose();
      stage.draw();
    };
  }, [handle, map, on, size]);
}
