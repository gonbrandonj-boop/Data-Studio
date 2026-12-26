// What a point of a viewport's picture shows of the model, where a point of the model is in the picture, and the
// picture magnified round such a point (Direction D v31's surface probe, ruler and detail lens). Points are kept in
// the model's own space, so they stay on its surface while a stage turns it. Nothing here keeps state.

import * as THREE from "three";

type V3 = [number, number, number];

/** What is under a point of the picture. `at` and `corners` (the triangle hit) are in the model's own space;
 *  `part` is the mesh's place among those drawn; `triangle` counts from 0 within it. `colour`: what the part's
 *  texture holds there, as the file has it (no light on it), "#RRGGBB"; null without a texture or its coordinates. */
export interface StagePick {
  at: V3;
  part: number;
  triangle: number;
  /** Where in the triangle the point is, by its three corners (they add up to one): the point is found again by
   *  these after a motion has moved the corners. */
  weights: V3;
  corners: [V3, V3, V3];
  uv: [number, number] | null;
  colour: string | null;
  texture: [number, number] | null;
}

/** A press on a viewport's picture that was no drag: where in the window (client pixels), and the keys held. */
export interface PressAt { x: number; y: number; shift: boolean; alt: boolean }

/** What is needed of a viewport: its renderer, what it draws, its camera and the group its model's parts are in. */
export interface Seen { renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera; root: THREE.Object3D }

/** The colour a texture holds at `u`, `v` (rows from the top, as the client samples; the texture repeats), from its
 *  RGBA bytes: "#RRGGBB". Null: no such texel. */
export function texelAt(rgba: ArrayLike<number>, width: number, height: number, u: number, v: number): string | null {
  if (!(width > 0) || !(height > 0) || !Number.isFinite(u) || !Number.isFinite(v) || rgba.length < width * height * 4) return null;
  const within = (part: number, of: number) => Math.min(of - 1, Math.floor((part - Math.floor(part)) * of));
  const i = (within(v, height) * width + within(u, width)) * 4;
  return `#${[rgba[i]!, rgba[i + 1]!, rgba[i + 2]!].map((c) => c.toString(16).padStart(2, "0")).join("").toUpperCase()}`;
}

/** The ray from the eye through a point of the window; null while the picture has no size. */
function rayAt(s: Seen, clientX: number, clientY: number): THREE.Raycaster | null {
  const box = s.renderer.domElement.getBoundingClientRect();
  if (!(box.width > 0) || !(box.height > 0)) return null;
  const ray = new THREE.Raycaster();
  ray.setFromCamera(new THREE.Vector2(((clientX - box.left) / box.width) * 2 - 1, 1 - ((clientY - box.top) / box.height) * 2), s.camera);
  return ray;
}

/** How solid a texture is at `u`, `v`, from 0 (nothing) to 1; null: no such texel. */
export function alphaAt(rgba: ArrayLike<number>, width: number, height: number, u: number, v: number): number | null {
  if (!(width > 0) || !(height > 0) || !Number.isFinite(u) || !Number.isFinite(v) || rgba.length < width * height * 4) return null;
  const within = (part: number, of: number) => Math.min(of - 1, Math.floor((part - Math.floor(part)) * of));
  return rgba[(within(v, height) * width + within(u, width)) * 4 + 3]! / 255;
}

type Texels = { data?: ArrayLike<number> | null; width: number; height: number };
const materialOf = (mesh: THREE.Mesh) => (Array.isArray(mesh.material) ? mesh.material[0] : mesh.material);
const texelsOf = (mesh: THREE.Mesh) => (materialOf(mesh)?.userData.map as THREE.DataTexture | null | undefined)?.image as Texels | undefined;

/** The model's surface under a point of the window: the nearest part drawn there. A place where the part's texture
 *  is cut away (the picture shows what is behind it) is passed through. Null: nothing of the model. */
