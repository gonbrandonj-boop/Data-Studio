// The stage EffectPlay.tsx plays an effect on. It reads an effect's textures and meshes and draws the emitters of effectMath.ts with them.
// shortcut: no ground projection and none of the game's newer glow; a glow of the game's own needs its renderer.

import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { api, type ModelInfo } from "../lib/api";
import { modelsApi } from "../lib/legacy/modelsApi";
import type { ViewTexture } from "../components/ModelViewport";
import { fill } from "./effectBuffers.ts";
import { LONGEST, MOST_PARTS, MOST_VERTICES, Play, broken, isLong, lengthOf, playedOf, shapeOf, type Basis, type EffectMesh, type EftRecord, type Part } from "./effectMath.ts";

/** What the player reads of an emitter's summary (`RecordSummary`, eft.rs). */
export interface Summary {
  mesh: number | null;
  textureFrames: (number | null)[];
  blend: { drawnAs: [string, string] | null };
  depthWrite: boolean;
  record: EftRecord;
}
export interface Sequence {
  name: { text?: string };
  entries: { effectId: number; time: number }[];
}

const FACTOR: Record<string, THREE.BlendingDstFactor | THREE.BlendingSrcFactor> = {
  ZERO: THREE.ZeroFactor,
  ONE: THREE.OneFactor,
  SRCCOLOR: THREE.SrcColorFactor,
  INVSRCCOLOR: THREE.OneMinusSrcColorFactor,
  SRCALPHA: THREE.SrcAlphaFactor,
  INVSRCALPHA: THREE.OneMinusSrcAlphaFactor,
  DESTALPHA: THREE.DstAlphaFactor,
  INVDESTALPHA: THREE.OneMinusDstAlphaFactor,
  DESTCOLOR: THREE.DstColorFactor,
  INVDESTCOLOR: THREE.OneMinusDstColorFactor,
  SRCALPHASAT: THREE.SrcAlphaSaturateFactor,
};
const CAMERA: Basis = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
/** Dark in both themes: most effects only add light. */
const DARK = 0x16161b;
/** The most a long way takes of one screen frame, in ms. */
const BUSY = 12;

/** A `.3DE` as its document gives it, each frame by itself; null once nobody waits for it. */
async function readMesh(archiveId: number, entry: number, live: () => boolean): Promise<EffectMesh | null> {
  const info = await modelsApi.effect(archiveId, entry);
  try {
    const keys = info.effectFrames?.length ? info.effectFrames : [0];
    const frames: EffectMesh["frames"] = [];
    let indices: ArrayLike<number> = [];
    for (const key of keys) {
      if (!live()) return null;
      const [mesh] = await api.modelFrame(info.modelId, key);
      if (!mesh) continue;
      frames.push({ key, positions: mesh.positions.map((v, i) => (i % 3 === 2 ? -v : v)), uvs: mesh.uvs ?? new Float32Array((mesh.positions.length / 3) * 2) });
      indices = mesh.indices;
    }
    return { frames, indices };
  } finally {
    void api.modelClose(info.modelId).catch(() => undefined);
  }
}

type Picture = Pick<ViewTexture, "width" | "height" | "rgba">;

export interface Files {
  textures: Map<number, Picture>;
  meshes: Map<number, EffectMesh>;
  missing: string[];
}

export async function readFiles(info: ModelInfo, records: Summary[], live: () => boolean): Promise<Files> {
  const out: Files = { textures: new Map(), meshes: new Map(), missing: [] };
  const named = (slots: (number | null)[]) => [...new Set(slots)].filter((s): s is number => s !== null);
  for (const slot of named(records.flatMap((r) => r.textureFrames))) {
    if (!live()) return out;
    try {
      if (!info.textures[slot]?.resolved) throw new Error("not found");
      out.textures.set(slot, await api.modelTexture(info.modelId, slot));
    } catch {
      out.missing.push(info.textures[slot]?.name ?? `texture ${slot}`);
    }
  }
  for (const slot of named(records.map((r) => r.mesh))) {
    if (!live()) return out;
    const at = info.meshRefs[slot]?.resolved;
    try {
      if (!at) throw new Error("not found");
      const mesh = await readMesh(at.archiveId, at.entry, live);
      if (mesh) out.meshes.set(slot, mesh);
    } catch {
      out.missing.push(info.meshRefs[slot]?.name ?? `mesh ${slot}`);
    }
  }
  return out;
}

/** An emitter with what draws it. */
type DrawnPart = Part & { summary: Summary; files: Files };

/** The emitters of sequence `at`, each from its time on; without one, all of them at once. `hidden`: the emitters
 *  (by their number in the file) left out of the picture. */
