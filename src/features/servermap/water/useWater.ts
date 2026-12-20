// A map's water and air on its 3D page: the layout its .wld names read from the client (waterApi.ts), drawn in the
// Studio picture as the Episode 6 game draws it (water.ts: one quad at height 0, the layout's frames in turn, its
// colour, its repeat) with what the tab's edits set in it, and the preview of the map's fog, sky and clouds. What is
// shown is kept here, so it stays while the window is closed. Only the draft is edited (WaterPanel.tsx); nothing here
// writes a file.
//
// The quad, the frames' time, the fog's colour and the clouds' heights are the game's own (cited in water.ts). The
// sky's dome is a preview: its texture is the one the game loads, its shape here is a plain half sphere.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import { errorMessage } from "../../../lib/api";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { waterApi, type Picture, type WaterInfo } from "../../../lib/legacy/waterApi.ts";
import type { WorldDoc } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import { CLOUD_HEIGHTS, CLOUD_REACH, CLOUD_REPEATS, fogHex, fogOf, frameAt, INTERVAL_SPEED, nameAsRead, skyPath, waterColour, waterNamed, waterPath, waterQuad, waterRepeats, waterShown, type FogShown } from "./water.ts";

/** The largest side of a frame and of a sky picture asked for. */
const FRAME_SIDE = 256, SKY_SIDE = 1024;
/** The shortest time between two pictures of the animation, in milliseconds. */
const SOONEST = 16;
/** The picture's own empty colour (MapStage's), the fog's when neither the picture nor the file gives one. */
const NO_FOG_COLOUR = 0xb3cce6;
/** The dome's radius, as a part of how far the camera sees. */
const DOME = 0.9;
/** What is shown of the map's water and air: the editor's own choices, saved in no file. */
export interface AirShown { water: boolean; animate: boolean; fog: FogShown; sky: boolean }
const SHOWN: AirShown = { water: true, animate: true, fog: "off", sky: true };

function textureOf(p: Picture, repeat: boolean): THREE.DataTexture {
  const t = new THREE.DataTexture(p.rgba, p.width, p.height);
  t.wrapS = t.wrapT = repeat ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping;
  t.colorSpace = THREE.SRGBColorSpace;
  t.minFilter = THREE.LinearMipmapLinearFilter;
  t.magFilter = THREE.LinearFilter;
  t.generateMipmaps = true;
  t.anisotropy = 8;
  t.needsUpdate = true;
  return t;
}

/** The game's water quad for a field `size` steps a side, in three.js's space (z negated): its corners' uv run from 0
 *  at the near corner to `repeats` at the far one. */
function quadOf(size: number, repeats: number): THREE.BufferGeometry {
  const { from, to } = waterQuad(size);
  const corners = [[from, from, 0, 0], [from, to, 0, repeats], [to, from, repeats, 0], [to, to, repeats, repeats]] as const;
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(corners.flatMap(([x, z]) => [x, 0, -z])), 3));
  g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(corners.flatMap(([, , u, v]) => [u, v])), 2));
  g.setIndex([0, 1, 2, 2, 1, 3]);
  return g;
}

/** Something drawn that follows the camera of each picture: `place` puts it before it is drawn. */
function following<T extends THREE.Mesh>(mesh: T, place: (camera: THREE.Camera) => void): T {
  mesh.frustumCulled = false;
  mesh.onBeforeRender = (_r, _s, camera) => (place(camera), mesh.updateMatrixWorld(true));
  return mesh;
}

interface Read { key: string; info: WaterInfo }
interface Frames { key: string; pictures: (Picture | null)[]; missing: string[] }
interface Sky { key: string; pictures: (Picture | null)[]; missing: string[] }

