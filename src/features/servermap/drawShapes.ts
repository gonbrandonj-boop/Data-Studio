// The shapes of a server map (shapes.ts) as three.js objects: a few for each kind, however many rows it has. They stand in
// the map's scene, so z is negated here.

import * as THREE from "three";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import { CELL } from "./place.ts";
import { blockSize, cornersOf, FENCE, MARK, markAt, standsAt, topOf, type Box, type Floor, type Kind, type Layer, type Shape } from "./shapes.ts";

export const COLOURS: Record<Kind, string> = {
  monster_areas: "#62e68c", npcs: "#ff9ee0", portals: "#6fb1ff", respawn_areas: "#ff9a3d", ladders: "#f4ecd2", named_areas: "#c3a2ff",
};
const SELECTED = "#ffc53d";
const ORDER = 3;
/** The most pieces one side of a fence is made of. */
const PIECES = 256;
/** A fence leaves out a place where the ground is this close to a straight line. */
const FLAT = 0.12;
/** The size of a monster's dot, in steps. */
const MONSTER = 1.4;
/** The lower line lies this high over the ground, so that the ground does not swallow it. */
const LIFT = 0.25;

type Point = [number, number, number];

/** The size of a pixel one step from the camera, on a canvas this high. */
export const pixelOf = (camera: THREE.PerspectiveCamera, high: number) => (2 * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) / high;
/** The size of a pixel of an orthographic picture this high: the same at every distance. */
export const flatPixelOf = (camera: THREE.OrthographicCamera, high: number) => (camera.top - camera.bottom) / high;

/** One side of a fence: the ground under it, with only the places where it bends. */
function along(map: Floor, from: readonly [number, number], to: readonly [number, number], y: number): Point[] {
  const length = Math.hypot(to[0] - from[0], to[1] - from[1]), n = Math.max(1, Math.min(PIECES, Math.ceil(length / CELL)));
  let last = y;
  const all = Array.from({ length: n + 1 }, (_, i): Point => {
    const x = from[0] + ((to[0] - from[0]) * i) / n, z = from[1] + ((to[1] - from[1]) * i) / n;
    return [x, (last = map.floor(x, z, Infinity) ?? last), z];
  });
  const kept = [all[0]!];
  for (let a = 0, b = 2; b <= n; b++) {
    const straight = (i: number) => all[a]![1] + ((all[b]![1] - all[a]![1]) * (i - a)) / (b - a);
    let bends = false;
    for (let i = a + 1; i < b && !bends; i++) bends = Math.abs(all[i]![1] - straight(i)) > FLAT;
    if (!bends) continue;
    kept.push(all[b - 1]!);
    a = b - 1;
  }
  return [...kept, all[n]!];
}

/** The walls (triangles) and lines (pairs of points) of these boxes. */
function outline(boxes: Box[], map: Floor) {
  const walls: number[] = [], lines: number[] = [];
  const line = (a: Point, b: Point, up: number) => lines.push(a[0], a[1] + up, -a[2], b[0], b[1] + up, -b[2]);
  for (const b of boxes) {
    const corners = [[b.x0, b.z0], [b.x1, b.z0], [b.x1, b.z1], [b.x0, b.z1]] as const, high = map.field ? FENCE : topOf(b) - b.y0;
    corners.forEach((from, i) => {
      const to = corners[(i + 1) % 4]!;
      const foot: Point[] = map.field ? along(map, from, to, b.y0) : [[from[0], b.y0, from[1]], [to[0], b.y0, to[1]]];
      for (let k = 1; k < foot.length; k++) {
        const p = foot[k - 1]!, q = foot[k]!, [px, py, pz, qx, qy, qz] = [p[0], p[1], -p[2], q[0], q[1], -q[2]];
        walls.push(px, py, pz, qx, qy, qz, qx, qy + high, qz, px, py, pz, qx, qy + high, qz, px, py + high, pz);
        line(p, q, LIFT);
        line(p, q, high);
      }
      if (!map.field) lines.push(from[0], b.y0, -from[1], from[0], b.y0 + high, -from[1]);
    });
  }
  return { walls, lines };
}

/** A round dot with a dark edge, readable on any ground. */
let dot: THREE.Texture | null = null;
function dotTexture() {
  if (dot) return dot;
  const canvas = document.createElement("canvas"), c = canvas.getContext("2d")!;
  canvas.width = canvas.height = 64;
  for (const [radius, colour] of [[31, "#101014"], [23, "#ffffff"]] as const) {
    c.fillStyle = colour;
    c.beginPath();
    c.arc(32, 32, radius, 0, 2 * Math.PI);
    c.fill();
  }
  dot = new THREE.CanvasTexture(canvas);
  dot.colorSpace = THREE.SRGBColorSpace;
  return dot;
}

/** Everything made here, to be taken out and freed together. */
class Drawn {
  group = new THREE.Group();

