// The Place panel's thumbnails: a model drawn by the studio's own model renderer (clientScene `partsOf`, as the map
// draws it) once, small, into one shared offscreen canvas, and kept as a picture by the file's SHA-256 for the rest of
// the session. Drawn only when asked (a thumbnail shown), a few at a time.

import * as THREE from "three";
import { libraryApi } from "../../../lib/legacy/libraryApi";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import { owner, partsOf, skins } from "../clientScene";

/** A thumbnail's side, in pixels. */
export const THUMB = 72;
/** Models drawn at once. */
const AT_ONCE = 2;

/** Pictures by file hash; null: the model does not draw. */
const kept = new Map<string, Promise<string | null>>();
/** Hashes by client and entry, so a file is hashed once. */
const hashes = new Map<string, Promise<string | null>>();

let renderer: THREE.WebGLRenderer | null = null;
let running = 0;
const waiting: (() => void)[] = [];

async function inTurn<T>(job: () => Promise<T>): Promise<T> {
  if (running >= AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  running++;
  try {
    return await job();
  } finally {
    running--;
    waiting.shift()?.();
  }
}

function rendererOf(): THREE.WebGLRenderer {
  if (!renderer) {
    renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
    renderer.setSize(THUMB, THUMB, false);
    renderer.setPixelRatio(1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
  }
  return renderer;
}

/** Draws model `entry` of client `archiveId` and gives its picture as a data URL; null when it has no shape. */
async function draw(archiveId: number, entry: number): Promise<string | null> {
  const { own, free } = owner();
  try {
    const info = (await modelsApi.open(archiveId, entry)).info;
    const parts = await partsOf(info, skins(own, () => undefined), own);
    if (!parts.length) return null;
    const scene = new THREE.Scene(), group = new THREE.Group();
    for (const p of parts) group.add(new THREE.Mesh(p.geometry, p.material));
    scene.add(group, new THREE.AmbientLight(0xffffff, 1.4), new THREE.DirectionalLight(0xffffff, 1.6));
    const box = new THREE.Box3().setFromObject(group);
    if (box.isEmpty()) return null;
    const centre = box.getCenter(new THREE.Vector3()), size = box.getSize(new THREE.Vector3()).length() || 1;
    const camera = new THREE.PerspectiveCamera(35, 1, size / 100, size * 10);
    // From the front, a little above and to the side, as the map's models stand.
    camera.position.copy(centre).add(new THREE.Vector3(0.75, 0.55, 1).normalize().multiplyScalar(size * 1.25));
    camera.lookAt(centre);
    const r = rendererOf();
    r.setClearColor(0x000000, 0);
    r.render(scene, camera);
    return r.domElement.toDataURL("image/png");
  } finally {
    free();
  }
}

/** The picture of model `entry` of client `archiveId`, kept by its file's hash; null when it does not draw. */
export function thumbnail(archiveId: number, entry: number): Promise<string | null> {
  const at = `${archiveId}:${entry}`;
  let hash = hashes.get(at);
  if (!hash) {
    hash = libraryApi.hashes(archiveId, [entry]).then((h) => h[0] ?? null, () => null);
    hashes.set(at, hash);
  }
  return hash.then((sha) => {
    if (!sha) return null;
    let picture = kept.get(sha);
    if (!picture) {
      picture = inTurn(() => draw(archiveId, entry)).catch(() => null);
      kept.set(sha, picture);
    }
    return picture;
  });
}

/** Forgets the hashes of client `archiveId` (its files changed); the pictures stay, kept by hash. */
export function forgetHashes(archiveId: number): void {
  for (const k of [...hashes.keys()]) if (k.startsWith(`${archiveId}:`)) hashes.delete(k);
}