export function pickAt(s: Seen, clientX: number, clientY: number): StagePick | null {
  const ray = rayAt(s, clientX, clientY);
  if (!ray) return null;
  s.root.updateMatrixWorld(true);
  const hit = ray.intersectObjects(s.root.children.filter((o) => o.visible), false).find((h) => {
    if (!h.face || !(h.object instanceof THREE.Mesh)) return false;
    const cut = materialOf(h.object)?.alphaTest ?? 0;
    const image = texelsOf(h.object);
    if (!(cut > 0) || !h.uv || !image?.data) return true;
    return (alphaAt(image.data, image.width, image.height, h.uv.x, h.uv.y) ?? 1) >= cut;
  });
  if (!hit?.face) return null;
  const mesh = hit.object as THREE.Mesh;
  const own = (v: THREE.Vector3) => s.root.worldToLocal(v).toArray() as V3;
  const [a, b, c] = [hit.face.a, hit.face.b, hit.face.c].map((i) => mesh.getVertexPosition(i, new THREE.Vector3()).applyMatrix4(mesh.matrixWorld)) as [THREE.Vector3, THREE.Vector3, THREE.Vector3];
  const weights = THREE.Triangle.getBarycoord(hit.point, a, b, c, new THREE.Vector3());
  const image = texelsOf(mesh);
  const uv: [number, number] | null = hit.uv ? [hit.uv.x, hit.uv.y] : null;
  return {
    at: own(hit.point.clone()),
    part: typeof mesh.userData.index === "number" ? mesh.userData.index : -1,
    triangle: hit.faceIndex ?? 0,
    weights: weights ? (weights.toArray() as V3) : [1, 0, 0],
    corners: [own(a), own(b), own(c)],
    uv,
    colour: uv && image?.data ? texelAt(image.data, image.width, image.height, uv[0], uv[1]) : null,
    texture: image ? [image.width, image.height] : null,
  };
}

/** A part the picture shows: a place of it with nothing before it, and how many triangles the part has. */
export interface SeenPart { pick: StagePick; triangles: number }
/** The inner part of the picture a part's label may point into, in parts of its half width and half height
 *  (Direction D v31, `studio18.jsx:5-31`). */
const INNER: [number, number] = [0.89, 0.8];

/** For the labels of a model's parts: of each part drawn, one place the picture shows. Up to `tries` of the part's
 *  triangles, spread evenly through it, are tried at their middles; a part none of which is seen there (it stands
 *  behind another, or outside the picture's inner part) has no place. */
export function seenParts(s: Seen, tries = 9): SeenPart[] {
  const box = s.renderer.domElement.getBoundingClientRect();
  if (!(box.width > 0) || !(box.height > 0)) return [];
  s.root.updateMatrixWorld(true);
  s.camera.updateMatrixWorld();
  const found: SeenPart[] = [];
  for (const o of s.root.children) {
    if (!(o instanceof THREE.Mesh) || !o.visible || typeof o.userData.index !== "number") continue;
    const index = o.geometry.getIndex();
    const triangles = Math.floor((index ? index.count : (o.geometry.getAttribute("position")?.count ?? 0)) / 3);
    const most = Math.min(tries, triangles);
    for (let k = 0; k < most; k++) {
      const first = Math.floor(((k + 0.5) * triangles) / most) * 3;
      const middle = new THREE.Vector3();
      for (let c = 0; c < 3; c++) middle.add(o.getVertexPosition(index ? index.getX(first + c) : first + c, new THREE.Vector3()));
      middle.divideScalar(3).applyMatrix4(o.matrixWorld).project(s.camera);
      if (!(middle.z > -1 && middle.z < 1) || Math.abs(middle.x) > INNER[0] || Math.abs(middle.y) > INNER[1]) continue;
      const pick = pickAt(s, box.left + ((middle.x + 1) / 2) * box.width, box.top + ((1 - middle.y) / 2) * box.height);
      if (pick?.part !== o.userData.index) continue;
      found.push({ pick, triangles });
      break;
    }
  }
  return found;
}

/** A place on the model's surface that stays on it: the part, its triangle and where in the triangle. */
export type Spot = Pick<StagePick, "part" | "triangle" | "weights">;

/** Where a place picked before is now (a motion moves the model's corners), and its triangle's corners; in the
 *  model's own space. Null: the part is no longer drawn, or has no such triangle. */
export function spotAt(s: Seen, spot: Spot): { at: V3; corners: [V3, V3, V3] } | null {
  const mesh = s.root.children.find((o) => o instanceof THREE.Mesh && o.userData.index === spot.part) as THREE.Mesh | undefined;
  if (!mesh || !mesh.visible) return null;
  const index = mesh.geometry.getIndex();
  const count = index ? index.count : mesh.geometry.getAttribute("position")?.count ?? 0;
  const first = spot.triangle * 3;
  if (!(spot.triangle >= 0) || first + 2 >= count) return null;
  s.root.updateMatrixWorld(true);
  const corners = [0, 1, 2].map((k) => s.root.worldToLocal(mesh.getVertexPosition(index ? index.getX(first + k) : first + k, new THREE.Vector3()).applyMatrix4(mesh.matrixWorld))) as [THREE.Vector3, THREE.Vector3, THREE.Vector3];
  const at = new THREE.Vector3();
  corners.forEach((c, k) => at.addScaledVector(c, spot.weights[k]!));
  return { at: at.toArray() as V3, corners: corners.map((c) => c.toArray() as V3) as [V3, V3, V3] };
}

