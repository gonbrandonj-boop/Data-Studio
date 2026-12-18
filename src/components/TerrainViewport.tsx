// A three.js viewport for world terrain: a height grid with optional vertex colours, overlays (boxes, lines, markers)
// and a water plane, all given in the client's coordinates.
//
// The client is left-handed (x right, y up, z forward: XMMatrixLookAtLH). Everything is
// kept in client coordinates under one parent group scaled (1, 1, -1); three.js flips the front face for a negative
// determinant, so the client's triangle order stays front-facing. Grid vertex (c, r) is (c·cell, y, r·cell) with
// triangles (a, c2, b) and (b, c2, d) per cell, the original grid's.
//
// The pointer readout marches the ray over the height grid on those same triangles instead of raycasting the mesh
// (a 1025 × 1025 field is two million triangles).
//
// The old-client map page's game view draws the game's picture under this canvas (`mode` "game"): the canvas
// then clears to nothing and draws its overlays only (seeThrough), and its camera goes to the game after each picture.
//
// The left drag orbits (OrbitControls); the right and middle buttons and the wheel fly, as on the world map page
// (flyCamera), and take the orbit's centre with them (flyOrbit).

import { useEffect, useRef } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { flyCamera } from "../features/gameview/flyCamera";
import { VIEW_FOV } from "../features/gameview/gameView";
import { flyOrbit, place } from "../features/gameview/flyOrbit";
import { seeThrough } from "../features/gameview/seeThrough";
import type { GameStage } from "../features/gameview/useGameView";

export interface TerrainGrid {
  /** Samples per axis. */
  side: number;
  /** World units between samples. */
  cell: number;
  /** Client x/z of sample (0, 0). */
  /** side × side heights (world y), row-major, row = z. */
  heights: Float32Array;
}

export interface TerrainLines {
  /** Pairs of client-space points (x, y, z, x, y, z, ...). */
  positions: Float32Array;
  color: number;
}

export interface TerrainMarkers {
  /** Client-space points. */
  positions: Float32Array;
  color: number;
  /** Size in pixels. */
  size?: number;
}

export interface TerrainWater {
  y: number;
  minX: number;
  maxX: number;
  minZ: number;
  maxZ: number;
}

interface TerrainOptions {
  wireframe: boolean;
  grid: boolean;
}

export interface TerrainHandle {
  fit: () => void;
  top: () => void;
  /** Draws a picture soon: after a change to `extra`. */
  draw: () => void;
}

export interface TerrainPick {
  x: number;
  y: number;
  z: number;
}

function heightColors(heights: Float32Array, out: Float32Array) {
  let min = Infinity;
  let max = -Infinity;
  for (const h of heights) {
    if (h < min) min = h;
    if (h > max) max = h;
  }
  const span = max - min || 1;
  // Low ground green-brown, high ground pale stone.
  const lo = [0.23, 0.29, 0.18];
  const mid = [0.45, 0.4, 0.3];
  const hi = [0.86, 0.84, 0.8];
  for (let i = 0; i < heights.length; i++) {
    const t = (heights[i]! - min) / span;
    const [a, b, k] = t < 0.5 ? [lo, mid, t * 2] : [mid, hi, (t - 0.5) * 2];
    out[i * 3] = a[0]! + (b[0]! - a[0]!) * k;
    out[i * 3 + 1] = a[1]! + (b[1]! - a[1]!) * k;
    out[i * 3 + 2] = a[2]! + (b[2]! - a[2]!) * k;
  }
}

function disposeObject(o: THREE.Object3D) {
  if (o instanceof THREE.Mesh || o instanceof THREE.LineSegments || o instanceof THREE.Points) {
    o.geometry.dispose();
    const m = o.material as THREE.Material | THREE.Material[];
    if (Array.isArray(m)) m.forEach((x) => x.dispose());
    else m.dispose();
  }
}

interface PickGrid {
  side: number;
  cell: number;
  heights: Float32Array;
  minY: number;
  maxY: number;
}