export function useWater({ archiveId, entry, file, doc, draft, read, handle, map, ready, files }: {
  archiveId: number | null;
  /** The client's world\<n>.wld: its entry, the file as read, and the same with the tab's edits. */
  entry: number | null;
  file: WorldDoc | null;
  doc: WorldDoc | null;
  draft: MapDraft | null;
  /** The SHA-256 the file was read with: edits begun on another reading are not drawn. */
  read: string;
  handle: React.RefObject<StageHandle | null>;
  map: ClientMap | null;
  ready: boolean;
  /** Counts the client's files changing: the layout is read again. */
  files: unknown;
}) {
  const ops = useMemo(() => (!draft || (draft.base && draft.base !== read) ? [] : draft.ops), [draft, read]);
  const field = !!file?.field;
  const named = useMemo(() => waterNamed(file?.water ?? "", ops), [file, ops]);
  /** The layout read: the one the map names, or the one its unsaved own layout is a copy of. */
  const asked = field ? (named.origin ?? named.name) : "";
  const [got, setGot] = useState<Read | null>(null), [problem, setProblem] = useState<string | null>(null), [reading, setReading] = useState(false);
  const key = `${archiveId}|${entry}|${asked}`;
  useEffect(() => {
    if (archiveId === null || entry === null || !file) return void (setGot(null), setProblem(null), setReading(false));
    let live = true; // the latest answer wins
    setReading(true);
    (async (): Promise<Read> => ({ key, info: await waterApi.info(archiveId, entry, asked) }))().then(
      (r) => live && (setGot(r), setProblem(null), setReading(false)),
      (e: unknown) => live && (setGot(null), setReading(false), setProblem(`The map's water could not be read: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, !file, files]);
  const now = got?.key === key ? got : null;
  const info = now?.info ?? null;
  /** The layout's settings as the tab's edits leave them; null until it is read. */
  const settings = useMemo(() => waterShown(named, info), [named, info]);
  const tile = settings?.tile ?? named.tile ?? info?.tile ?? null;

  // The frames' pictures, by the names the game reads them under, as the tab's edits leave the frames.
  const names = useMemo(() => (settings?.frames ?? []).map(nameAsRead), [settings]);
  const framesKey = `${archiveId}|${JSON.stringify(names)}`;
  const [drawn, setDrawn] = useState<Frames | null>(null);
  useEffect(() => {
    if (archiveId === null || !settings) return void setDrawn(null);
    let live = true; // the latest answer wins
    const named = names.map((f, i) => ({ f, i })).filter((x) => x.f);
    (named.length ? waterApi.pictures(archiveId, named.map((x) => waterPath(x.f)), FRAME_SIDE) : Promise.resolve({ pictures: [], missing: [] })).then(
      (got) => {
        const pictures: (Picture | null)[] = names.map(() => null);
        named.forEach((x, k) => (pictures[x.i] = got.pictures[k] ?? null));
        if (live) setDrawn({ key: framesKey, pictures, missing: got.missing });
      },
      (e: unknown) => live && setDrawn({ key: framesKey, pictures: names.map(() => null), missing: [`The water's frames could not be read: ${errorMessage(e)}`] }),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [framesKey, !settings, files]);
  const drawnNow = drawn?.key === framesKey ? drawn : null;

  const [shown, setShown] = useState<AirShown>(SHOWN);
  const set = useCallback((next: Partial<AirShown>) => setShown((was) => ({ ...was, ...next })), []);

  // The water, drawn as the game draws it, in the place of the map's plain plane.
  const size = doc?.extent ?? 0, colour = settings?.color ?? null, interval = settings?.interval ?? null, frames = drawnNow?.pictures ?? null;
  const water = useRef<{ mesh: THREE.Mesh; textures: (THREE.Texture | null)[] } | null>(null);
  useEffect(() => {
    const stage = handle.current, plain = map?.group.getObjectByName("water");
    // The map's plain plane stands in until the layout can be drawn, and is the map's own again when this ends.
    const see = (on: boolean) => (plain && (plain.visible = on), stage?.draw());
    const plainAgain = () => see(true);
    if (!stage || !map || !ready || !map.field || !frames || !tile || colour === null || !size) return (see(shown.water), plainAgain);
    see(false);
    if (!shown.water) return plainAgain;
    const textures = frames.map((p) => (p ? textureOf(p, true) : null));
    const { rgb, alpha } = waterColour(colour);
    // FOGENABLE is off for the water (0x456abe), and its alpha is the colour's times the texture's (0x5d0688).
    const material = new THREE.MeshBasicMaterial({ color: rgb, opacity: alpha, transparent: true, depthWrite: false, fog: false, side: THREE.DoubleSide, map: textures[0] ?? null });
    const geometry = quadOf(size, waterRepeats(size, tile));
    const mesh = new THREE.Mesh(geometry, material);
    mesh.name = "water layout";
    mesh.renderOrder = 1;
    mesh.visible = !!textures[0];
    map.group.add(mesh);
    water.current = { mesh, textures };
    stage.draw();
    return () => {
      water.current = null;
      mesh.removeFromParent();
      geometry.dispose();
      material.dispose();
      textures.forEach((t) => t?.dispose());
      if (plain) plain.visible = true;
      stage.draw();
    };
  }, [handle, map, ready, frames, tile, colour, size, shown.water]);

  // Its frames in turn, each for half the layout's interval, while the page is seen.
  const count = frames?.length ?? 0;
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !shown.animate || !shown.water || interval === null || count < 2 || !ready) return;
    const began = performance.now();
    let last = -1;
    const tick = () => {
      const w = water.current;
      if (!w || document.hidden) return;
      const frame = frameAt(performance.now() - began, interval, count);
      if (frame === last) return;
      last = frame;
      const texture = w.textures[frame] ?? null, material = w.mesh.material as THREE.MeshBasicMaterial;
      // A frame the client has no texture for draws nothing, as the game's does.
      w.mesh.visible = !!texture;
      // A material made without a texture is built for none: it is built again for its first one.
      if (texture) ((material.needsUpdate = !material.map), (material.map = texture));
      stage.draw();
    };
    const timer = window.setInterval(tick, Math.max(SOONEST, interval / INTERVAL_SPEED));
    return () => {
      window.clearInterval(timer);
      // The first frame again, as the sheet was made: not drawn when the client has no texture for it.
      const w = water.current, first = w?.textures[0] ?? null;
      if (w && first) (w.mesh.material as THREE.MeshBasicMaterial).map = first;
      if (w) w.mesh.visible = !!first;
      stage.draw();
    };
  }, [handle, map, ready, shown.animate, shown.water, interval, count, frames, tile, colour, size]);

  // The fog: the distances chosen, in the map's own fog colour.
  const fog = fogOf(shown.fog, doc?.fogStart ?? NaN, doc?.fogEnd ?? NaN), fogColour = doc?.colors[2] ? fogHex(doc.colors[2]) : null;
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || !ready || !fog) return;
    // A dungeon's picture has no air of its own: the preview's fog is the only one there, and goes with it.
    const scene = stage.scene, had = scene.fog, back = scene.background instanceof THREE.Color ? scene.background : null;
    // A file with no third colour fogs in the picture's own empty colour, never in black.
    const air = had instanceof THREE.Fog ? had : new THREE.Fog(back?.getHex() ?? NO_FOG_COLOUR, fog[0], fog[1]);
    const was = { air: air.color.getHex(), back: back?.getHex() ?? 0 };
    scene.fog = air;
    stage.mapFog = [fog[0], fog[1]];
    // Past the map's edge there is nothing to fog, so the empty picture takes the fog's colour too (the preview's own).
    if (fogColour !== null) (air.color.setHex(fogColour), back?.setHex(fogColour));
    stage.draw();
    return () => {
      stage.mapFog = null;
      air.color.setHex(was.air);
      back?.setHex(was.back);
      scene.fog = had;
      stage.draw();
    };
  }, [handle, map, ready, fog?.[0], fog?.[1], fogColour]); // eslint-disable-line react-hooks/exhaustive-deps

  // The sky's dome and its two cloud sheets.
  const skyNames = doc?.skyClouds ?? [], skyKey = `${archiveId}|${skyNames.join("|")}`;
  const [sky, setSky] = useState<Sky | null>(null);
  useEffect(() => {
    if (archiveId === null || !skyNames.some((n) => n)) return void setSky(null);
    let live = true;
    const named = skyNames.map((n, i) => ({ n, i })).filter((x) => x.n);
    waterApi.pictures(archiveId, named.map((x) => skyPath(x.n)), SKY_SIDE).then(
      (got) => {
        const pictures: (Picture | null)[] = skyNames.map(() => null);
        named.forEach((x, k) => (pictures[x.i] = got.pictures[k] ?? null));
        if (live) setSky({ key: skyKey, pictures, missing: got.missing });
      },
      (e: unknown) => live && setSky({ key: skyKey, pictures: skyNames.map(() => null), missing: [`The sky could not be read: ${errorMessage(e)}`] }),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [skyKey, files]);
  const skyNow = sky?.key === skyKey ? sky : null, skyPictures = skyNow?.pictures ?? null;
  useEffect(() => {
    const stage = handle.current;
    // The game draws no sky without a dome (0x57e133: the first name), and a dungeon's only when it names one.
    if (!stage || !map || !ready || !shown.sky || !skyPictures?.[0]) return;
    const made: { dispose: () => void }[] = [], root = new THREE.Group();
    const keep = <T extends { dispose: () => void }>(x: T) => (made.push(x), x);
    root.name = "sky";
    const far = () => stage.camera.far * DOME;
    const dome = following(
      new THREE.Mesh(
        keep(new THREE.SphereGeometry(1, 48, 16, 0, Math.PI * 2, 0, Math.PI / 2)),
        keep(new THREE.MeshBasicMaterial({ map: keep(textureOf(skyPictures[0], true)), side: THREE.BackSide, depthWrite: false, depthTest: false, fog: false })),
      ),
      // Only a view with a vanishing point has a sky around it.
      (camera) => (dome.position.copy(camera.position), dome.scale.setScalar(camera instanceof THREE.PerspectiveCamera ? far() : 0)),
    );
    dome.renderOrder = -20;
    root.add(dome);
    CLOUD_HEIGHTS.forEach((height, k) => {
      const picture = skyPictures[k + 1];
      if (!picture) return;
      const texture = keep(textureOf(picture, true));
      texture.repeat.setScalar(CLOUD_REPEATS);
      const sheet = following(
        new THREE.Mesh(
          keep(new THREE.PlaneGeometry(2 * CLOUD_REACH, 2 * CLOUD_REACH).rotateX(Math.PI / 2)),
          keep(new THREE.MeshBasicMaterial({ map: texture, transparent: true, depthWrite: false, fog: false, side: THREE.DoubleSide })),
        ),
        (camera) => (sheet.position.set(camera.position.x, height, camera.position.z), sheet.scale.setScalar(camera instanceof THREE.PerspectiveCamera ? 1 : 0)),
      );
      sheet.renderOrder = -19 + k;
      root.add(sheet);
    });
    map.group.add(root);
    stage.draw();
    return () => (root.removeFromParent(), made.forEach((x) => x.dispose()), stage.draw());
  }, [handle, map, ready, shown.sky, skyPictures]);

  return useMemo(
    () => ({
      field,
      /** The layout the tab's edits leave the map naming, and the own layout they made that is not saved yet. */
      named,
      /** What the client holds for the layout read (`named.origin ?? named.name`); null while it is read. */
      info,
      /** The layout's tile size, colour, frame time and frames as the tab's edits leave them; null until it is read. */
      settings,
      tile,
      frames,
      /** The frames and sky pictures the client does not have or does not read, one line each. */
      missing: [...(drawnNow?.missing ?? []), ...(skyNow?.missing ?? [])],
      sky: skyPictures,
      reading,
      problem,
      fog,
      fogColour,
      shown,
      set,
    }),
    [field, named, info, settings, tile, frames, drawnNow, skyNow, skyPictures, reading, problem, fog?.[0], fog?.[1], fogColour, shown, set], // eslint-disable-line react-hooks/exhaustive-deps
  );
}

export type WaterState = ReturnType<typeof useWater>;
