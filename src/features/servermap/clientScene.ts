// An old client's map as the studio view draws it with three.js: the ground with its slots' textures, the water, and the
// models its placement lists name, each file read once and drawn at all its places. Loaded only with the 3D views. A
// file that is missing or does not read is listed (`miss`), never fatal. Three.js's space is the game's with z negated.

import * as THREE from "three";
import { api, type MeshBuffers, type ModelInfo } from "../../lib/api";
import { mapsApi, type GroundTextures } from "../../lib/legacy/mapsApi";
import { modelsApi, type VaniFrames } from "../../lib/legacy/modelsApi";
import { readMapValue, slotColor, type ManiDoc, type WorldDoc } from "../world/mapModel";
import { CELL } from "./place";
import { frameClock, vaniStepped, type FrameClock } from "./anim/frames";
import { Moving } from "./anim/moving";
import { layoutFile, MANI, SIDE, SLOTS, stretched, type PlacingDoc } from "./clientModels";
import { Places, type Batch, type DrawnRow, type Footprint, type Hit, type Seen, type Synced, type View } from "./livePlaces";
import { shapeOf, type Ray, type V3 } from "./modelPick";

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

/** Counts what is asked of the program and not answered yet (a model, a texture, a motion, a file's frames). */
export class Asking {
  now = 0;
  /** `work` is counted from now until it settles. */
  of<T>(work: Promise<T>): Promise<T> {
    this.now++;
    const done = () => void this.now--;
    work.then(done, done);
    return work;
  }
}

