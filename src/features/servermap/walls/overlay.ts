// The walls drawn on the ground: a texel per cell, on a sheet that follows a field's ground (in a dungeon, which the
// server knows no heights of, a flat sheet over everything). Lines for a walk and a line of sight, and circles for the
// chase ranges. Three's z is the game's -z.
import * as THREE from "three";
import { isWall, overlayPixels, wallColour, type Cell } from "./cells.ts";
import type { Floor } from "../shapes.ts";

/** Sheet points along a side at most, so a 2048 map is 257 x 257. */
const SHEET = 256;
/** How far over the ground the sheet and the lines float. */
const LIFT = 0.4;
/** Drawn after the map's own shapes. */
const ORDER = 20;

export interface Drawn { group: THREE.Group; dispose: () => void }
/** The walls' sheet, which a stroke colours cell by cell while it is drawn. */
export interface WallSheet extends Drawn { mark: (cells: readonly number[], wall: boolean) => void }
/** The most labels drawn: one per area and portal of a large map. */
const MOST_LABELS = 800;

export function drawn(): Drawn {
  const group = new THREE.Group();
  return {
    group,
    dispose: () => {
      group.removeFromParent();
      group.traverse((o) => {
        if (o instanceof THREE.Mesh || o instanceof THREE.Line || o instanceof THREE.Sprite) {
          // Every sprite shares three's one geometry.
          if (!(o instanceof THREE.Sprite)) o.geometry.dispose();
          const m = o.material as THREE.Material & { map?: THREE.Texture | null };
          m.map?.dispose();
          m.dispose();
        }
      });
    },
  };
}

/** The ground's height at a game point, or `fallback`. */
export const heightOf = (map: Floor, x: number, z: number, fallback: number) => map.floor(x, z, Infinity) ?? fallback;

/** A sheet over the ground of a map `size` wide, coloured by `pixels`: `cells` x `cells` RGBA texels, row z = 0 first. */
export function drawSheet(size: number, cells: number, pixels: Uint8Array, map: Floor): Drawn & { texture: THREE.DataTexture } {
  const out = drawn(), texture = new THREE.DataTexture(pixels, cells, cells, THREE.RGBAFormat);
  texture.magFilter = texture.minFilter = THREE.NearestFilter;
  texture.generateMipmaps = false;
  texture.needsUpdate = true;
  const n = Math.min(SHEET, size), points = n + 1, positions = new Float32Array(points * points * 3), uvs = new Float32Array(points * points * 2);
  for (let r = 0; r < points; r++)
    for (let c = 0; c < points; c++) {
      const x = (c / n) * size, z = (r / n) * size, i = r * points + c;
      positions.set([x, map.field ? heightOf(map, Math.min(x, size - 0.01), Math.min(z, size - 0.01), 0) + LIFT : 0, -z], i * 3);
      // Texel row z holds cell row z: v goes with the game's z.
      uvs.set([c / n, r / n], i * 2);
    }
  const index: number[] = [];
  for (let r = 0; r < n; r++)
    for (let c = 0; c < n; c++) {
      const a = r * points + c, b = a + 1, d = a + points, e = d + 1;
      index.push(a, d, b, b, d, e);
    }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geometry.setIndex(index);
  const material = new THREE.MeshBasicMaterial({ map: texture, transparent: true, depthWrite: false, depthTest: map.field, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -4 });
  const sheet = new THREE.Mesh(geometry, material);
  sheet.renderOrder = ORDER;
  sheet.frustumCulled = false;
  out.group.add(sheet);
  return { ...out, texture };
}

/** The walls of a map `size` wide over its ground; `players` the players' walls (empty: none). */
export function drawWalls(size: number, monsters: Uint8Array, players: Uint8Array | null, map: Floor): WallSheet {
  const pixels = overlayPixels(size, monsters, players), known = players && players.length ? players : null;
  const { texture, ...out } = drawSheet(size, size, pixels, map);
  const mark = (cells: readonly number[], wall: boolean) => {
    for (const c of cells) {
      if (c < 0 || c >= size * size) continue;
      pixels.set(wallColour(wall, known ? isWall(known, size, c % size, Math.floor(c / size)) : null), c * 4);
    }
    texture.needsUpdate = true;
  };
  return { ...out, mark };
}

/** A line through the middles of `cells`, over the ground. */
function line(cells: readonly Cell[], map: Floor, colour: string, ground: number): THREE.Line {
  const points = cells.map(([x, z]) => new THREE.Vector3(x + 0.5, heightOf(map, x + 0.5, z + 0.5, ground) + LIFT * 3, -(z + 0.5)));
  const material = new THREE.LineBasicMaterial({ color: colour, depthTest: false, transparent: true });
  const l = new THREE.Line(new THREE.BufferGeometry().setFromPoints(points), material);
  l.renderOrder = ORDER + 2;
  return l;
}

/** A walk (gold), the line of sight up to its last open cell (green) and on to the far cell (red when it is cut). */
export function drawReach(from: Cell, to: Cell, last: Cell, walk: readonly Cell[] | null, map: Floor, ground: number): Drawn {
  const out = drawn();
  if (walk && walk.length > 1) out.group.add(line(walk, map, "#ffd24a", ground));
  out.group.add(line([from, last], map, "#58e07a", ground));
  if (last[0] !== to[0] || last[1] !== to[1]) out.group.add(line([last, to], map, "#ff5a4a", ground));
  return out;
}

/** A ring of `radius` steps around each centre, on the ground. */
export function drawCircles(circles: readonly { x: number; z: number; radius: number }[], map: Floor, colour: string, ground: number): Drawn {
  const out = drawn(), segments = 48, vertices: number[] = [];
  for (const { x, z, radius } of circles)
    for (let i = 0; i < segments; i++) {
      for (const k of [i, i + 1]) {
        const a = (k / segments) * Math.PI * 2, px = x + Math.cos(a) * radius, pz = z + Math.sin(a) * radius;
        vertices.push(px, heightOf(map, px, pz, ground) + LIFT * 2, -pz);
      }
    }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(vertices, 3));
  const lines = new THREE.LineSegments(geometry, new THREE.LineBasicMaterial({ color: colour, transparent: true, opacity: 0.8 }));
  lines.renderOrder = ORDER + 1;
  out.group.add(lines);
  return out;
}

/** A label over the ground at each point, readable from any distance; at most [`MOST_LABELS`]. */
export function drawLabels(labels: readonly { x: number; z: number; text: string; colour: string }[], map: Floor, ground: number): Drawn {
  const out = drawn();
  for (const { x, z, text, colour } of labels.slice(0, MOST_LABELS)) {
    const canvas = document.createElement("canvas"), c = canvas.getContext("2d");
    if (!c) break;
    c.font = "600 28px system-ui, sans-serif";
    canvas.width = Math.ceil(c.measureText(text).width) + 16;
    canvas.height = 40;
    c.font = "600 28px system-ui, sans-serif";
    c.fillStyle = "rgba(12, 12, 16, 0.78)";
    c.fillRect(0, 0, canvas.width, canvas.height);
    c.fillStyle = colour;
    c.fillText(text, 8, 29);
    const texture = new THREE.CanvasTexture(canvas);
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: texture, depthTest: false, sizeAttenuation: false }));
    const high = 0.03;
    sprite.scale.set((high * canvas.width) / canvas.height, high, 1);
    sprite.position.set(x, heightOf(map, x, z, ground) + 6, -z);
    sprite.renderOrder = ORDER + 3;
    out.group.add(sprite);
  }
  return out;
}
