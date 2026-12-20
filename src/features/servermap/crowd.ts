// A server map's monsters and NPCs with the models their own tables give them in the client, each look read once and drawn at
// every place it stands (in the first frame of its first clip). One far from the camera has no model; its dot or pin stays.
// A monster drawn with its model has no dot over it: the page is told who they are after each count (`onModels`).
// While the page plays animations (`animate`), a look that is near stands in its standing clip: the game's own poses of
// it (the clip sampled at whole frames, 30 a second), kept once for all who share the look. That is a preview, not the
// game's picture: there every creature keeps its own time, blends into a clip and now and then plays another one.

import { invoke } from "@tauri-apps/api/core";
import * as THREE from "three";
import { errorMessage, type ModelInfo } from "../../lib/api";
import { mapsApi, type CreatureLook } from "../../lib/legacy/mapsApi";
import { modelsApi, type ClipPoses } from "../../lib/legacy/modelsApi";
import { MOST_POSES, poseAt, type Kept } from "./anim/frames";
import { partsOf, skins, some, type Own, type Part } from "./clientScene";
import { standing } from "./clientModels";

/** A model is drawn up to this many times its own size from the camera. */
const REACH = 150;
/** The camera moves this far before it is asked again who is near. */
const STEP = 4;
/** Looks read at once. */
const AT_ONCE = 4;
/** The most bytes of poses kept for one map: a look asked after that stands still. */
const MOST_POSE_BYTES = 256 << 20;

/** One that stands on the map: its look's key (a monster's mob id, an NPC's type << 16 | id), where and which way. */
export interface Standing { key: number; at: [number, number, number]; angle: number; npc: boolean }

/** Those that draw the same look. */
interface Like {
  all: Standing[];
  matrices: Float32Array;
  near: THREE.InstancedBufferAttribute;
  meshes: THREE.InstancedMesh[];
  reach: number;
  look: CreatureLook;
  parts: Part[];
  /** How many of them are drawn with the model now. */
  count: number;
  /** Its standing clip's poses once they are read; `asked`: they were asked for (once). `pose`: the one shown. */
  poses: ClipPoses | null;
  /** What `poseAt` asks of them, made once they are read and not for each frame. */
  kept?: Kept;
  asked: boolean;
  pose: number;
}

/** What of a map's monsters and NPCs moves: the looks whose standing clip is kept, and those that stand still because
 *  the kept poses are as many as a map keeps. */
export interface CrowdMotion { playing: number; left: number; failed: readonly string[] }

/** Opens a look's parts, posed in the first frame of its clip when it has one. */
async function openLook(archiveId: number, look: CreatureLook): Promise<ModelInfo> {
  const info = await invoke<ModelInfo>("legacy_model_open_parts", { archiveId, parts: look.parts });
  if (look.clip)
    await invoke<number>("legacy_model_pose_parts", { modelId: info.modelId, archiveId, parts: look.parts, clip: look.clip, seconds: 0, worn: false }).catch(() => undefined);
  return info;
}

/** The longest side of an opened model's box, in steps. */
const sizeOf = (info: ModelInfo) => (info.bounds ? Math.max(...info.bounds[1].map((v, i) => v - info.bounds![0][i]!)) : 2);

export class Crowd {
  group = new THREE.Group();
  private likes = new Map<string, Like>();
  private last = new THREE.Vector3(Infinity, 0, 0);
  private shown = true;
  /** Which of them are drawn: the monsters, the NPCs. */
  private kinds = { monsters: true, npcs: true };
  /** Told, each time who is near was counted anew, the places of those drawn with a model then. */
  onModels: ((places: ReadonlySet<Standing["at"]>) => void) | null = null;
  /** The client the looks are read from and when to stop, as `load` was given them. */
  private from: { archiveId: number; stop: AbortSignal } | null = null;
  /** Seconds the standing clips have played. */
  private seconds = 0;
  /** The looks whose poses are asked for, one at a time; the bytes kept so far; the looks left still for their size. */
  private queue: Like[] = [];
  private reading = false;
  private kept = 0;
  private left = 0;
  /** The standing clips that did not read, each with why: those looks stand still, and the page says so. */
  private failed: string[] = [];

