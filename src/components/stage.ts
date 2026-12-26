// The record editor's 3D stage: its light, floor and framing, from the approved design (design/interfaces/src/stage.js).
// Its numbers are for a model 2 units high; here models keep their real size, so the light and the floor grow with them.

import * as THREE from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { AS_LIT, litAs, type Studio } from "./stageStudio.ts";

const LOOK = {
  light: { key: "#ffffff", keyI: 3.1, rim: "#ffffff", rimI: 2.2, rim2: "#ffe9df", rim2I: 1.6, env: 1, exposure: 1.22, shadow: 0.2 },
  dark: { key: "#ffffff", keyI: 3, rim: "#ffffff", rimI: 4, rim2: "#8fbaf5", rim2I: 3, env: 0.85, exposure: 1.2, shadow: 0.42 },
};

/** The stage camera's field of view, in degrees. */
export const FOV = 28;

type Size = { x: number; y: number; z: number };
/** Shields are stored lying on their back; a low, wide monster stands on its legs. */
const isFlat = (s: Size, held: boolean): boolean => held && s.y < Math.min(s.x, s.z) / 2;

/** How steeply the camera looks down: its height for each step back. */
export const riseOf = (size: Size, held: boolean): number => (isFlat(size, held) ? 1.4 : 0.09);

/** An angle brought into -π to π: a model that turned by itself has gone round many times, and the turntable says
 *  how far it stands from where a fit put it. Half a turn stays on the side it was reached from. */
export const halfTurns = (radians: number): number => {
  const once = ((radians + Math.PI) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI) - Math.PI;
  return once === -Math.PI && radians > 0 ? Math.PI : once;
};

/** How far the camera stands so that the model stays whole while it turns. */
export function distanceOf(size: Size, aspect: number, held: boolean): number {
  const half = Math.tan((FOV * Math.PI) / 360);
  const across = Math.hypot(size.x, size.z) / 2;
  const room = isFlat(size, held) ? Math.min(aspect, 1) : aspect; // from above it is as high as it is wide
  return Math.max((size.y * 0.6) / half + across, Math.hypot(across / half / room, across));
}

/** Where the floor is under a model that reaches from `low` to `high`: a flying one keeps its height over it, a part on its own (hair) stands on it. */
export const groundOf = (low: number, high: number): number => (low > 0 && low < high - low ? 0 : low);

/** The part of a picture this wide that is not see-through; null when nothing is drawn. */
export function drawnBox(rgba: Uint8ClampedArray, width: number): { x: number; y: number; w: number; h: number } | null {
  let left = width, right = -1, top = Infinity, bottom = -1;
  for (let i = 3, at = 0; i < rgba.length; i += 4, at++) {
    if (rgba[i]! < 6) continue;
    const x = at % width, y = (at - x) / width;
    left = Math.min(left, x), right = Math.max(right, x), top = Math.min(top, y), bottom = y;
  }
  return right < 0 ? null : { x: left, y: top, w: right - left + 1, h: bottom - top + 1 };
}

export interface StageLight {
  /** `studio`: how the lamps are arranged and how bright the picture is (stageStudio.ts); left out, the stage's own. */
  setLook: (theme: "light" | "dark", studio?: Studio) => void;
  /** Puts the floor at `at`, for a model of this size. */
  place: (at: THREE.Vector3, size: THREE.Vector3) => void;
  dispose: () => void;
}

/** `afloat`: what is drawn stands in the air (a model's parts drawn apart), and no floor takes its shadow. */
export function stageLight(renderer: THREE.WebGLRenderer, scene: THREE.Scene, afloat = false): StageLight {
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.shadowMap.enabled = true;
  const maker = new THREE.PMREMGenerator(renderer);
  const room = new RoomEnvironment();
  const environment = maker.fromScene(room, 0.04);
  room.dispose();
  maker.dispose();
  scene.environment = environment.texture;

  const rig = new THREE.Group();
  const lamp = (x: number, y: number, z: number) => {
    const l = new THREE.DirectionalLight();
    l.position.set(x, y, z);
    rig.add(l, l.target);
    return l;
  };
  const key = lamp(2.5, 4.5, 4), rim = lamp(-3.5, 2.5, -3.5), rim2 = lamp(4, 1.5, -3);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.radius = 7;
  const floor = new THREE.Mesh(new THREE.CircleGeometry(6, 64), new THREE.ShadowMaterial());
  floor.rotation.x = -Math.PI / 2;
  floor.receiveShadow = true;
  floor.visible = !afloat;
  rig.add(floor);
  scene.add(rig);

  return {
    setLook: (theme, studio = AS_LIT) => {
      const l = litAs(LOOK[theme], studio);
      key.color.set(l.key);
      key.intensity = l.keyI;
      rim.color.set(l.rim);
      rim.intensity = l.rimI;
      rim2.color.set(l.rim2);
      rim2.intensity = l.rim2I;
      scene.environmentIntensity = l.env;
      renderer.toneMappingExposure = l.exposure;
      floor.material.opacity = l.shadow;
      rig.rotation.y = Number.isFinite(studio.turn) ? ((studio.turn ?? 0) * Math.PI) / 180 : 0;
    },
    place: (at, size) => {
      const k = Math.max(size.y, size.x * 0.8, size.z * 0.62, 1e-3) / 2;
      rig.position.copy(at);
      rig.scale.setScalar(k);
      // A shadow's camera does not follow its group's scale.
      Object.assign(key.shadow.camera, { left: -3 * k, right: 3 * k, top: 3 * k, bottom: -3 * k, near: 0.5 * k, far: 16 * k });
      key.shadow.camera.updateProjectionMatrix();
      key.shadow.normalBias = 0.03 * k;
    },
    dispose: () => {
      environment.dispose();
      key.dispose();
      floor.geometry.dispose();
      floor.material.dispose();
    },
  };
}