/** Height on the client's triangles (a, c2, b) / (b, c2, d) at local grid coordinates; null off the grid. */
function gridHeight(g: PickGrid, x: number, z: number): number | null {
  const fx0 = x / g.cell;
  const fz0 = z / g.cell;
  const last = g.side - 1;
  if (!(fx0 >= 0 && fz0 >= 0 && fx0 <= last && fz0 <= last)) return null;
  const c = Math.min(Math.floor(fx0), last - 1);
  const r = Math.min(Math.floor(fz0), last - 1);
  const fx = fx0 - c;
  const fz = fz0 - r;
  const h = g.heights;
  const a = h[r * g.side + c]!;
  const b = h[r * g.side + c + 1]!;
  const c2 = h[(r + 1) * g.side + c]!;
  const d = h[(r + 1) * g.side + c + 1]!;
  if (fx + fz <= 1) return a + fx * (b - a) + fz * (c2 - a);
  return d + (1 - fx) * (c2 - d) + (1 - fz) * (b - d);
}

/** The first point where a client-space ray goes below the height grid. */
function pickGrid(g: PickGrid, o: THREE.Vector3, d: THREE.Vector3): TerrainPick | null {
  const ext = (g.side - 1) * g.cell;
  const lo = [0, g.minY - 1, 0];
  const hi = [ext, g.maxY + 1, ext];
  const oa = [o.x, o.y, o.z];
  const da = [d.x, d.y, d.z];
  let t0 = 0;
  let t1 = Infinity;
  for (let k = 0; k < 3; k++) {
    if (Math.abs(da[k]!) < 1e-12) {
      if (oa[k]! < lo[k]! || oa[k]! > hi[k]!) return null;
      continue;
    }
    let a = (lo[k]! - oa[k]!) / da[k]!;
    let b = (hi[k]! - oa[k]!) / da[k]!;
    if (a > b) [a, b] = [b, a];
    t0 = Math.max(t0, a);
    t1 = Math.min(t1, b);
  }
  if (!(t1 > t0)) return null;
  const at = (t: number) => {
    const x = o.x + d.x * t;
    const z = o.z + d.z * t;
    const h = gridHeight(g, x, z);
    return h === null ? null : o.y + d.y * t - h;
  };
  const horizontal = Math.hypot(d.x, d.z) * (t1 - t0);
  const steps = Math.min(Math.max(Math.ceil(horizontal / (g.cell * 0.5)), 32), 16384);
  let prevT = t0;
  let prev = at(t0);
  for (let i = 1; i <= steps; i++) {
    const t = t0 + ((t1 - t0) * i) / steps;
    const v = at(t);
    if (prev !== null && v !== null && prev >= 0 && v < 0) {
      let a = prevT;
      let b = t;
      for (let k = 0; k < 24; k++) {
        const m = (a + b) / 2;
        const vm = at(m);
        if (vm !== null && vm >= 0) a = m;
        else b = m;
      }
      const tt = (a + b) / 2;
      const x = o.x + d.x * tt;
      const z = o.z + d.z * tt;
      return { x, y: gridHeight(g, x, z) ?? o.y + d.y * tt, z };
    }
    prev = v;
    prevT = t;
  }
  return null;
}