/** A point under the pointer where the model is not: on the upright sheet through `through` that faces the eye. In
 *  the model's own space; null: the ray misses the sheet. */
export function freeAt(s: Seen, clientX: number, clientY: number, through: THREE.Vector3): V3 | null {
  const ray = rayAt(s, clientX, clientY);
  if (!ray) return null;
  const sheet = new THREE.Plane().setFromNormalAndCoplanarPoint(s.camera.getWorldDirection(new THREE.Vector3()), through);
  const hit = ray.ray.intersectPlane(sheet, new THREE.Vector3());
  if (!hit) return null;
  s.root.updateMatrixWorld(true);
  return s.root.worldToLocal(hit).toArray() as V3;
}

/** Where a point of the model is in the window (client pixels); whether it is before the eye (behind it there is
 *  no true place in the picture); and whether the picture shows it. */
export function placeOf(s: Seen, at: V3): { x: number; y: number; front: boolean; seen: boolean } | null {
  const box = s.renderer.domElement.getBoundingClientRect();
  if (!(box.width > 0) || !(box.height > 0) || !at.every(Number.isFinite)) return null;
  s.root.updateMatrixWorld(true);
  s.camera.updateMatrixWorld();
  const world = s.root.localToWorld(new THREE.Vector3(...at));
  const front = world.clone().applyMatrix4(s.camera.matrixWorldInverse).z < -s.camera.near;
  const p = world.project(s.camera);
  return { x: box.left + ((p.x + 1) / 2) * box.width, y: box.top + ((1 - p.y) / 2) * box.height, front, seen: front && p.z < 1 && Math.abs(p.x) <= 1 && Math.abs(p.y) <= 1 };
}

/** The part of the picture's own pixels a lens of `wide` by `high` pixels shows: its middle, one pixel for one, or
 *  the whole of a picture smaller than the lens in the lens's own shape. */
export function lensCrop(pictureWide: number, pictureHigh: number, wide: number, high: number): { x: number; y: number; w: number; h: number } | null {
  if (!(pictureWide > 0) || !(pictureHigh > 0) || !(wide > 0) || !(high > 0)) return null;
  const k = Math.min(pictureWide / wide, pictureHigh / high, 1);
  const w = wide * k, h = high * k;
  return { x: (pictureWide - w) / 2, y: (pictureHigh - h) / 2, w, h };
}

/** The picture round a point of the model, `factor` times as large as the viewport shows it now, drawn into `to`
 *  (a 2D canvas of the lens's own size). The viewport's own picture is drawn over: the caller draws it again in
 *  the same turn. False: the point is not in the picture, and `to` is left as it was. */
export function drawLens(s: Seen, to: HTMLCanvasElement, at: V3, factor: number): boolean {
  const from = s.renderer.domElement;
  const crop = lensCrop(from.width, from.height, to.width, to.height);
  if (!crop || !(factor >= 1) || !at.every(Number.isFinite)) return false;
  s.root.updateMatrixWorld(true);
  s.camera.updateMatrixWorld();
  const p = s.root.localToWorld(new THREE.Vector3(...at)).project(s.camera);
  if (!(p.z > -1 && p.z < 1 && Math.abs(p.x) <= 1 && Math.abs(p.y) <= 1)) return false;
  const ink = to.getContext("2d");
  if (!ink) return false;
  const w = from.width, h = from.height;
  // A sheet of the picture's own size, a `factor`th of it round the point, drawn over the whole of the canvas.
  s.camera.setViewOffset(w, h, ((p.x + 1) / 2) * w - w / (2 * factor), ((1 - p.y) / 2) * h - h / (2 * factor), w / factor, h / factor);
  s.renderer.render(s.scene, s.camera);
  s.camera.clearViewOffset();
  ink.clearRect(0, 0, to.width, to.height);
  ink.drawImage(from, crop.x, crop.y, crop.w, crop.h, 0, 0, to.width, to.height);
  return true;
}