export function partsOf(records: Summary[], sequence: Sequence | undefined, files: Files, hidden?: ReadonlySet<number>): DrawnPart[] {
  const entries = playedOf(sequence ? sequence.entries : records.map((_, effectId) => ({ effectId, time: 0 })), hidden);
  return entries.slice(0, MOST_PARTS).flatMap(({ effectId, time }) => {
    const summary = records[effectId];
    return summary ? [{ summary, files, record: summary.record, delay: time, mesh: (summary.mesh !== null && files.meshes.get(summary.mesh)) || null }] : [];
  });
}

/** What the window says of `parts` that the picture does not show as the file has it. */
export function notesOf(parts: DrawnPart[], asked: number): string[] {
  const out: string[] = [];
  if (isLong(parts)) out.push(`It goes on for longer than ${LONGEST} seconds: only the first ${LONGEST} are shown.`);
  if (asked > MOST_PARTS) out.push(`It has ${asked} emitters: only the first ${MOST_PARTS} are shown.`);
  const bad = parts.filter((p) => broken(p.record)).length;
  if (bad) out.push(`${bad} of its emitters hold numbers that are none: pictures of theirs may be missing.`);
  return out;
}

/** A picture on the graphics card: row 0 is at v = 0, as in the game. */
function mapOf(picture: Picture, wrap: THREE.Wrapping): THREE.DataTexture {
  const map = new THREE.DataTexture(picture.rgba, picture.width, picture.height);
  map.wrapS = map.wrapT = wrap;
  map.magFilter = THREE.LinearFilter;
  map.minFilter = THREE.LinearMipmapLinearFilter;
  map.generateMipmaps = true;
  map.needsUpdate = true;
  return map;
}

