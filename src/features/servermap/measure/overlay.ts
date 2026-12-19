// The measured path drawn over the map: a line through its points, a dot at each, and the piece to the pointer. Seen
// through hills, as large from near and far, and nothing of the map's. Three's z is the game's -z.
import * as THREE from "three";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import type { Point } from "./measure.ts";

/** No kind of row on the map has this colour (drawShapes' COLOURS), nor what is selected. */
const COLOUR = "#3df2ff";
/** Drawn after the map's shapes (3 and up) and the walls' lines (20 and up). */
const ORDER = 30;
/** In pixels. */
const WIDTH = 3, DOT = 12;
/** How strong the piece to the pointer is: it is not part of the path yet. */
const PREVIEW = 0.55;

export interface MeasureOverlay {
  group: THREE.Group;
  /** The path, and where the pointer is on the ground (null: nowhere). */
  set: (path: readonly Point[], pointer: Point | null) => void;
  dispose: () => void;
}

/** A round dot with a dark edge, readable on any ground.
 *  shortcut: a copy of drawShapes' own dot, which that file keeps to itself; export it there and use it here. */
function dotTexture(): THREE.Texture {
  const canvas = document.createElement("canvas"), c = canvas.getContext("2d");
  canvas.width = canvas.height = 64;
  for (const [radius, colour] of [[31, "#101014"], [23, "#ffffff"]] as const) {
    if (!c) break; // no 2D canvas: square dots
    c.fillStyle = colour;
    c.beginPath();
    c.arc(32, 32, radius, 0, 2 * Math.PI);
    c.fill();
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

const places = (points: readonly Point[]) => points.flatMap((p) => [p.x, p.y, -p.z]);

export function measureOverlay(): MeasureOverlay {
  const group = new THREE.Group(), texture = dotTexture();
  const line = (opacity: number) => new LineSegments2(new LineSegmentsGeometry(), new LineMaterial({ color: COLOUR, linewidth: WIDTH, depthTest: false, transparent: true, opacity }));
  const path = line(1), preview = line(PREVIEW);
  const dots = new THREE.Points(new THREE.BufferGeometry(), new THREE.PointsMaterial({ color: COLOUR, size: DOT, sizeAttenuation: false, map: texture, alphaTest: 0.5, depthTest: false, transparent: true, fog: false }));
  [path, preview, dots].forEach((o, i) => {
    o.renderOrder = ORDER + i;
    o.frustumCulled = false; // a path can be all over the map
    o.visible = false;
    group.add(o);
  });
  /** `ends`: two points for each piece. Only the shape is made anew: a new material would be a new shader at each move
   *  of the pointer. */
  const lay = (on: LineSegments2, ends: readonly Point[]) => {
    on.visible = ends.length > 0;
    if (!on.visible) return;
    on.geometry.dispose();
    on.geometry = new LineSegmentsGeometry().setPositions(places(ends));
  };
  return {
    group,
    set: (points, pointer) => {
      const last = points[points.length - 1], marks = pointer ? [...points, pointer] : points;
      lay(path, points.slice(1).flatMap((to, i) => [points[i]!, to]));
      lay(preview, last && pointer ? [last, pointer] : []);
      dots.visible = marks.length > 0;
      dots.geometry.dispose();
      dots.geometry = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(places(marks), 3));
    },
    dispose: () => {
      group.removeFromParent();
      for (const o of [path, preview, dots]) (o.geometry.dispose(), o.material.dispose());
      texture.dispose();
    },
  };
}
