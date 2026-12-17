// A three.js viewport for read-only model and effect previews: orbit camera fitted to the model, textured or
// shaded meshes, wireframe, grid and axes. Geometry arrives already converted to three.js's right-handed space.

import { useEffect, useRef, useState } from "react";
import { Pause, RotateCw } from "lucide-react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { alphaCut } from "./alphaCut";
import { put } from "./meshBuffers.ts";
import { distanceOf, drawnBox, FOV, groundOf, riseOf, stageLight, type StageLight } from "./stage.ts";
import { useTheme } from "../lib/useTheme.ts";

export interface ViewTexture {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
  /** The texture has transparent texels: cut them out (alpha test), as the client draws alpha-tested parts. */
  alpha: boolean;
}

export interface ViewMesh {
  name: string;
  /** This mesh's own alpha byte, before the model's. */
  alphaMode?: number;
  positions: Float32Array;
  normals?: Float32Array | null;
  uvs?: Float32Array | null;
  indices: Uint32Array;
  /** Shows its texture as it is, without light. */
  unlit?: boolean;
  texture?: ViewTexture | null;
}

/** Frees a mesh's GPU resources, including a texture held aside while texturing is off. */
function disposeMesh(o: THREE.Object3D) {
  if (!(o instanceof THREE.Mesh)) return;
  o.geometry.dispose();
  const m = o.material as THREE.MeshStandardMaterial;
  const held = m.userData.map as THREE.Texture | null | undefined;
  held?.dispose();
  if (m.map && m.map !== held) m.map.dispose();
  m.dispose();
}

export interface ViewOptions {
  wireframe: boolean;
  grid: boolean;
  textured: boolean;
  /** Draw both faces (some effect meshes are single-sided cards). */
  doubleSided: boolean;
}

export interface ViewportHandle {
  fit: () => void;
  /** What is shown now as a WebP picture (a data URL) whose longer side is at most `size`, see-through around a stage's model and cut to it; null without one. */
  snapshot: (size: number) => string | null;
}

const NONE: ReadonlySet<number> = new Set();

const BACKDROP = {
  dark: { clear: 0x0c0c0f, grid: 0x3a3a42, gridFine: 0x24242a, gold: 0xe2bf76 },
  light: { clear: 0xdfe6e5, grid: 0x8a9694, gridFine: 0xc3cccc, gold: 0x8f5d00 },
};
const currentLook = (): keyof typeof BACKDROP => (document.documentElement.classList.contains("light") ? "light" : "dark");
/** A full turn in 40 seconds. */
const TURN = (Math.PI * 2) / 40;
const UP = new THREE.Vector3(0, 1, 0);
const mayTurn = () => !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const makeGrid = (look: (typeof BACKDROP)["dark"]) => new THREE.GridHelper(10, 20, look.grid, look.gridFine);

