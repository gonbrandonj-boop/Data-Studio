// A server map's monsters and NPCs with the models their own tables give them in the client, each look read once and drawn at
// every place it stands (in the first frame of its first clip). One far from the camera has no model; its dot or pin stays.

import { invoke } from "@tauri-apps/api/core";
import * as THREE from "three";
import { errorMessage, type ModelInfo } from "../../lib/api";
import { mapsApi, type CreatureLook } from "../../lib/legacy/mapsApi";
import { partsOf, skins, some, type Own } from "./clientScene";
import { standing } from "./clientModels";

/** A model is drawn up to this many times its own size from the camera. */
const REACH = 150;
/** The camera moves this far before it is asked again who is near. */
const STEP = 4;
/** Looks read at once. */
const AT_ONCE = 4;

/** One that stands on the map: its look's key (a monster's mob id, an NPC's type << 16 | id), where and which way. */
export interface Standing { key: number; at: [number, number, number]; angle: number; npc: boolean }

/** Those that draw the same look. */
interface Like { all: Standing[]; matrices: Float32Array; near: THREE.InstancedBufferAttribute; meshes: THREE.InstancedMesh[]; reach: number }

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

  /** `eye`: the camera's place, read before each picture. */
  constructor(private eye: THREE.Vector3) {}

  /** Reads the looks of `monsters` and `npcs` from the client `archiveId` and draws them, `on` after each. Gives how many looks
   *  were found of how many asked, and what did not open. */
  async load(archiveId: number, monsters: Standing[], npcs: Standing[], own: Own, stop: AbortSignal, on: () => void): Promise<{ found: number; total: number; problems: string[] }> {
    const ids = (list: Standing[]) => [...new Set(list.map((s) => s.key))];
    const [monsterIds, npcIds] = [ids(monsters), ids(npcs)];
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
        this.likes.set(key, { all, matrices, near, meshes, reach });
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
    for (const { all, matrices, near, meshes, reach } of this.likes.values()) {
      let count = 0;
      all.forEach(({ at: [x, y, z], npc }, i) => {
        if (shown && (npc ? this.kinds.npcs : this.kinds.monsters) && (x - this.eye.x) ** 2 + (y - this.eye.y) ** 2 + (z + this.eye.z) ** 2 < reach ** 2) near.array.set(matrices.subarray(i * 16, i * 16 + 16), count++ * 16);
      });
      near.needsUpdate = true;
      for (const mesh of meshes) [mesh.count, mesh.visible] = [count, count > 0];
    }
  }

  dispose() {
    this.group.removeFromParent();
    for (const { meshes } of this.likes.values()) meshes.forEach((m) => m.dispose());
    this.likes.clear();
  }
}