  /** `eye`: the camera's place, read before each picture. */
  constructor(private eye: THREE.Vector3) {}

  /** Reads the looks of `monsters` and `npcs` from the client `archiveId` and draws them, `on` after each. Gives how many looks
   *  were found of how many asked, and what did not open. */
  async load(archiveId: number, monsters: Standing[], npcs: Standing[], own: Own, stop: AbortSignal, on: () => void): Promise<{ found: number; total: number; problems: string[] }> {
    const ids = (list: Standing[]) => [...new Set(list.map((s) => s.key))];
    const [monsterIds, npcIds] = [ids(monsters), ids(npcs)];
    this.from = { archiveId, stop };
    const looks = await mapsApi.creatures(archiveId, monsterIds, npcIds);
    stop.throwIfAborted();
    const problems = [...looks.problems], byKey = new Map<string, { look: CreatureLook; all: Standing[] }>();
    const gather = (list: Standing[], keys: number[], found: (CreatureLook | null)[]) => {
      const lookOf = new Map(keys.map((k, i) => [k, found[i] ?? null]));
      for (const s of list) {
        const look = lookOf.get(s.key);
        if (!look) continue;
        const key = JSON.stringify(look), had = byKey.get(key) ?? { look, all: [] };
        had.all.push(s);
        byKey.set(key, had);
      }
    };
    gather(monsters, monsterIds, looks.monsters);
    gather(npcs, npcIds, looks.npcs);
    const skin = skins(own, (file, why) => problems.push(why === undefined ? `${file} is not in this client` : `${file}: ${errorMessage(why)}`));
    await some([...byKey], AT_ONCE, stop, async ([key, { look, all }]) => {
      try {
        const info = await openLook(archiveId, look), reach = REACH * sizeOf(info), parts = await partsOf(info, skin, own);
        stop.throwIfAborted();
        const matrices = new Float32Array(all.flatMap((s) => standing(s.at, s.angle))), near = new THREE.InstancedBufferAttribute(new Float32Array(matrices.length), 16);
        const meshes = parts.map(({ geometry, material }) => {
          const mesh = new THREE.InstancedMesh(geometry, material, 0);
          mesh.instanceMatrix = near;
          mesh.frustumCulled = false; // they are all over the map
          return mesh;
        });
        this.likes.set(key, { all, matrices, near, meshes, reach, look, parts, count: 0, poses: null, asked: false, pose: 0 });
        if (meshes.length) this.group.add(...meshes);
        this.last.x = Infinity;
      } catch (e) {
        if (stop.aborted) throw e;
        problems.push(errorMessage(e));
      }
      on();
    });
    const total = monsterIds.length + npcIds.length, found = looks.monsters.filter(Boolean).length + looks.npcs.filter(Boolean).length;
    return { found, total, problems: [...new Set(problems)] };
  }

  /** Draws the monsters, the NPCs, or neither, from the next picture on. */
  showKinds(monsters: boolean, npcs: boolean) {
    this.kinds = { monsters, npcs };
    this.last.x = Infinity;
  }

  /** Before each picture: who is near has its model. `shown` false (the game view): none. */
  update(shown: boolean) {
    if (shown === this.shown && this.eye.distanceToSquared(this.last) < STEP ** 2) return;
    this.last.copy(this.eye);
    this.shown = shown;
    const modelled = new Set<Standing["at"]>();
    for (const like of this.likes.values()) {
      const { all, matrices, near, meshes, reach } = like;
      let count = 0;
      all.forEach(({ at, npc }, i) => {
        const [x, y, z] = at;
        if (!shown || !(npc ? this.kinds.npcs : this.kinds.monsters) || (x - this.eye.x) ** 2 + (y - this.eye.y) ** 2 + (z + this.eye.z) ** 2 >= reach ** 2) return;
        near.array.set(matrices.subarray(i * 16, i * 16 + 16), count++ * 16);
        if (meshes.length) modelled.add(at);
      });
      near.needsUpdate = true;
      like.count = count;
      for (const mesh of meshes) [mesh.count, mesh.visible] = [count, count > 0];
    }
    this.onModels?.(modelled);
  }