/** A model's textures, each read once for all that name it. `asking`: counts each while it is read. */
export function skins(own: Own, miss: Miss, asking?: Asking) {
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
    return asking ? asking.of(skin) : skin;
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

/** The parts of an opened model, each with its material and the number of its mesh in the file, read from its document
 *  (closed after). */
export async function partsOf(info: ModelInfo, skin: ReturnType<typeof skins>, own: Own): Promise<Part[]> {
  try {
    const meshes = await api.modelFrame(info.modelId, null), parts = [];
    for (const [k, mesh] of meshes.entries()) {
      if (mesh.indices.length === 0) continue;
      const slot = info.meshes[k]?.texture ?? null, s = slot === null ? null : await skin(info, slot);
      const material = new THREE.MeshLambertMaterial({ map: s?.map ?? null, color: s ? 0xffffff : 0x999999, side: THREE.DoubleSide, alphaTest: s?.alpha ? CUT : 0 });
      parts.push({ geometry: own(shape(mesh)), material: own(material), mesh: k });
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
export function placeModels(archiveId: number, doc: Pick<WorldDoc, "placements" | "objects" | "field" | "layout">, groupOf: (name: string) => THREE.Group, own: Own, miss: Miss, stop: AbortSignal, on: (done: number, total: number) => void): Promise<void> {
  return liveModels(archiveId, doc, groupOf, own, miss, stop, on).ready;
}

/** The placed models of a map, kept in step with its rows after they are drawn. */
export interface LiveModels {
  /** Settles once the files `doc` named at the start are all read (or missing). */
  ready: Promise<void>;
  /** The models follow `doc` (livePlaces.ts); true when the picture changed and wants drawing again. A file no row named
   *  before is read behind it, and `later` is called once it is drawn. */
  sync: (doc: PlacingDoc, hidden?: (layer: string, row: number) => boolean) => boolean;
  /** The drawn rows a client-space ray passes through, nearest first; a group that is switched off is passed over. */
  pick: (ray: Ray) => Hit[];
  /** The eight corners (client space) of the box around row's model as it is placed now; null when it draws none. */
  corners: (layer: string, row: number) => V3[] | null;
  /** The drawn rows seen from above (livePlaces.ts): what a foliage rule keeps clear of. */
  footprints: () => Footprint[];
  /** The drawn rows with their file, triangles and scene matrix (livePlaces.ts): the cost and collision views. */
  drawnRows: () => DrawnRow[];
  /** A frame of `ms` milliseconds has passed: the moving buildings and the vertex-frame models take it as the game's
   *  own frame would (anim/maniMotion.ts, anim/frames.ts). True when the picture changed and wants drawing again. */
  animate: (ms: number) => boolean;
  /** All that moves stands as the game starts it. True when the picture changed. */
  rest: () => boolean;
  /** What of the map moves, of what is read so far. */
  moving: () => Motion;
  /** What `camera` sees of the placed models is what is drawn next: an instance whose model is wholly outside the view
   *  is left out, and grass farther than `grassFar` steps from the camera (Infinity: however far). `root`: the group the
   *  models are drawn under. Gives the instances drawn and how many there are; nothing is worked out again for the same
   *  view of the same models. */
  cull: (camera: THREE.Camera, root: THREE.Object3D, grassFar: number) => Seen;
  /** Files, textures, motions and frames asked of the program and not answered yet. */
  pending: () => number;
}

/** What of a map moves: the MANI rows whose motion is read (of those that name one), and the vertex-frame files with more
 *  than one frame that lists 4 and 5 place. */
export interface Motion { buildings: number; named: number; reading: number; vertex: number; any: boolean }

/** One mesh of a file as it is drawn: `mesh`, its number in the file. */
export type Part = { geometry: THREE.BufferGeometry; material: THREE.Material; mesh: number };
/** A vertex-frame file the map plays: its parts, its frames, and the frame shown. One count for all its places: the game
 *  keeps one for each, all started together. */
/** `batch`: the key of the batch its places are drawn in (livePlaces), made once and not for each frame. */
type Vani = { parts: Part[]; frames: VaniFrames; clock: FrameClock; batch: string };
/** The most bytes of frames one map keeps (a file gives at most 96 MiB): a vertex model read after that stands on its
 *  first frame, and is listed. */
const MOST_FRAME_BYTES = 256 << 20;

/** A part's box and sphere made to hold every frame of it: a place is not left out of the picture for a frame it is not in. */
function holdFrames(part: Part, frames: VaniFrames): void {
  const box = new THREE.Box3(), point = new THREE.Vector3();
  for (const frame of frames.frames) {
    const at = frame[part.mesh]?.positions ?? [];
    for (let i = 0; i + 2 < at.length; i += 3) box.expandByPoint(point.set(at[i]!, at[i + 1]!, at[i + 2]!));
  }
  if (box.isEmpty()) return;
  part.geometry.boundingBox = box;
  part.geometry.boundingSphere = box.getBoundingSphere(new THREE.Sphere());
}

/** Frame `frame` of `v` on its parts: positions and normals put in the place of the shown ones. */
function showFrame(v: Vani, frame: number): void {
  for (const part of v.parts) {
    const from = v.frames.frames[frame]?.[part.mesh], position = part.geometry.getAttribute("position"), normal = part.geometry.getAttribute("normal");
    if (!from || from.positions.length !== position.array.length) continue;
    (position.array as Float32Array).set(from.positions);
    position.needsUpdate = true;
    if (normal && from.normals.length === normal.array.length) ((normal.array as Float32Array).set(from.normals), (normal.needsUpdate = true));
  }
}
/** A batch's meshes, one a part of its file, and the matrices they share: `at`, all of them slot by slot; `cut`, those a
 *  view saw of them, put first, made when a view first sees only a part. The meshes draw one or the other (`cull`). */
type Drawn = { at: THREE.InstancedBufferAttribute; cut: THREE.InstancedBufferAttribute | null; meshes: THREE.InstancedMesh[] };

/** Frees on the graphics card the matrices `d`'s meshes draw: all of them (`at`) and the part a view saw (`cut`).
 *  The renderer has one way to free them: a mesh that draws them is disposed (three's WebGLObjects
 *  `onInstancedMeshDispose`), which frees that mesh's matrices and its colours and then listens no more until the mesh
 *  is drawn again. Disposing the attribute itself frees nothing. So one call has to free both, and the part a view saw
 *  goes as each mesh's colours for that call (the batches have no colours of their own). Every mesh is asked, since
 *  only one that was drawn listens; what is already freed is passed by. */
function freeMatrices(d: Drawn): void {
  for (const mesh of d.meshes) {
    mesh.instanceMatrix = d.at;
    mesh.instanceColor = d.cut;
    mesh.dispose();
    mesh.instanceColor = null;
  }
  d.cut = null;
}

/** Draws the models `doc` places as `placeModels` does, and keeps them in step with later docs (`sync`). `later`: a file
 *  read after `ready` is drawn. */
export function liveModels(archiveId: number, doc: Pick<WorldDoc, "placements" | "objects" | "field" | "layout">, groupOf: (name: string) => THREE.Group, own: Own, miss: Miss, stop: AbortSignal, on: (done: number, total: number) => void, later: () => void = () => undefined): LiveModels {
  const waiting = new Asking();
  const places = new Places(), skin = skins(own, miss, waiting), read = new Map<string, Part[] | null>(), asked = new Set<string>();
  const drawn = new Map<string, Drawn>();
  // With the map go its batches' matrices on the graphics card: the stage, and its renderer, stay for the next map.
  own({ dispose: () => drawn.forEach(freeMatrices) });
  const layout = layoutFile(doc);
  // What moves: the buildings of the MANI rows, each posed by its motion's rule once that is read, and the vertex-frame
  // files of lists 4 and 5.
  const moving = new Moving(), vanis = new Map<string, Vani>();
  let keptFrames = 0, rows = 0;
  /** The motions asked for and not answered yet. */
  const asking = new Set<string>();
  /** One vertex model's frames are read at a time, so that what the map keeps is counted before the next is asked. */
  let framesTurn: Promise<unknown> = Promise.resolve();
  const framesOf = (file: string, modelId: number): Promise<VaniFrames | null> => {
    const mine = waiting.of(framesTurn.then(async () => {
      if (keptFrames >= MOST_FRAME_BYTES) return (miss(`${file}: its frames`, `this map's vertex models already hold ${MOST_FRAME_BYTES >> 20} MiB of frames`), null);
      try {
        const frames = await modelsApi.frames(modelId);
        keptFrames += frames.frames.reduce((sum, frame) => sum + frame.reduce((n, mesh) => n + mesh.positions.byteLength + mesh.normals.byteLength, 0), 0);
        return frames;
      } catch (e) {
        return (miss(`${file}: its frames`, e), null);
      }
    }));
    framesTurn = mine;
    return mine;
  };
  places.poser = (layer, row, placement) => (layer === MANI ? moving.matrix(row, placement) : undefined);
  /** A motion file as the game reads it; null (and listed) when the client has none that reads. */
  const motionOf = async (file: string): Promise<ManiDoc | null> => {
    try {
      const [entry] = await mapsApi.files(archiveId, [file]);
      if (entry === null || entry === undefined) return (miss(file), null);
      const opened = await mapsApi.open(archiveId, entry), value = opened.view.kind === "maniMotion" ? readMapValue("maniMotion", opened.view.value) : null;
      if (value?.kind === "maniMotion") return value;
      return (miss(file, "it is not a motion the client reads"), null);
    } catch (e) {
      if (stop.aborted) throw e;
      return (miss(file, e), null);
    }
  };
  /** The MANI rows of `next` are followed: a motion not read yet is read behind it, and its rows drawn once it is. True
   *  when a row names another motion than before (its matrix is asked again). */
  const follow = (next: PlacingDoc): boolean => {
    rows = next.maniRows?.length ?? 0;
    const { unread, changed } = moving.follow(next.maniRows ?? [], next.maniAssets ?? []);
    for (const file of unread) {
      moving.learn(file, null); // asked once; nothing of it is drawn until it is read
      asking.add(file);
      void waiting
        .of(motionOf(file))
        .then((rule) => {
          asking.delete(file);
          if (stop.aborted) return;
          if (rule) (moving.learn(file, rule), take(places.repose(MANI)));
          later(); // read or not: a motion that is missing is in the list of what is missing now
        })
        .catch(() => void asking.delete(file));
    }
    return changed;
  };
  const draw = (b: Batch) => drawBatch(b, read.get(b.file), drawn, groupOf, places);
  const arrive = (file: string, parts: Part[] | null) => {
    read.set(file, parts);
    // A model that plays is picked by its first frame, whichever is shown: its shape keeps its own copy of the positions.
    const plays = vanis.has(file);
    const triangles = parts?.map(({ geometry: g }) => ({ positions: plays ? g.getAttribute("position").array.slice() : g.getAttribute("position").array, indices: g.getIndex()?.array ?? [] }));
    const shape = triangles ? shapeOf(triangles) : null;
    // One that plays is in a view while any frame of it is: its box holds them all, as its parts' do (`holdFrames`).
    if (shape && plays)
      for (const { geometry: g } of parts ?? []) {
        const b = g.boundingBox;
        if (b) [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z].forEach((n, a) => (shape.box[a] = a < 3 ? Math.min(shape.box[a]!, n) : Math.max(shape.box[a]!, n)));
      }
    places.setShape(file, shape).forEach(draw);
    if (file === layout && parts) for (const p of parts) groupOf("dungeon").add(new THREE.Mesh(p.geometry, p.material));
  };
  /** Reads `files` (each once), AT_ONCE at a time; `each` after each. */
  const readAll = async (files: string[], each: (done: number) => void) => {
    // Each file once: one sync may name a file twice (a building of list 0 that a MANI row moves too).
    files = [...new Set(files)].filter((f) => !asked.has(f));
    files.forEach((f) => asked.add(f));
    // Each file is counted as asked until it has arrived, read or not: the ones still in the line too.
    waiting.now += files.length;
    let done = 0;
    const entries = await mapsApi.files(archiveId, files).catch((e: unknown) => {
      waiting.now -= files.length;
      throw e;
    });
    await some(files.map((f, i) => [f, entries[i] ?? null] as const), AT_ONCE, stop, async ([file, entry]) => {
      try {
        if (entry === null) return (miss(file), arrive(file, null));
        const { info } = await modelsApi.open(archiveId, entry);
        // A vertex-frame model's frames are asked while it is open; one that gives none stays on its first frame.
        const frames = (info.morph?.frameCount ?? 0) > 1 ? await framesOf(file, info.modelId) : null;
        const parts = await partsOf(info, skin, own);
        stop.throwIfAborted();
        if (frames) {
          for (const part of parts) holdFrames(part, frames);
          vanis.set(file, { parts, frames, clock: frameClock(), batch: `${file}|vani` });
        }
        arrive(file, parts);
      } catch (e) {
        if (stop.aborted) throw e;
        miss(file, e);
        arrive(file, null);
      } finally {
        waiting.now--;
        each(++done);
      }
    }).finally(() => void (waiting.now -= files.length - done));
  };
  /** What a sync or a new pose changed is drawn, and a file no row named before is read behind it. True when the picture
   *  changed. */
  const take = ({ batches, files }: Synced): boolean => {
    batches.forEach(draw);
    const fresh = files.filter((f) => !asked.has(f));
    if (fresh.length) readAll(fresh, later).catch((e: unknown) => stop.aborted || (miss("the models", e), later()));
    return batches.length > 0;
  };
  // ---- what a view sees (livePlaces.ts `cull`) ----
  const frustum = new THREE.Frustum(), viewed = new THREE.Matrix4(), back = new THREE.Matrix4(), from = new THREE.Vector3();
  const planes = new Float64Array(24), eye: [number, number, number] = [0, 0, 0];
  /** The last view: its matrix, the groups switched on, the grass's reach, and the models' count of changes. */
  const last = new Float64Array(19).fill(NaN);
  let reach = Infinity, saw: Seen = { shown: 0, total: 0 };
  const view: View = { planes, eye, reach: (group) => (group === "grass" ? reach : Infinity), skip: (group) => !groupOf(group).visible };
  const cull = (camera: THREE.Camera, root: THREE.Object3D, grassFar: number): Seen => {
    camera.updateMatrixWorld();
    root.updateWorldMatrix(true, false);
    viewed.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(root.matrixWorld);
    let on = 0, same = last[17] === grassFar && last[18] === places.version;
    for (const g of root.children) on = on * 2 + (g.visible ? 1 : 0);
    same &&= last[16] === on;
    for (let i = 0; same && i < 16; i++) same = last[i] === viewed.elements[i];
    if (same) return saw;
    last.set(viewed.elements);
    [last[16], last[17], last[18], reach] = [on, grassFar, places.version, grassFar];
    frustum.setFromProjectionMatrix(viewed);
    for (let i = 0; i < 6; i++) {
      const p = frustum.planes[i]!;
      [planes[i * 4], planes[i * 4 + 1], planes[i * 4 + 2], planes[i * 4 + 3]] = [p.normal.x, p.normal.y, p.normal.z, p.constant];
    }
    from.setFromMatrixPosition(camera.matrixWorld).applyMatrix4(back.copy(root.matrixWorld).invert());
    [eye[0], eye[1], eye[2]] = [from.x, from.y, from.z];
    places.cull(view);
    let shown = 0, total = 0;
    for (const b of places.batches.values()) {
      const d = drawn.get(b.key), n = b.owners.length, k = b.shown;
      if (!d) continue;
      total += n;
      shown += k;
      if (k === n || k === 0) {
        // All of them, as they are; or none, and nothing is drawn.
        for (const mesh of d.meshes) ((mesh.instanceMatrix = d.at), (mesh.count = n), (mesh.visible = k > 0));
        continue;
      }
      // A batch that grew is drawn again (`drawBatch`) before a view asks, and has no part kept by then; were one
      // ever kept at another size, both are freed and `at` is sent again whole at the next picture.
      if (d.cut && d.cut.array.length !== b.matrices.length) freeMatrices(d);
      if (!d.cut) d.cut = new THREE.InstancedBufferAttribute(new Float32Array(b.matrices.length), 16).setUsage(THREE.DynamicDrawUsage);
      const to = d.cut.array as Float32Array, all = b.matrices, seen = b.seen;
      for (let j = 0; j < k; j++) {
        const s = seen[j]! * 16, t = j * 16;
        for (let q = 0; q < 16; q++) to[t + q] = all[s + q]!;
      }
      d.cut.clearUpdateRanges();
      d.cut.addUpdateRange(0, k * 16);
      d.cut.needsUpdate = true;
      for (const mesh of d.meshes) ((mesh.instanceMatrix = d.cut), (mesh.count = k), (mesh.visible = true));
    }
    return (saw = { shown, total });
  };
  /** The vertex-frame files that lists 4 and 5 place now, with more than one frame. */
  /** It has frames to play and a place that is drawn. */
  const plays = (v: Vani) => v.frames.frames.length > 1 && (places.batches.get(v.batch)?.owners.length ?? 0) > 0;
  const playing = () => [...vanis.values()].filter(plays);
  follow(doc);
  const first = [...new Set([...places.sync(doc).files, ...(layout ? [layout] : [])])];
  on(0, first.length);
  return {
    ready: readAll(first, (done) => on(done, first.length)),
    sync: (next, hidden) => {
      const posed = follow(next), synced = take(places.sync(next, hidden));
      return (posed && take(places.repose(MANI))) || synced;
    },
    cull,
    pending: () => waiting.now,
    pick: (ray) => places.pick(ray, (group) => !groupOf(group).visible),
    corners: (layer, row) => places.corners(layer, row),
    footprints: () => places.footprints(),
    drawnRows: () => places.drawnRows(),
    animate: (ms) => {
      let changed = moving.step(ms) && take(places.repose(MANI));
      // Every frame: nothing is made for it (no list of the ones that play, no key).
      for (const v of vanis.values()) if (plays(v) && vaniStepped(v.clock, ms, v.frames.milliseconds, v.frames.frames.length)) (showFrame(v, v.clock.frame), (changed = true));
      return changed;
    },
    rest: () => {
      let changed = moving.restart() && take(places.repose(MANI));
      for (const v of vanis.values()) {
        if (v.clock.frame !== 0) (showFrame(v, 0), (changed = true));
        v.clock = frameClock();
      }
      return changed;
    },
    moving: () => {
      // The buildings counted are the ones in the picture, of all the map's MANI rows: a row that is hidden, names no
      // building or motion that reads, or is given no place by its motion is not one of them.
      const buildings = places.drawn(MANI, (file) => !!read.get(file)?.length), vertex = playing().length;
      // Being read: the rows whose motion is asked for and not answered, and those placed whose building is not read yet.
      const reading = moving.naming(asking) + places.drawn(MANI, (file) => !read.has(file));
      return { buildings, named: rows, reading, vertex, any: moving.moves() || vertex > 0 };
    },
  };
}

/** `b` as its places leave it: its meshes made once its file's `parts` are read, given its matrices (a new buffer when they
 *  grew) and its count. */
function drawBatch(b: Batch, parts: Part[] | null | undefined, drawn: Map<string, Drawn>, groupOf: (name: string) => THREE.Group, places: Places): void {
  let d = drawn.get(b.key);
  if (!d && parts?.length) {
    const at = new THREE.InstancedBufferAttribute(b.matrices, 16).setUsage(THREE.DynamicDrawUsage);
    d = { at, cut: null, meshes: parts.map((p) => new THREE.InstancedMesh(p.geometry, p.material, 0)) };
    // What a view sees of them is worked out here (liveModels `cull`), an instance at a time: three.js would ask one
    // ball around them all, which a batch spread over the map is never outside of.
    // A batch stands where its group does and never moves itself (its instances do): three.js has nothing to work
    // out for it before each picture, which it would do for every one of a map's couple of thousand batches.
    for (const mesh of d.meshes) ((mesh.instanceMatrix = at), (mesh.frustumCulled = false), (mesh.matrixAutoUpdate = false), groupOf(b.group).add(mesh));
    drawn.set(b.key, d);
  } else if (d && d.at.array !== b.matrices) {
    // They grew: the old buffers are freed on the graphics card (`freeMatrices`), the new one uploaded whole. The meshes
    // go on being drawn, with what the renderer keeps for them made again.
    freeMatrices(d);
    d.at = new THREE.InstancedBufferAttribute(b.matrices, 16).setUsage(THREE.DynamicDrawUsage);
    for (const mesh of d.meshes) mesh.instanceMatrix = d.at;
  } else if (d && b.from <= b.to) {
    // One range waits to be uploaded, grown to hold this change too: the renderer clears it only when it draws the
    // batch, and a batch that is switched off or out of sight while it moves would gather a range a frame.
    const start = b.from * 16, end = (b.to + 1) * 16, waiting = d.at.updateRanges[0];
    if (waiting) {
      const from = Math.min(waiting.start, start);
      [waiting.start, waiting.count] = [from, Math.max(waiting.start + waiting.count, end) - from];
    } else d.at.addUpdateRange(start, end - start);
    d.at.needsUpdate = true;
  }
  places.taken(b);
  // All of them until the next view is asked (`cull`), which every drawing of the picture does first.
  for (const mesh of d?.meshes ?? []) ((mesh.instanceMatrix = d!.at), (mesh.count = b.owners.length), (mesh.visible = true));
}