export function ModelViewport({
  meshes,
  options,
  handle,
  selected,
  hidden = NONE,
  overlay = null,
  fitKey,
  alphaMode,
  stage = false,
  turned = 0,
  held = false,
  zoom = true,
}: {
  meshes: ViewMesh[];
  options: ViewOptions;
  handle?: React.RefObject<ViewportHandle | null>;
  /** Index of a highlighted mesh, or null. */
  selected?: number | null;
  /** Indices of meshes hidden from the parts list (kept apart from the geometry, so hiding one rebuilds nothing). */
  hidden?: ReadonlySet<number>;
  /** Line segments drawn over the model (pairs of xyz points), e.g. a skeleton. */
  overlay?: Float32Array | null;
  /** The camera is fitted when this changes (not on every animation frame); without it, whenever geometry is rebuilt. */
  fitKey?: string;
  /** The item record's alpha byte, when a record opened the model: the client's alpha rule, [`alphaCut`]. */
  alphaMode?: number;
  /** The record editor's stage (read once): lit like a studio (stage.ts), what is behind the canvas shows through, and the model turns
   *  slowly. A press on it stops that; the button starts it again, and so does a double click unless Windows asks for less motion. */
  stage?: boolean;
  /** How far a stage's model is turned when the camera is fitted, in radians. */
  turned?: number;
  /** A stage's model is a weapon or a shield, not a body. */
  held?: boolean;
  /** Off (read once): the wheel scrolls the page. */
  zoom?: boolean;
}) {
  const host = useRef<HTMLDivElement>(null);
  const ctx = useRef<{
    renderer: THREE.WebGLRenderer;
    scene: THREE.Scene;
    camera: THREE.PerspectiveCamera;
    controls: OrbitControls;
    root: THREE.Group;
    /** The stage's light; its model turns by `angle` round the upright line through `middle`. */
    light: StageLight | null;
    middle: THREE.Vector3;
    angle: number;
    turning: boolean;
    grid: THREE.GridHelper;
    axes: THREE.AxesHelper;
    lines: THREE.LineSegments;
    frame: number;
    dirty: boolean;
  } | null>(null);
  const [turning, setTurning] = useState(() => stage && mayTurn());

  // One renderer per viewport.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: stage });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, stage ? 2 : Infinity));
    renderer.setClearColor(BACKDROP[currentLook()].clear, stage ? 0 : 1);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    el.appendChild(renderer.domElement);
    renderer.domElement.style.display = "block";
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(stage ? FOV : 45, 1, 0.01, 10000);
    camera.position.set(3, 2, 3);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.12;
    controls.enableZoom = zoom;
    renderer.domElement.addEventListener("pointerdown", () => setTurning(false)); // not the wheel
    const light = stage ? stageLight(renderer, scene) : null;
    if (!light) {
      scene.add(new THREE.HemisphereLight(0xf2efe8, 0x2a2a30, 1.6));
      const sun = new THREE.DirectionalLight(0xffffff, 1.4);
      sun.position.set(3, 6, 4);
      scene.add(sun);
    }
    const root = new THREE.Group();
    scene.add(root);
    const grid = makeGrid(BACKDROP[currentLook()]);
    scene.add(grid);
    const axes = new THREE.AxesHelper(1);
    scene.add(axes);
    const lines = new THREE.LineSegments(
      new THREE.BufferGeometry(),
      new THREE.LineBasicMaterial({ color: BACKDROP[currentLook()].gold, depthTest: false, transparent: true, opacity: 0.95 }),
    );
    lines.renderOrder = 10;
    lines.visible = false;
    scene.add(lines);
    const state = { renderer, scene, camera, controls, root, light, middle: new THREE.Vector3(), angle: 0, turning: false, grid, axes, lines, frame: 0, dirty: true };
    ctx.current = state;
    controls.addEventListener("change", () => {
      state.dirty = true;
    });
    const resize = () => {
      const w = el.clientWidth;
      const h = el.clientHeight;
      if (w === 0 || h === 0) return;
      renderer.setSize(w, h);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      state.dirty = true;
    };
    const ro = new ResizeObserver(resize);
    ro.observe(el);
    resize();
    let last = performance.now();
    const loop = () => {
      state.frame = requestAnimationFrame(loop);
      const now = performance.now();
      controls.update();
      if (state.turning && root.children.length > 0) turnTo(state.angle + (Math.min(now - last, 100) / 1000) * TURN); // no jump after a pause
      last = now;
      if (state.dirty) {
        state.dirty = false;
        renderer.render(scene, camera);
      }
    };
    loop();
    return () => {
      cancelAnimationFrame(state.frame);
      ro.disconnect();
      controls.dispose();
      root.traverse(disposeMesh);
      light?.dispose();
      state.grid.geometry.dispose();
      (state.grid.material as THREE.Material).dispose();
      axes.dispose();
      lines.geometry.dispose();
      (lines.material as THREE.Material).dispose();
      renderer.dispose();
      // Release the WebGL context now: each tab switch mounts a new viewport, and browsers cap live contexts.
      renderer.forceContextLoss();
      renderer.domElement.remove();
      ctx.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (ctx.current) ctx.current.turning = turning;
  }, [turning]);

  // A theme change repaints the live scene: no rebuild, no new camera.
  const [theme] = useTheme();
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    const look = BACKDROP[theme];
    c.light?.setLook(theme);
    c.renderer.setClearColor(look.clear, stage ? 0 : 1);
    const next = makeGrid(look);
    next.scale.copy(c.grid.scale);
    next.position.copy(c.grid.position);
    next.visible = c.grid.visible;
    c.scene.remove(c.grid);
    c.grid.geometry.dispose();
    (c.grid.material as THREE.Material).dispose();
    c.scene.add(next);
    c.grid = next;
    (c.lines.material as THREE.LineBasicMaterial).color.set(look.gold);
    c.root.children.forEach(applyMaterial); // the selected part's tint
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [theme]);

  function turnTo(angle: number) {
    const c = ctx.current;
    if (!c) return;
    c.angle = angle;
    c.root.rotation.y = angle;
    c.root.position.copy(c.middle).negate().applyAxisAngle(UP, angle).add(c.middle);
    c.dirty = true;
  }

  const fit = () => {
    const c = ctx.current;
    if (!c) return;
    turnTo(0); // measured as it is stored
    c.root.updateMatrixWorld();
    // Frame the visible parts only.
    const box = new THREE.Box3();
    for (const o of c.root.children) if (o.visible) box.expandByObject(o);
    if (box.isEmpty() && c.lines.visible) box.expandByObject(c.lines);
    if (box.isEmpty()) return;
    if (stage) box.min.y = groundOf(box.min.y, box.max.y);
    const size = box.getSize(new THREE.Vector3());
    const center = box.getCenter(new THREE.Vector3());
    const radius = Math.max(size.length() / 2, 1e-3);
    const dist = stage ? distanceOf(size, c.camera.aspect, held) : radius / Math.sin((c.camera.fov * Math.PI) / 360);
    c.camera.near = dist / 1000;
    c.camera.far = dist * 100;
    c.camera.position.copy(center).add((stage ? new THREE.Vector3(0, riseOf(size, held), 1) : new THREE.Vector3(0.6, 0.45, 0.9)).normalize().multiplyScalar(dist));
    c.camera.updateProjectionMatrix();
    c.controls.target.copy(center);
    c.controls.update();
    // Grid at the model's feet, scaled to it.
    const step = Math.pow(10, Math.floor(Math.log10(radius)));
    c.grid.scale.setScalar(Math.max(radius * 0.4, step * 0.1));
    c.grid.position.set(center.x, box.min.y, center.z);
    c.axes.scale.setScalar(radius * 0.5);
    c.axes.position.set(box.min.x, box.min.y, box.min.z);
    if (c.light) {
      c.middle.set(center.x, 0, center.z);
      c.light.place(c.grid.position, size);
      turnTo(turned);
    }
    c.dirty = true;
  };
  const snapshot = (size: number) => {
    const c = ctx.current;
    const from = c?.renderer.domElement;
    const picture = document.createElement("canvas");
    const paint = picture.getContext("2d", { willReadFrequently: true });
    if (!c || !from || !paint || c.root.children.length === 0 || c.renderer.getContext().isContextLost()) return null;
    const draw = (x: number, y: number, w: number, h: number, most: number) => {
      const by = Math.min(1, most / Math.max(w, h));
      picture.width = Math.max(1, Math.round(w * by));
      picture.height = Math.max(1, Math.round(h * by));
      paint.imageSmoothingQuality = "high";
      paint.drawImage(from, x, y, w, h, 0, 0, picture.width, picture.height);
    };
    c.renderer.render(c.scene, c.camera); // the canvas can only be read in the tick that drew it
    draw(0, 0, from.width, from.height, 300); // what is drawn is looked for on a small copy
    const box = drawnBox(paint.getImageData(0, 0, picture.width, picture.height).data, picture.width);
    if (!box) return null;
    const across = from.width / picture.width, down = from.height / picture.height;
    draw(box.x * across, box.y * down, box.w * across, box.h * down, size);
    return picture.toDataURL("image/webp");
  };
  if (handle) handle.current = { fit, snapshot };

  const look = useRef({ options, selected, alphaMode });
  look.current = { options, selected, alphaMode };
  function applyMaterial(o: THREE.Object3D, i: number) {
    if (!(o instanceof THREE.Mesh)) return;
    const { options: opt, selected: sel, alphaMode: mode } = look.current;
    const mat = o.material as THREE.MeshStandardMaterial | THREE.MeshBasicMaterial;
    const map = mat.userData.map as THREE.DataTexture | null;
    mat.map = opt.textured ? map : null;
    mat.color.set(opt.textured && map ? 0xffffff : 0xd8d2c4);
    mat.alphaTest = opt.textured && map ? alphaCut((mat.userData.alphaMode as number | undefined) ?? mode, mat.userData.alpha === true) : 0;
    mat.wireframe = opt.wireframe;
    mat.side = opt.doubleSided ? THREE.DoubleSide : THREE.FrontSide;
    if (mat instanceof THREE.MeshStandardMaterial) mat.emissive.set(sel === i ? 0x3a2c10 : 0x000000);
    else if (sel === i) mat.color.set(BACKDROP[currentLook()].gold); // no light to add: tinted instead
    mat.needsUpdate = true;
  }

  // Geometry: rebuilt when the meshes change, or updated in place when only vertex data changed (animation frames:
  // same meshes, same textures, same buffer sizes), so playback re-uploads no textures.
  const shown = useRef<ViewMesh[] | null>(null);
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    const prev = shown.current;
    shown.current = meshes;
    const sameShape =
      prev !== null &&
      prev !== meshes &&
      prev.length === meshes.length &&
      c.root.children.length === meshes.length &&
      meshes.every((m, i) => prev[i]!.texture === m.texture && prev[i]!.positions.length === m.positions.length);
    if (sameShape) {
      c.root.children.forEach((o, i) => {
        if (!(o instanceof THREE.Mesh)) return;
        const m = meshes[i]!;
        const g = o.geometry as THREE.BufferGeometry;
        put(g, "position", m.positions, 3);
        if (m.normals && m.normals.length === m.positions.length) put(g, "normal", m.normals, 3);
        else g.computeVertexNormals();
        if (m.uvs && m.uvs.length / 2 === m.positions.length / 3) put(g, "uv", m.uvs, 2);
        put(g, "index", m.indices, 1);
        g.computeBoundingBox();
        g.computeBoundingSphere();
      });
      c.dirty = true;
      return;
    }
    for (const child of [...c.root.children]) {
      c.root.remove(child);
      disposeMesh(child);
    }
    const maps = new Map<ViewTexture, THREE.DataTexture>(); // one picture on several meshes is one on the graphics card
    meshes.forEach((m, i) => {
      const g = new THREE.BufferGeometry();
      put(g, "position", m.positions, 3);
      if (m.normals && m.normals.length === m.positions.length) put(g, "normal", m.normals, 3);
      if (m.uvs && m.uvs.length / 2 === m.positions.length / 3) put(g, "uv", m.uvs, 2);
      put(g, "index", m.indices, 1);
      if (!g.getAttribute("normal")) g.computeVertexNormals();
      g.computeBoundingSphere();
      let map = (m.texture && maps.get(m.texture)) ?? null;
      if (m.texture && !map) {
        // Row 0 of the texture is sampled at v = 0, which is the client's (Direct3D) convention: no flip.
        map = new THREE.DataTexture(m.texture.rgba, m.texture.width, m.texture.height, THREE.RGBAFormat);
        map.colorSpace = THREE.SRGBColorSpace;
        map.wrapS = THREE.RepeatWrapping;
        map.wrapT = THREE.RepeatWrapping;
        map.magFilter = THREE.LinearFilter;
        map.minFilter = THREE.LinearMipmapLinearFilter;
        map.generateMipmaps = true;
        map.needsUpdate = true;
        maps.set(m.texture, map);
      }
      const mat = m.unlit ? new THREE.MeshBasicMaterial({ toneMapped: false }) : new THREE.MeshStandardMaterial({ color: 0xd8d2c4, roughness: 0.85, metalness: 0.0 });
      mat.userData.map = map;
      mat.userData.alpha = m.texture?.alpha ?? false;
      mat.userData.alphaMode = m.alphaMode;
      const mesh = new THREE.Mesh(g, mat);
      mesh.name = m.name;
      mesh.userData.index = i;
      mesh.visible = !hidden.has(i);
      mesh.castShadow = mesh.receiveShadow = stage;
      applyMaterial(mesh, i);
      c.root.add(mesh);
    });
    if (fitKey === undefined) fit();
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [meshes]);

  // Overlay lines.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    if (overlay && overlay.length >= 6) {
      put(c.lines.geometry, "position", overlay, 3);
      c.lines.geometry.computeBoundingBox();
      c.lines.geometry.computeBoundingSphere();
      c.lines.visible = true;
    } else {
      c.lines.visible = false;
    }
    c.dirty = true;
  }, [overlay]);

  // Fit when the fit key changes (after the geometry and overlay above are in place).
  useEffect(() => {
    if (fitKey !== undefined) fit();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitKey]);

  // Display options and selection: material state only, applied to every mesh (and to new meshes as they are built).
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    c.root.children.forEach((o, i) => applyMaterial(o, i));
    c.grid.visible = options.grid;
    c.axes.visible = options.grid;
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [options, selected, alphaMode]);

  // Visibility from the parts list.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    c.root.children.forEach((o, i) => {
      o.visible = !hidden.has(i);
    });
    c.dirty = true;
  }, [hidden]);

  if (!stage) return <div ref={host} tabIndex={-1} className="h-full min-h-0 w-full outline-none" onDoubleClick={fit} />;
  const label = turning ? "Stop turning the model" : "Keep the model turning";
  return (
    <div className="relative h-full min-h-0 w-full">
      <div ref={host} className="h-full w-full" onDoubleClick={() => (fit(), setTurning(mayTurn()))} />
      <button type="button" aria-label={label} title={label} onClick={() => setTurning(!turning)} className="studio-hud absolute right-4 bottom-4 grid size-8 place-items-center rounded-full text-text-1 transition-colors hover:border-gold hover:text-gold">
        {turning ? <Pause className="size-3.5" aria-hidden /> : <RotateCw className="size-3.5" aria-hidden />}
      </button>
    </div>
  );
}