export function TerrainViewport({
  terrain,
  colors,
  lines = [],
  markers = [],
  water = null,
  options,
  handle,
  onPick,
  fitKey,
  stage,
  mode = "studio",
  onDrawn,
  field,
  groundLook,
  extra,
}: {
  terrain: TerrainGrid | null;
  /** Vertex colours (side × side × 3, 0..255); without them it is shaded by height. Updating them does not rebuild the mesh. */
  colors?: Uint8Array | null;
  lines?: TerrainLines[];
  markers?: TerrainMarkers[];
  water?: TerrainWater | null;
  options: TerrainOptions;
  handle?: React.RefObject<TerrainHandle | null>;
  /** Called with the client coordinates under the pointer (null when off the terrain). */
  onPick?: (p: TerrainPick | null) => void;
  /** The camera is fitted once per key, when there is first something to fit (without a key: on every change). */
  fitKey?: string;
  /** The game view's hold on the scene and camera. */
  stage?: React.RefObject<GameStage | null>;
  /** "game": the game's picture is under the canvas, which draws only the overlays over it. */
  mode?: "studio" | "game";
  /** After each picture, with the camera's place and the way it looks (three.js's space). */
  onDrawn?: (position: THREE.Vector3, direction: THREE.Vector3) => void;
  /** What Fit and Look straight down frame with no ground and no marker: the field the game view shows (three.js's
   *  space). */
  field?: { min: [number, number, number]; max: [number, number, number] } | null;
  /** Draws the ground with this instead of its colours (the caller frees it). */
  groundLook?: THREE.Material | null;
  /** More to draw, in three.js's space (client z negated); the caller frees it. */
  extra?: THREE.Object3D | null;
}) {
  const host = useRef<HTMLDivElement>(null);
  const ctx = useRef<{
    renderer: THREE.WebGLRenderer;
    scene: THREE.Scene;
    camera: THREE.PerspectiveCamera;
    controls: OrbitControls;
    /** Client space: scale (1, 1, -1). */
    client: THREE.Group;
    ground: THREE.Mesh | null;
    pick: PickGrid | null;
    overlays: THREE.Group;
    water: THREE.Mesh | null;
    grid: THREE.GridHelper;
    frame: number;
    dirty: boolean;
  } | null>(null);
  const pickRef = useRef(onPick);
  pickRef.current = onPick;
  const fitKeyRef = useRef(fitKey);
  fitKeyRef.current = fitKey;
  const modeRef = useRef(mode), drawnRef = useRef(onDrawn);
  modeRef.current = mode;
  drawnRef.current = onDrawn;
  const fieldRef = useRef(field);
  fieldRef.current = field;
  /** The key the camera was fitted for, and whether that fit measured the ground (a fit made on the markers alone,
   * before the grid arrived, is redone once when the ground appears). */
  const fitted = useRef<{ key: string; ground: boolean } | null>(null);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    // A new camera has fitted nothing yet (React's development double mount recreates it).
    fitted.current = null;
    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    renderer.setPixelRatio(window.devicePixelRatio || 1);
    renderer.setClearColor(0x0c0c0f, 1); // opaque, as without `alpha`; the game view clears to nothing (seeThrough)
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    const canvas = renderer.domElement;
    el.appendChild(canvas);
    canvas.style.display = "block";
    canvas.tabIndex = -1; // takes the keys while the right button is held; Tab passes it by
    canvas.role = "img";
    canvas.ariaLabel = "The map in 3D";
    canvas.style.outline = "none"; // no ring after a key: only a click or a look brings the focus here
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(VIEW_FOV, 1, 0.5, 100000);
    camera.rotation.order = "YXZ"; // flyCamera's
    camera.position.set(0, 500, 500);
    /** The camera's, over the ground; where there is none, over the lowest of what is shown. */
    const height = () => {
      const { x, y, z } = camera.position;
      return y - ((state.pick && gridHeight(state.pick, x, -z)) ?? Math.min(bounds()?.min.y ?? 0, y));
    };
    const fly = flyCamera(canvas, camera, height, () => follow());
    // The wheel is flyCamera's: OrbitControls, which hears it after this, must not zoom as well (a pinch of two fingers does).
    canvas.addEventListener("wheel", (e) => e.stopImmediatePropagation());
    const controls = new OrbitControls(camera, canvas);
    controls.mouseButtons = { LEFT: THREE.MOUSE.ROTATE, MIDDLE: null, RIGHT: null };
    const follow = flyOrbit(controls, camera, (from, way) => {
      const o = new THREE.Vector3(from.x, from.y, -from.z), p = state.pick && pickGrid(state.pick, o, new THREE.Vector3(way.x, way.y, -way.z));
      return p && o.distanceTo(p);
    });
    controls.enableDamping = true;
    controls.dampingFactor = 0.12;
    controls.screenSpacePanning = true;
    scene.add(new THREE.HemisphereLight(0xf2efe8, 0x2a2a30, 1.4));
    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(0.5, 1, 0.3);
    scene.add(sun);
    const client = new THREE.Group();
    client.scale.set(1, 1, -1);
    scene.add(client);
    const overlays = new THREE.Group();
    client.add(overlays);
    const grid = new THREE.GridHelper(1, 16, 0x3a3a42, 0x24242a);
    grid.visible = false;
    client.add(grid);
    const state: NonNullable<typeof ctx.current> = {
      renderer,
      scene,
      camera,
      controls,
      client,
      ground: null,
      pick: null,
      overlays,
      water: null,
      grid,
      frame: 0,
      dirty: true,
    };
    ctx.current = state;
    controls.addEventListener("change", () => {
      state.dirty = true;
    });
    if (stage) stage.current = { scene, camera, draw: () => void (state.dirty = true) };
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
    const ray = new THREE.Raycaster();
    const ndc = new THREE.Vector2();
    const inverse = new THREE.Matrix4();
    let pending = 0;
    let last: PointerEvent | null = null;
    const move = (e: PointerEvent) => {
      last = e;
      if (!pickRef.current || pending) return;
      pending = requestAnimationFrame(() => {
        pending = 0;
        const c = ctx.current;
        const ev = last;
        if (!c || !ev || !pickRef.current) return;
        if (!c.pick) {
          pickRef.current(null);
          return;
        }
        const r = renderer.domElement.getBoundingClientRect();
        ndc.set(((ev.clientX - r.left) / r.width) * 2 - 1, -((ev.clientY - r.top) / r.height) * 2 + 1);
        ray.setFromCamera(ndc, camera);
        c.client.updateMatrixWorld();
        inverse.copy(c.client.matrixWorld).invert();
        const o = ray.ray.origin.clone().applyMatrix4(inverse);
        const d = ray.ray.origin.clone().add(ray.ray.direction).applyMatrix4(inverse).sub(o);
        pickRef.current(pickGrid(c.pick, o, d));
      });
    };
    const leave = () => {
      last = null;
      pickRef.current?.(null);
    };
    renderer.domElement.addEventListener("pointermove", move);
    renderer.domElement.addEventListener("pointerleave", leave);
    const ahead = new THREE.Vector3();
    let before = 0;
    const loop = (now: number) => {
      state.frame = requestAnimationFrame(loop);
      const flying = fly.step(before ? Math.min(0.1, (now - before) / 1000) : 0);
      before = flying ? now : 0;
      if (flying) follow();
      controls.update();
      if (state.dirty) {
        state.dirty = false;
        const undo = modeRef.current === "game" ? seeThrough(renderer, state.ground, [state.water]) : null;
        renderer.render(scene, camera);
        undo?.();
        drawnRef.current?.(camera.position, camera.getWorldDirection(ahead));
      }
    };
    loop(0);
    return () => {
      cancelAnimationFrame(state.frame);
      fly.dispose();
      if (pending) cancelAnimationFrame(pending);
      renderer.domElement.removeEventListener("pointermove", move);
      renderer.domElement.removeEventListener("pointerleave", leave);
      ro.disconnect();
      controls.dispose();
      // Ground, overlays, water and the grid helper are all under the client group.
      client.traverse(disposeObject);
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
      ctx.current = null;
      if (stage) stage.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (ctx.current) ctx.current.dirty = true;
  }, [mode]);

  const bounds = () => {
    const c = ctx.current;
    if (!c) return null;
    // The client group's (1, 1, -1) scale must be in its world matrix before measuring its children.
    c.scene.updateMatrixWorld(true);
    const box = new THREE.Box3();
    if (c.ground) box.expandByObject(c.ground);
    else {
      // Without ground, the markers decide (large outlines such as audible ranges would zoom far out).
      for (const o of c.overlays.children) if (o instanceof THREE.Points) box.expandByObject(o);
      if (box.isEmpty()) box.expandByObject(c.overlays);
    }
    if (box.isEmpty() && fieldRef.current) box.set(new THREE.Vector3(...fieldRef.current.min), new THREE.Vector3(...fieldRef.current.max));
    return box.isEmpty() ? null : box;
  };

  const fit = () => {
    const c = ctx.current;
    const box = bounds();
    if (!c || !box) return;
    const size = box.getSize(new THREE.Vector3());
    const center = box.getCenter(new THREE.Vector3());
    const radius = Math.max(size.length() / 2, 1);
    const dist = radius / Math.sin((c.camera.fov * Math.PI) / 360);
    c.camera.near = dist / 2000;
    c.camera.far = dist * 20;
    // From the client's south-west, looking north-east and down (client +z is three -z).
    place(c.controls, new THREE.Vector3(-0.45, 0.75, 0.55).normalize().multiplyScalar(dist * 0.9).add(center), center);
    c.camera.updateProjectionMatrix();
    c.dirty = true;
  };

  const top = () => {
    const c = ctx.current;
    const box = bounds();
    if (!c || !box) return;
    const size = box.getSize(new THREE.Vector3());
    const center = box.getCenter(new THREE.Vector3());
    const half = Math.max(size.x, size.z) / 2;
    const dist = half / Math.tan((c.camera.fov * Math.PI) / 360) + box.max.y - center.y;
    // Straight down, client +x right and client +z up, as the minimap: a hair to the south
    // says which way is up, and the camera's own up stays y, so that a look from here has no roll.
    place(c.controls, new THREE.Vector3(center.x, center.y + dist * 1.05, center.z + 1e-3), center);
    c.camera.near = dist / 2000;
    c.camera.far = dist * 20;
    c.camera.updateProjectionMatrix();
    c.dirty = true;
  };
  if (handle) handle.current = { fit, top, draw: () => void (ctx.current && (ctx.current.dirty = true)) };

  /** Fits without a key on every change; with one, once per key when there is something to fit, and once more when
   * the ground first appears after a fit on the markers alone. */
  const autoFit = () => {
    const key = fitKeyRef.current;
    if (key === undefined) {
      fit();
      return;
    }
    const ground = ctx.current?.ground != null;
    const done = fitted.current;
    if ((done?.key === key && (done.ground || !ground)) || !bounds()) return;
    fitted.current = { key, ground };
    fit();
  };

  // Ground geometry (rebuilt only when the grid itself changes).
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    if (c.ground) {
      c.client.remove(c.ground);
      disposeObject(c.ground);
      c.ground = null;
      c.pick = null;
    }
    if (terrain && terrain.side >= 2 && terrain.heights.length === terrain.side * terrain.side) {
      const { side, cell } = terrain;
      const n = side * side;
      const positions = new Float32Array(n * 3);
      let minY = Infinity;
      let maxY = -Infinity;
      for (let r = 0; r < side; r++) {
        for (let col = 0; col < side; col++) {
          const i = r * side + col;
          const y = terrain.heights[i]!;
          positions[i * 3] = col * cell;
          positions[i * 3 + 1] = y;
          positions[i * 3 + 2] = r * cell;
          if (y < minY) minY = y;
          if (y > maxY) maxY = y;
        }
      }
      const cells = (side - 1) * (side - 1);
      const indices = new Uint32Array(cells * 6);
      let k = 0;
      for (let r = 0; r + 1 < side; r++) {
        for (let col = 0; col + 1 < side; col++) {
          const a = r * side + col;
          const b = a + 1;
          const c2 = a + side;
          const d = c2 + 1;
          indices[k++] = a;
          indices[k++] = c2;
          indices[k++] = b;
          indices[k++] = b;
          indices[k++] = c2;
          indices[k++] = d;
        }
      }
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(positions, 3));
      g.setIndex(new THREE.BufferAttribute(indices, 1));
      // Filled by the colour effect below.
      g.setAttribute("color", new THREE.BufferAttribute(new Float32Array(n * 3), 3));
      g.computeVertexNormals();
      g.computeBoundingBox();
      g.computeBoundingSphere();
      const mat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.95, metalness: 0, wireframe: options.wireframe });
      const mesh = new THREE.Mesh(g, mat);
      c.client.add(mesh);
      c.ground = mesh;
      c.pick = { side, cell, heights: terrain.heights, minY, maxY };
      const extent = (side - 1) * cell;
      c.grid.scale.setScalar(extent);
      c.grid.position.set(extent / 2, 0, extent / 2);
    }
    autoFit();
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [terrain?.heights, terrain?.side, terrain?.cell]);

  // Vertex colours (written into the existing attribute).
  const shownColors = colors ?? null;
  useEffect(() => {
    const c = ctx.current;
    if (!c || !c.ground || !terrain) return;
    const attr = c.ground.geometry.getAttribute("color") as THREE.BufferAttribute;
    const out = attr.array as Float32Array;
    const n = terrain.side * terrain.side;
    if (shownColors && shownColors.length === n * 3) {
      for (let i = 0; i < n * 3; i++) out[i] = shownColors[i]! / 255;
    } else {
      heightColors(terrain.heights, out);
    }
    attr.needsUpdate = true;
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shownColors, terrain?.heights, terrain?.side]);

  // The ground's own look, when it has one: its colours stay for when it has none.
  const coloured = useRef<THREE.Material | null>(null);
  useEffect(() => {
    const c = ctx.current;
    if (!c || !c.ground) return;
    coloured.current ??= c.ground.material as THREE.Material;
    if (c.ground.material !== coloured.current && c.ground.material !== groundLook) coloured.current = c.ground.material as THREE.Material;
    c.ground.material = groundLook ?? coloured.current;
    (c.ground.material as THREE.MeshStandardMaterial).wireframe = options.wireframe;
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [groundLook, terrain?.heights, terrain?.side]);

  useEffect(() => {
    const c = ctx.current;
    if (!c || !extra) return;
    c.scene.add(extra);
    // `extra.userData.beforeRender(camera)`: told before each picture, as a crowd needs to know who is near.
    c.scene.onBeforeRender = (_r, _s, camera) => (extra.userData.beforeRender as ((camera: THREE.Camera) => void) | undefined)?.(camera);
    c.dirty = true;
    return () => {
      c.scene.onBeforeRender = () => undefined;
      c.scene.remove(extra);
      c.dirty = true;
    };
  }, [extra]);

  // Overlays.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    for (const o of [...c.overlays.children]) {
      c.overlays.remove(o);
      disposeObject(o);
    }
    for (const l of lines) {
      if (l.positions.length < 6) continue;
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(l.positions, 3));
      const seg = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: l.color, depthTest: false, transparent: true, opacity: 0.9 }));
      seg.renderOrder = 10;
      c.overlays.add(seg);
    }
    for (const m of markers) {
      if (m.positions.length < 3) continue;
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(m.positions, 3));
      const pts = new THREE.Points(
        g,
        new THREE.PointsMaterial({ color: m.color, size: m.size ?? 5, sizeAttenuation: false, depthTest: false, transparent: true }),
      );
      pts.renderOrder = 11;
      c.overlays.add(pts);
    }
    if (!c.ground) autoFit();
    c.dirty = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lines, markers]);

  // Water.
  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    if (c.water) {
      c.client.remove(c.water);
      disposeObject(c.water);
      c.water = null;
    }
    if (water) {
      const w = water.maxX - water.minX;
      const d = water.maxZ - water.minZ;
      const g = new THREE.PlaneGeometry(w, d);
      g.rotateX(-Math.PI / 2);
      const mesh = new THREE.Mesh(
        g,
        new THREE.MeshStandardMaterial({ color: 0x2f6f9f, transparent: true, opacity: 0.45, roughness: 0.2, side: THREE.DoubleSide, depthWrite: false }),
      );
      mesh.position.set(water.minX + w / 2, water.y, water.minZ + d / 2);
      mesh.renderOrder = 5;
      c.client.add(mesh);
      c.water = mesh;
    }
    c.dirty = true;
  }, [water]);

  useEffect(() => {
    autoFit();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitKey]);

  useEffect(() => {
    const c = ctx.current;
    if (!c) return;
    if (c.ground) {
      (c.ground.material as THREE.MeshStandardMaterial).wireframe = options.wireframe;
    }
    c.grid.visible = options.grid;
    c.dirty = true;
  }, [options.wireframe, options.grid, terrain?.heights]);

  return <div ref={host} className="h-full min-h-0 w-full" onDoubleClick={fit} />;
}
