// An old client's map as the studio view draws it with three.js: the ground with its slots' textures, the water, and the
// models its placement lists name, each file read once and drawn at all its places. Loaded only with the 3D views. A
// file that is missing or does not read is listed (`miss`), never fatal. Three.js's space is the game's with z negated.

import * as THREE from "three";
import { api, type MeshBuffers, type ModelInfo } from "../../lib/api";
import { mapsApi, type GroundTextures } from "../../lib/legacy/mapsApi";
import { modelsApi } from "../../lib/legacy/modelsApi";
import { slotColor, type WorldDoc } from "../world/mapModel";
import { CELL } from "./place";
import { modelsOf, SIDE, SLOTS, stretched } from "./clientModels";

export { missingText } from "./clientModels";

/** Frees what it is given with the map. */
export type Own = <T extends { dispose: () => void }>(x: T) => T;
/** Frees all it was given. Once freed, what a late reading hands it is freed at once. */
export function owner(): { own: Own; free: () => void } {
  const made = new Set<{ dispose: () => void }>();
  let freed = false;
  return {
    own: (x) => (freed ? x.dispose() : made.add(x), x),
    free: () => ((freed = true), made.forEach((x) => x.dispose()), made.clear()),
  };
}
/** Counts a file that is not there or, with `why`, does not open. */
export type Miss = (file: string, why?: unknown) => void;

// ---- the ground -----------------------------------------------------------------------------------------------------

/** The ground drawn with each cell's slot texture, repeated every `tile` world units as the game repeats it (`uv = x / tile`).
 *  `materials`: the slot of each sample (side x side); a slot with no texture keeps its colour of the Material view.
 *  `flip`: the mesh's z is the game's negated (the server map); otherwise it is the game's (the .wld page). */
export function groundMaterial(textures: GroundTextures, materials: Uint8Array, side: number, flip: boolean, own: Own): THREE.ShaderMaterial {
  const layers = Math.max(1, Math.min(textures.slots.length, SLOTS));
  const all = new Uint8Array(SIDE * SIDE * 4 * layers), tiles = new Array<number>(SLOTS).fill(0), colours: THREE.Vector3[] = [];
  textures.slots.slice(0, SLOTS).forEach((s, i) => {
    if (s.picture) all.set(stretched(s.picture.rgba, s.picture.width, s.picture.height), i * SIDE * SIDE * 4);
    if (s.picture) tiles[i] = s.tile;
  });
  for (let i = 0; i < SLOTS; i++) colours.push(new THREE.Vector3(...slotColor(i).map((c) => c / 255)));
  const details = own(new THREE.DataArrayTexture(all, SIDE, SIDE, layers));
  details.wrapS = details.wrapT = THREE.RepeatWrapping;
  details.minFilter = THREE.LinearMipmapLinearFilter;
  details.magFilter = THREE.LinearFilter;
  details.generateMipmaps = true;
  details.anisotropy = 8;
  details.needsUpdate = true;
  const slots = own(new THREE.DataTexture(materials, side, side, THREE.RedFormat, THREE.UnsignedByteType));
  slots.unpackAlignment = 1; // a side is odd (extent / 2 + 1)
  slots.needsUpdate = true;
  return new THREE.ShaderMaterial({
    uniforms: { ...THREE.UniformsUtils.clone(THREE.UniformsLib.fog), details: { value: details }, slots: { value: slots }, tiles: { value: tiles }, colours: { value: colours } },
    fog: true,
    side: THREE.DoubleSide,
    vertexShader: `
      varying vec2 ground;
      varying vec3 facing;
      #include <fog_pars_vertex>
      void main() {
        ground = vec2(position.x, ${flip ? "-position.z" : "position.z"});
        facing = normal;
        vec4 mvPosition = modelViewMatrix * vec4(position, 1.);
        gl_Position = projectionMatrix * mvPosition;
        #include <fog_vertex>
      }`,
    fragmentShader: `
      precision highp sampler2DArray;
      uniform sampler2DArray details;
      uniform sampler2D slots;
      uniform float tiles[${SLOTS}];
      uniform vec3 colours[${SLOTS}];
      varying vec2 ground;
      varying vec3 facing;
      #include <fog_pars_fragment>
      void main() {
        ivec2 cell = clamp(ivec2(floor(ground / ${CELL.toFixed(1)})), ivec2(0), ivec2(${side - 2}));
        int slot = int(texelFetch(slots, cell, 0).r * 255. + .5);
        vec3 c = vec3(.55);
        if (slot < ${SLOTS}) c = tiles[slot] > 0. ? texture(details, vec3(ground / tiles[slot], float(slot))).rgb : colours[slot];
        vec3 n = normalize(facing);
        float lit = .55 + .55 * max(dot(n, normalize(vec3(.3, 1., ${flip ? "-.2" : ".2"}))), 0.);
        gl_FragColor = vec4(c * lit, 1.);
        #include <fog_fragment>
      }`,
  });
}

/** The water the game draws over a field that names one: a flat plane at height 0 over the whole field (three.js's space). */
export function waterPlane(extent: number, own: Own): THREE.Mesh {
  const plane = own(new THREE.PlaneGeometry(extent, extent).rotateX(-Math.PI / 2).translate(extent / 2, 0, -extent / 2));
  const water = new THREE.Mesh(plane, own(new THREE.MeshLambertMaterial({ color: 0x6f8c99, transparent: true, opacity: 0.7, depthWrite: false })));
  water.name = "water";
  water.renderOrder = 1;
  return water;
}