/** The drawing: one mesh an emitter, in the file's order, filled anew for each picture and each turn of the camera. */
export class Stage {
  private readonly renderer = new THREE.WebGLRenderer({ antialias: true });
  private readonly scene = new THREE.Scene();
  private readonly camera = new THREE.PerspectiveCamera(45, 1, 0.01, 10000);
  private readonly controls: OrbitControls;
  private readonly grid = new THREE.GridHelper(2, 20, 0x3a3a42, 0x24242a);
  private readonly sizes: ResizeObserver;
  /** Of each picture as it is, and mirrored. */
  private readonly maps = new Map<Picture, (THREE.DataTexture | undefined)[]>();
  private readonly white = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1);
  private play: Play | null = null;
  private parts: DrawnPart[] = [];
  private meshes: THREE.Mesh<THREE.BufferGeometry, THREE.MeshBasicMaterial>[] = [];
  private asked = 0;
  private readonly onCut: () => void;

  /** `onCut`: pictures are left out, as the effect has more than are drawn at once. */
  constructor(host: HTMLElement, label: string, onCut: () => void) {
    this.onCut = onCut;
    this.white.needsUpdate = true;
    // The game blends the file's own numbers: no light curve before or after.
    this.renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    this.renderer.setPixelRatio(window.devicePixelRatio || 1);
    this.renderer.setClearColor(new THREE.Color().setHex(DARK, THREE.LinearSRGBColorSpace), 1);
    this.renderer.domElement.style.display = "block";
    this.renderer.domElement.setAttribute("role", "img");
    this.renderer.domElement.setAttribute("aria-label", label);
    host.appendChild(this.renderer.domElement);
    this.scene.add(this.grid);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.addEventListener("change", this.paint);
    this.sizes = new ResizeObserver(() => {
      if (!host.clientWidth || !host.clientHeight) return;
      this.renderer.setPixelRatio(window.devicePixelRatio || 1); // the screen's scale may have changed with the size
      this.renderer.setSize(host.clientWidth, host.clientHeight);
      this.camera.aspect = host.clientWidth / host.clientHeight;
      this.camera.updateProjectionMatrix();
      this.paint();
    });
    this.sizes.observe(host);
  }

  /** Shows `parts` from their start, the camera on them unless it `stays`. */
  show(parts: DrawnPart[], stays = false) {
    this.clear();
    this.play = new Play(parts);
    this.parts = parts;
    this.meshes = parts.map(({ summary, mesh, record }, i) => {
      const [src, dst] = summary.blend.drawnAs ?? ["ZERO", "ONE"]; // the game leaves out a blend it has not
      const material = new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, side: THREE.DoubleSide, toneMapped: false, depthWrite: summary.depthWrite && mesh !== null && record.meshAnimation === 0 });
      material.forceSinglePass = true;
      material.blending = THREE.CustomBlending;
      material.blendSrc = FACTOR[src]!;
      material.blendDst = FACTOR[dst] as THREE.BlendingDstFactor;
      const shown = new THREE.Mesh(new THREE.BufferGeometry(), material);
      shown.renderOrder = i;
      shown.frustumCulled = false;
      this.scene.add(shown);
      return shown;
    });
    if (stays) this.paint();
    else this.fit();
  }

  /** Goes to `at`; a long way is gone a part a screen frame, so the window never waits for it, and no further than
   *  `live` says. */
  async to(at: number, live: () => boolean) {
    const { play } = this;
    while (play && this.play === play && live()) {
      const until = performance.now() + BUSY;
      let there = false;
      while (!(there = play.to(at, 5)) && performance.now() < until);
      if (there) return this.paint();
      await new Promise(requestAnimationFrame);
    }
  }

  /** The camera where everything of the first seconds is in sight. */
  fit() {
    const box = new THREE.Box3();
    this.reach(box);
    if (box.isEmpty()) box.set(new THREE.Vector3(-1, -1, -1), new THREE.Vector3(1, 1, 1));
    const middle = box.getCenter(new THREE.Vector3());
    const radius = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 0.01);
    const far = radius / Math.sin((this.camera.fov * Math.PI) / 360);
    this.camera.near = far / 1000;
    this.camera.far = far * 100;
    this.camera.position.copy(middle).add(new THREE.Vector3(0.4, 0.35, 1).normalize().multiplyScalar(far));
    this.camera.updateProjectionMatrix();
    this.grid.scale.setScalar(radius);
    this.grid.position.set(middle.x, 0, middle.z);
    this.controls.target.copy(middle);
    this.controls.update();
    this.paint();
  }

  private reach(box: THREE.Box3) {
    if (!this.play) return;
    const ahead = new Play(this.play.parts);
    const until = performance.now() + 20 * BUSY;
    for (let at = 0.1; performance.now() < until && at <= Math.min(5, lengthOf(ahead.parts)); at += 0.1) {
      ahead.to(at);
      for (const e of ahead.emitters) {
        const { positions } = shapeOf(e, CAMERA);
        for (let i = 0; i < positions.length; i += 3) box.expandByPoint(new THREE.Vector3(positions[i], positions[i + 1], -positions[i + 2]!));
      }
    }
  }

  /** Once a screen frame, however often it is asked. */
  private readonly paint = () => {
    this.asked ||= requestAnimationFrame(() => {
      this.asked = 0;
      this.draw();
    });
  };

  private draw() {
    this.camera.updateMatrixWorld();
    const m = this.camera.matrixWorld.elements;
    // The game's space has z the other way round; a three.js camera looks down its own -z.
    const camera: Basis = [[m[0]!, m[1]!, -m[2]!], [m[4]!, m[5]!, -m[6]!], [-m[8]!, -m[9]!, m[10]!]];
    let room = MOST_VERTICES;
    let cut = this.play?.cut ?? false;
    this.play?.emitters.forEach((emitter, i) => {
      const mesh = this.meshes[i]!;
      const { summary, files } = this.parts[i]!;
      const shape = shapeOf(emitter, camera, room);
      room -= shape.cost;
      cut ||= shape.cut;
      mesh.visible = shape.indices.length > 0 && summary.blend.drawnAs !== null;
      if (!mesh.visible) return;
      mesh.geometry = fill(mesh.geometry, shape);
      mesh.material.map = this.map(files, summary.textureFrames[emitter.frame] ?? null, emitter.record.alternateUv !== 0);
    });
    if (cut) this.onCut();
    this.renderer.render(this.scene, this.camera);
  }

  /** A texture that is not there is white, as the game's renderer draws it. */
  private map(files: Files, slot: number | null, mirrored: boolean): THREE.DataTexture {
    const picture = slot === null ? undefined : files.textures.get(slot);
    if (!picture) return this.white;
    const kept = this.maps.get(picture) ?? [];
    this.maps.set(picture, kept);
    return (kept[Number(mirrored)] ??= mapOf(picture, mirrored ? THREE.MirroredRepeatWrapping : THREE.RepeatWrapping));
  }

  private clear() {
    for (const mesh of this.meshes) {
      this.scene.remove(mesh);
      mesh.geometry.dispose();
      mesh.material.dispose();
    }
    for (const map of [...this.maps.values()].flat()) map?.dispose();
    this.maps.clear();
    this.meshes = [];
    this.play = null;
  }

  dispose() {
    cancelAnimationFrame(this.asked);
    this.asked = -1; // nothing asks again
    this.sizes.disconnect();
    this.controls.dispose();
    this.clear();
    this.white.dispose();
    this.grid.dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss(); // browsers hold few live pictures
    this.renderer.domElement.remove();
  }
}