  private put(object: THREE.Object3D, order: number) {
    object.renderOrder = order;
    object.frustumCulled = false; // each is all over the map
    this.group.add(object);
  }
  boxes(boxes: Box[], map: Floor, colour: string, width: number, opacity: number, order = ORDER) {
    if (boxes.length === 0) return;
    const { walls, lines } = outline(boxes, map);
    const shape = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(walls, 3));
    this.put(new THREE.Mesh(shape, new THREE.MeshBasicMaterial({ color: colour, transparent: true, opacity, depthWrite: false, side: THREE.DoubleSide })), order);
    this.put(new LineSegments2(new LineSegmentsGeometry().setPositions(lines), new LineMaterial({ color: colour, linewidth: width, fog: true })), order);
  }
  /** `pixels`: as large from near and far; otherwise `size` is in steps. */
  dots(points: Point[], colour: string, size: number, pixels: boolean, through = false): THREE.Points | null {
    if (points.length === 0) return null;
    const shape = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(points.flatMap(([x, y, z]) => [x, y, -z]), 3));
    const dots = new THREE.Points(shape, new THREE.PointsMaterial({ color: colour, size, sizeAttenuation: !pixels, map: dotTexture(), alphaTest: 0.5, depthTest: !through, transparent: through }));
    this.put(dots, through ? ORDER + 2 : ORDER);
    return dots;
  }
  /** A guard's way over the ground, seen through everything. */
  path(points: Point[], map: Floor, colour: string) {
    if (points.length < 2) return;
    const lines: number[] = [], on = points.map((p) => standsAt(map, p, true)), up = ([x, y, z]: Point) => [x, y + LIFT, -z];
    for (let i = 1; i < on.length; i++) {
      const from = on[i - 1]!, to = on[i]!, way = map.field ? along(map, [from[0], from[2]], [to[0], to[2]], from[1]) : [from, to];
      for (let k = 1; k < way.length; k++) lines.push(...up(way[k - 1]!), ...up(way[k]!));
    }
    this.put(new LineSegments2(new LineSegmentsGeometry().setPositions(lines), new LineMaterial({ color: colour, linewidth: 4, fog: true, depthTest: false, transparent: true })), ORDER + 1);
    this.dots(points.map((p) => markAt(map, p, true, LIFT)), colour, 12, true, true);
  }
  /** The blocks an area is resized by, seen through everything. */
  corners(box: Box, map: Floor) {
    const shape = new THREE.BoxGeometry(), white = new THREE.MeshBasicMaterial({ depthTest: false, transparent: true, fog: false }), view = new THREE.Vector4();
    for (const [x, y, z] of cornersOf(map, box)) {
      const block = new THREE.Mesh(shape, white);
      block.position.set(x, y, -z);
      block.onBeforeRender = (renderer, _scene, camera) => {
        const high = renderer.getViewport(view).w; // the height of the view being drawn, not of the canvas
        // In an orthographic view a block is as many pixels at every distance: one step away, a pixel of that size.
        if (camera instanceof THREE.OrthographicCamera) block.scale.setScalar(blockSize(box, 1, flatPixelOf(camera, high)));
        else if (camera instanceof THREE.PerspectiveCamera) block.scale.setScalar(blockSize(box, camera.position.distanceTo(block.position), pixelOf(camera, high)));
        else return;
        block.updateMatrixWorld();
      };
      this.put(block, ORDER + 3);
    }
  }
  /** Thin lines from each mark down to where it stands. */
  poles(points: Point[], colour: string) {
    if (points.length === 0) return;
    const shape = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(points.flatMap(([x, y, z]) => [x, y, -z, x, y - MARK, -z]), 3));
    this.put(new THREE.LineSegments(shape, new THREE.LineBasicMaterial({ color: colour })), ORDER);
  }
  dispose() {
    this.group.removeFromParent();
    this.group.traverse((o) => {
      if (!(o instanceof THREE.Mesh || o instanceof THREE.Points || o instanceof THREE.LineSegments)) return;
      (o.geometry as THREE.BufferGeometry).dispose();
      (o.material as THREE.Material).dispose();
    });
  }
}

/** Every kind that is switched on. `fill`: how strong the walls of the areas are. */
export function drawLayers(layers: Layer[], map: Floor, fill: number): Drawn {
  const drawn = new Drawn();
  for (const { list, on, shapes } of layers) {
    if (!on) continue;
    drawn.boxes(shapes.flatMap((s) => s.boxes), map, COLOURS[list], 2, fill);
    const marks = shapes.flatMap((s) => (s.at ? [markAt(map, s.at, s.guard)] : []));
    drawn.dots(marks, COLOURS[list], 11, true);
    drawn.poles(marks, COLOURS[list]);
  }
  return drawn;
}

/** `free`: it can be moved, so an area has its blocks. */
export function drawSelected(shape: Shape, map: Floor, free: boolean): Drawn {
  const drawn = new Drawn();
  drawn.boxes(shape.boxes, map, SELECTED, 4, 0.22, ORDER + 1);
  if (free && shape.boxes[0]) drawn.corners(shape.boxes[0], map);
  drawn.path(shape.path, map, SELECTED);
  if (shape.at) drawn.dots([markAt(map, shape.at, shape.guard)], SELECTED, 18, true, true);
  return drawn;
}

/** A dot for each monster, at the places it stands. */
export function drawMonsters(places: Point[]): Drawn {
  const drawn = new Drawn();
  drawn.dots(places.map(([x, y, z]) => [x, y + MONSTER / 2, z]), COLOURS.monster_areas, MONSTER, false);
  return drawn;
}