  /** A frame of `ms` milliseconds has passed: every look that is drawn shows the pose its standing clip is at (the game
   *  plays 30 frames a second, anim/frames.ts). A look drawn for the first time has its poses read behind it. True when
   *  the picture changed. */
  animate(ms: number): boolean {
    this.seconds += Math.max(0, ms) / 1000;
    let changed = false;
    for (const like of this.likes.values()) {
      if (like.count === 0 || !like.look.clip) continue;
      if (!like.poses) {
        if (!like.asked) ((like.asked = true), this.queue.push(like), void this.read());
        continue;
      }
      const pose = poseAt(this.seconds, (like.kept ??= { count: like.poses.poses.length, step: like.poses.step, frames: like.poses.frames }));
      if (pose !== like.pose) (this.show(like, pose), (changed = true));
    }
    return changed;
  }

  /** Every look stands in the first frame of its clip again. True when the picture changed. */
  rest(): boolean {
    this.seconds = 0;
    let changed = false;
    for (const like of this.likes.values()) if (like.poses && like.pose !== 0) (this.show(like, 0), (changed = true));
    return changed;
  }

  /** What moves of them, of what is read so far. */
  moving(): CrowdMotion {
    return { playing: [...this.likes.values()].filter((l) => l.poses).length, left: this.left, failed: this.failed };
  }

  /** Pose `pose` of `like` on its parts. A mesh the file stores without normals keeps the ones the picture made for it. */
  private show(like: Like, pose: number) {
    like.pose = pose;
    for (const part of like.parts) {
      const from = like.poses?.poses[pose]?.[part.mesh], position = part.geometry.getAttribute("position"), normal = part.geometry.getAttribute("normal");
      if (!from || from.positions.length !== position.array.length) continue;
      (position.array as Float32Array).set(from.positions);
      position.needsUpdate = true;
      if (normal && from.normals.length === normal.array.length && from.normals.some((v) => v !== 0)) ((normal.array as Float32Array).set(from.normals), (normal.needsUpdate = true));
    }
  }

  /** Reads the poses of the looks in the queue, one look at a time. A clip of one pose, or one that does not read, leaves
   *  its look as it stands. */
  private async read() {
    if (this.reading || !this.from) return;
    this.reading = true;
    const { archiveId, stop } = this.from;
    for (let like = this.queue.shift(); like && !stop.aborted; like = this.queue.shift()) {
      if (this.kept >= MOST_POSE_BYTES) {
        this.left++;
        continue;
      }
      try {
        const poses = await modelsApi.clipPoses(archiveId, like.look.parts, like.look.clip!, MOST_POSES);
        if (stop.aborted || poses.poses.length < 2) continue;
        like.poses = poses;
        like.kept = undefined;
        this.kept += poses.poses.reduce((sum, pose) => sum + pose.reduce((n, mesh) => n + mesh.positions.byteLength + mesh.normals.byteLength, 0), 0);
      } catch (e) {
        // It stands as it was opened, and the page says which clip did not read and why.
        const why = `${like.look.clip}: ${errorMessage(e)}`;
        if (!stop.aborted && !this.failed.includes(why)) this.failed = [...this.failed, why];
      }
    }
    this.reading = false;
  }

  dispose() {
    this.group.removeFromParent();
    for (const { meshes } of this.likes.values()) meshes.forEach((m) => m.dispose());
    this.likes.clear();
  }
}