// ---- placed models --------------------------------------------------------------------------------------------------

/** As in the game: a texel under this is left out. */
const CUT = 0x50 / 0xff;
/** Models read at once. */
const AT_ONCE = 4;

/** Runs `work` on each of `items`, `n` at a time, until all are done or `stop` aborts. */
export async function some<T>(items: T[], n: number, stop: AbortSignal, work: (item: T) => Promise<void>): Promise<void> {
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(n, items.length) }, async () => {
      while (next < items.length) {
        stop.throwIfAborted();
        await work(items[next++]!);
      }
    }),
  );
}

type Skin = { map: THREE.Texture; alpha: boolean };

/** A model's textures, each read once for all that name it. */
export function skins(own: Own, miss: Miss) {
  const had = new Map<string, Promise<Skin | null>>();
  return (info: ModelInfo, slot: number): Promise<Skin | null> => {
    const ref = info.textures[slot];
    if (!ref) return Promise.resolve(null);
    const key = ref.resolved ? `${ref.resolved.archiveId}:${ref.resolved.entry}` : (ref.path ?? ref.name).toLowerCase();
    const skin =
      had.get(key) ??
      (async () => {
        if (!ref.resolved) return (miss(ref.path ?? ref.name), null);
        try {
          const p = await api.modelTexture(info.modelId, slot);
          const t = own(new THREE.DataTexture(new Uint8Array(p.rgba.buffer), p.width, p.height));
          t.wrapS = t.wrapT = THREE.RepeatWrapping;
          t.colorSpace = THREE.SRGBColorSpace;
          t.minFilter = THREE.LinearMipmapLinearFilter;
          t.magFilter = THREE.LinearFilter;
          t.generateMipmaps = true;
          t.needsUpdate = true;
          return { map: t, alpha: p.alpha };
        } catch (e) {
          return (miss(ref.path ?? ref.name, e), null);
        }
      })();
    had.set(key, skin);
    return skin;
  };
}

/** One mesh's shape for three.js. */
export function shape(mesh: MeshBuffers): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(mesh.positions, 3)).setIndex(new THREE.BufferAttribute(mesh.indices, 1));
  if (mesh.uvs) g.setAttribute("uv", new THREE.BufferAttribute(mesh.uvs, 2));
  if (mesh.normals) g.setAttribute("normal", new THREE.BufferAttribute(mesh.normals, 3));
  else g.computeVertexNormals();
  g.computeBoundingBox();
  return g;
}

/** The parts of an opened model, each with its material, read from its document (closed after). */
export async function partsOf(info: ModelInfo, skin: ReturnType<typeof skins>, own: Own): Promise<{ geometry: THREE.BufferGeometry; material: THREE.Material }[]> {
  try {
    const meshes = await api.modelFrame(info.modelId, null), parts = [];
    for (const [k, mesh] of meshes.entries()) {
      if (mesh.indices.length === 0) continue;
      const slot = info.meshes[k]?.texture ?? null, s = slot === null ? null : await skin(info, slot);
      const material = new THREE.MeshLambertMaterial({ map: s?.map ?? null, color: s ? 0xffffff : 0x999999, side: THREE.DoubleSide, alphaTest: s?.alpha ? CUT : 0 });
      parts.push({ geometry: own(shape(mesh)), material: own(material) });
    }
    return parts;
  } finally {
    void api.modelClose(info.modelId).catch(() => undefined);
  }
}

/** The groups the placed models go in, by name; made on first use. */
export function groupsIn(parent: THREE.Group, hidden: ReadonlySet<string> = new Set()) {
  const made = new Map<string, THREE.Group>();
  return (name: string) => {
    let g = made.get(name);
    if (!g) {
      g = new THREE.Group();
      g.name = name;
      g.visible = !hidden.has(name);
      parent.add(g);
      made.set(name, g);
    }
    return g;
  };
}

/** Draws the models `doc` places from the client `archiveId` into `groupOf`'s groups, AT_ONCE at a time; `on` after each. */
export async function placeModels(archiveId: number, doc: Pick<WorldDoc, "placements" | "objects" | "field" | "layout">, groupOf: (name: string) => THREE.Group, own: Own, miss: Miss, stop: AbortSignal, on: (done: number, total: number) => void): Promise<void> {
  const models = [...modelsOf(doc)], skin = skins(own, miss);
  const entries = await mapsApi.files(archiveId, models.map(([file]) => file));
  let done = 0;
  on(done, models.length);
  await some(models.map((m, i) => [m, entries[i] ?? null] as const), AT_ONCE, stop, async ([[file, places], entry]) => {
    try {
      if (entry === null) return miss(file);
      const parts = await partsOf((await modelsApi.open(archiveId, entry)).info, skin, own);
      stop.throwIfAborted();
      for (const [group, matrices] of places) {
        const at = new THREE.InstancedBufferAttribute(new Float32Array(matrices), 16);
        for (const p of parts) {
          const mesh = new THREE.InstancedMesh(p.geometry, p.material, at.count);
          mesh.instanceMatrix = at;
          mesh.computeBoundingSphere();
          groupOf(group).add(mesh);
        }
      }
    } catch (e) {
      if (stop.aborted) throw e;
      miss(file, e);
    } finally {
      on(++done, models.length);
    }
  });
}

