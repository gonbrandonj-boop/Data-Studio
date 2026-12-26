// The scene page's three.js scene: every object of a scene drawn where it stands, what is selected marked, and the
// handles of the tool in hand at the active object's pivot. It draws only what it is given: meshes come from the
// studio (edit3d/wire.ts), and so does where each object stands, also while a drag is shown before it is a step.
//
// As every model view of the studio, it holds the file's own axes under a group that mirrors Z, so what is picked
// and dragged is in the file's numbers throughout. Objects that show one mesh share its geometry.

import * as THREE from "three";
import { viewPicture } from "../../../components/modelPicture";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { handleSize, type Handle, type Tool } from "../edit3d/gizmo.ts";
import { BACKDROP, FOV, HANDLE_PIXELS, HOT, SELECTED, handleMesh, handleShapes, lookNow } from "../edit3d/handles.ts";
import type { V3, View } from "../edit3d/pick.ts";
import type { Picture, ViewName } from "../edit3d/scene.ts";
import type { Drawn, SourceMesh } from "../edit3d/wire.ts";
import type { Pose } from "../../../lib/legacy/sceneApi.ts";

export interface StageLook { wire: boolean; grid: boolean; textured: boolean; flat: boolean }
/** An object as the stage draws it. `mark`: 0 not selected, 1 selected, 2 the active one. */
export interface StageObject { id: number; world: Pose; mesh: number | null; stamp: number; picture: number | null; shown: boolean; mark: 0 | 1 | 2; locked: boolean }

const FROM: Record<ViewName, V3> = { front: [0, 0, 1], back: [0, 0, -1], right: [1, 0, 0], left: [-1, 0, 0], top: [0, 1, 0.0001], bottom: [0, -1, 0.0001] };
const ACTIVE = 0xffd27a;
/** How large the mark of an object without a mesh is drawn, in pixels. */
const EMPTY_PIXELS = 18;

interface Shared { stamp: number; solid: THREE.BufferGeometry; edges: THREE.BufferGeometry; box: THREE.Box3 }
interface Drawn3 { group: THREE.Group; solid: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial>; wire: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>; empty: THREE.LineSegments; of: StageObject }

const matrixOf = (m: Pose) => new THREE.Matrix4().set(m[0][0], m[0][1], m[0][2], m[0][3], m[1][0], m[1][1], m[1][2], m[1][3], m[2][0], m[2][1], m[2][2], m[2][3], 0, 0, 0, 1);

export class SceneStage {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private root = new THREE.Group();
  private perspective = new THREE.PerspectiveCamera(FOV, 1, 0.01, 100000);
  private parallel = new THREE.OrthographicCamera(-1, 1, 1, -1, -100000, 100000);
  private camera: THREE.PerspectiveCamera | THREE.OrthographicCamera = this.perspective;
  private controls: OrbitControls;
  private head = new THREE.DirectionalLight(0xffffff, 2.2);
  private grid: THREE.GridHelper;
  private handles = new THREE.Group();
  private handleParts: { handle: Handle; mesh: THREE.Mesh<THREE.BufferGeometry, THREE.MeshBasicMaterial>; color: number }[] = [];
  private hot: Handle | null = null;
  private frameAt: THREE.Matrix4 | null = null;
  private meshes = new Map<number, Shared>();
  private pictures = new Map<number, THREE.DataTexture>();
  private objects = new Map<number, Drawn3>();
  private emptyGeometry: THREE.BufferGeometry;
  private look: StageLook = { wire: true, grid: true, textured: true, flat: false };
  private spread = 1;
  private framed = false;
  private frameAsked = 0;
  private gone = false;
  private readonly host: HTMLElement;
  private readonly lost: (e: Event) => void;
  private readonly restored: () => void;

  /** `again`: the graphics card took the drawing away and gave it back; the view is made anew by whoever holds it. */
  constructor(host: HTMLElement, again: () => void) {
    this.host = host;
    // The drawing is kept after it is shown, so a picture can be taken of it (an icon from the view).
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    const canvas = this.renderer.domElement;
    canvas.style.display = "block";
    host.appendChild(canvas);
    this.lost = (e) => e.preventDefault();
    this.restored = again;
    canvas.addEventListener("webglcontextlost", this.lost);
    canvas.addEventListener("webglcontextrestored", this.restored);

    const back = BACKDROP[lookNow()];
    this.renderer.setClearColor(back.clear, 1);
    this.root.scale.set(1, 1, -1);
    this.scene.add(this.root, new THREE.AmbientLight(0xffffff, 0.9), this.head);
    this.grid = new THREE.GridHelper(10, 20, back.grid, back.fine);
    this.scene.add(this.grid);
    this.handles.matrixAutoUpdate = false;
    this.root.add(this.handles);
    // Three short lines along the axes: where an object without a mesh stands.
    this.emptyGeometry = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(Float32Array.from([-1, 0, 0, 1, 0, 0, 0, -1, 0, 0, 1, 0, 0, 0, -1, 0, 0, 1]), 3));

    this.perspective.position.set(2.2, 1.6, 3.2);
    this.controls = this.bound(this.perspective, new THREE.Vector3());
    this.resize();
  }

  /** The view is turned with the middle button (or the left one while Alt is held), moved with the right one. */
  private bound(camera: THREE.Camera, target: THREE.Vector3): OrbitControls {
    const controls = new OrbitControls(camera, this.renderer.domElement);
    controls.target.copy(target);
    controls.mouseButtons = { LEFT: null as unknown as THREE.MOUSE, MIDDLE: THREE.MOUSE.ROTATE, RIGHT: THREE.MOUSE.PAN };
    controls.zoomToCursor = true;
    controls.addEventListener("change", () => this.draw());
    controls.update();
    return controls;
  }

  turnsWithLeft(on: boolean) {
    this.controls.mouseButtons.LEFT = on ? THREE.MOUSE.ROTATE : (null as unknown as THREE.MOUSE);
  }

  /** Whether the stage has the mesh as it is at `stamp`. */
  hasMesh(id: number, stamp: number): boolean {
    return this.meshes.get(id)?.stamp === stamp;
  }

  /** A mesh of the scene as it is at `stamp`. Every object that shows it is drawn with it from now on. */
  setMesh(id: number, stamp: number, m: SourceMesh, d: Drawn) {
    const was = this.meshes.get(id);
    const corners = m.cornerPoint.length;
    const at = new Float32Array(corners * 3);
    for (let c = 0; c < corners; c++) at.set(m.positions.subarray(m.cornerPoint[c]! * 3, m.cornerPoint[c]! * 3 + 3), c * 3);
    const solid = new THREE.BufferGeometry();
    solid.setAttribute("position", new THREE.BufferAttribute(at, 3));
    solid.setAttribute("normal", new THREE.BufferAttribute(m.cornerNormal, 3));
    solid.setAttribute("uv", new THREE.BufferAttribute(m.cornerUv, 2));
    solid.setIndex(new THREE.BufferAttribute(d.triangles, 1));
    solid.computeBoundingBox();
    const edges = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(Float32Array.from(m.positions), 3));
    edges.setIndex(new THREE.BufferAttribute(d.edges, 1));
    this.meshes.set(id, { stamp, solid, edges, box: solid.boundingBox ?? new THREE.Box3() });
    for (const o of this.objects.values()) if (o.of.mesh === id) this.dress(o);
    was?.solid.dispose();
    was?.edges.dispose();
    if (!this.framed) this.frame(null);
    this.draw();
  }

  /** A picture the scene names, or none for one that could not be read. */
  setPicture(id: number, p: Picture | null) {
    this.pictures.get(id)?.dispose();
    this.pictures.delete(id);
    if (p) {
      const map = new THREE.DataTexture(p.rgba, p.width, p.height, THREE.RGBAFormat);
      map.colorSpace = THREE.SRGBColorSpace;
      map.wrapS = map.wrapT = THREE.RepeatWrapping;
      map.magFilter = THREE.LinearFilter;
      map.needsUpdate = true;
      this.pictures.set(id, map);
    }
    for (const o of this.objects.values()) if (o.of.picture === id) this.dress(o);
    this.draw();
  }

  hasPicture(id: number): boolean {
    return this.pictures.has(id);
  }

  /** Gives an object the geometry, picture and colours it is drawn with now. */
  private dress(o: Drawn3) {
    const shared = o.of.mesh === null ? undefined : this.meshes.get(o.of.mesh);
    const back = BACKDROP[lookNow()];
    o.solid.visible = !!shared;
    o.wire.visible = !!shared && (this.look.wire || o.of.mark > 0);
    o.empty.visible = o.of.mesh === null;
    if (shared) {
      o.solid.geometry = shared.solid;
      o.wire.geometry = shared.edges;
    }
    const map = this.look.textured && o.of.picture !== null ? (this.pictures.get(o.of.picture) ?? null) : null;
    o.solid.material.map = map;
    o.solid.material.color.set(map ? 0xffffff : back.solid);
    o.solid.material.opacity = o.of.locked ? 0.55 : 1;
    o.solid.material.transparent = o.of.locked;
    o.solid.material.needsUpdate = true;
    const marked = o.of.mark === 2 ? ACTIVE : o.of.mark === 1 ? SELECTED : back.wire;
    o.wire.material.color.set(marked);
    o.wire.material.opacity = o.of.mark ? 1 : 0.7;
    o.wire.material.depthTest = o.of.mark === 0;
    o.wire.renderOrder = o.of.mark ? 5 : 0;
    (o.empty.material as THREE.LineBasicMaterial).color.set(o.of.mark === 2 ? ACTIVE : o.of.mark === 1 ? SELECTED : back.grid);
    o.group.visible = o.of.shown;
  }

  /** The objects of the scene as they stand. One that is no longer among them is no longer drawn. A mesh that no
   *  object shows is let go, but for those in `kept`: what an object shows again once a look at it ends. */
  setObjects(list: StageObject[], kept: readonly number[] = []) {
    const seen = new Set<number>();
    for (const of of list) {
      seen.add(of.id);
      let o = this.objects.get(of.id);
      if (!o) {
        const group = new THREE.Group();
        group.matrixAutoUpdate = false;
        const solid = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshStandardMaterial({ side: THREE.DoubleSide, roughness: 0.85, metalness: 0, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }));
        const wire = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ transparent: true }));
        const empty = new THREE.LineSegments(this.emptyGeometry, new THREE.LineBasicMaterial({ depthTest: false, transparent: true }));
        solid.userData.object = of.id;
        for (const part of [solid, wire, empty]) part.frustumCulled = false;
        group.add(solid, wire, empty);
        this.root.add(group);
        o = { group, solid, wire, empty, of };
        this.objects.set(of.id, o);
      }
      o.of = of;
      o.group.matrix.copy(matrixOf(of.world));
      o.group.matrixWorldNeedsUpdate = true;
      this.dress(o);
    }
    for (const [id, o] of this.objects) {
      if (seen.has(id)) continue;
      this.root.remove(o.group);
      // The geometry is shared and stays; the materials are the object's own.
      o.solid.material.dispose();
      o.wire.material.dispose();
      (o.empty.material as THREE.Material).dispose();
      this.objects.delete(id);
    }
    const used = new Set<number | null>([...list.map((o) => o.mesh), ...kept]);
    for (const [id, shared] of this.meshes) {
      if (used.has(id)) continue;
      shared.solid.dispose();
      shared.edges.dispose();
      this.meshes.delete(id);
    }
    this.draw();
  }

  /** The objects in `stands` are drawn where it says, the rest where the scene has them; null: all as the scene has
   *  them. Nothing of the scene is changed by it. */
  preview(stands: { id: number; world: Pose }[] | null) {
    const moved = new Map((stands ?? []).map((s) => [s.id, s.world]));
    for (const o of this.objects.values()) {
      o.group.matrix.copy(matrixOf(moved.get(o.of.id) ?? o.of.world));
      o.group.matrixWorldNeedsUpdate = true;
    }
    this.draw();
  }

  /** The handles of `tool` in `frame` (sixteen numbers, the file's axes): at its origin, along its axes. None without
   *  a frame. They are one unit long and scaled to the same size on screen wherever the view stands. */
  setHandles(tool: Tool, frame: number[] | null) {
    for (const p of this.handleParts) {
      p.mesh.geometry.dispose();
      p.mesh.material.dispose();
    }
    this.handleParts = [];
    this.handles.clear();
    this.hot = null;
    this.frameAt = frame ? new THREE.Matrix4().fromArray(frame) : null;
    if (frame) {
      for (const shape of handleShapes(tool)) {
        const mesh = handleMesh(shape);
        this.handleParts.push({ handle: shape.handle, mesh, color: shape.color });
        this.handles.add(mesh);
      }
    }
    this.draw();
  }

  setHot(handle: Handle | null) {
    if (handle === this.hot) return;
    this.hot = handle;
    for (const p of this.handleParts) p.mesh.material.color.set(p.handle === handle ? HOT : p.color);
    this.draw();
  }

  setLook(look: StageLook) {
    const turned = look.flat !== this.look.flat;
    this.look = look;
    this.grid.visible = look.grid;
    for (const o of this.objects.values()) this.dress(o);
    if (turned) this.swapCamera(look.flat);
    this.draw();
  }

  private swapCamera(flat: boolean) {
    const [from, to] = flat ? [this.perspective, this.parallel] : [this.parallel, this.perspective];
    const target = this.controls.target.clone();
    const away = from.position.clone().sub(target);
    let far = away.length();
    if (flat) {
      this.parallel.zoom = 1;
      this.spread = far * Math.tan(THREE.MathUtils.degToRad(FOV / 2));
    } else far = this.spread / this.parallel.zoom / Math.tan(THREE.MathUtils.degToRad(FOV / 2));
    to.position.copy(target).add(away.setLength(far));
    to.up.copy(from.up);
    this.camera = to;
    this.controls.dispose();
    this.controls = this.bound(to, target);
    this.resize();
  }

  /** The object drawn under the pixel (`x`, `y`): the nearest one that is shown; null over none. */
  pick(x: number, y: number): number | null {
    const [w, h] = [Math.max(this.host.clientWidth, 1), Math.max(this.host.clientHeight, 1)];
    const ray = new THREE.Raycaster();
    this.camera.updateMatrixWorld();
    this.root.updateMatrixWorld(true);
    ray.setFromCamera(new THREE.Vector2((x / w) * 2 - 1, 1 - (y / h) * 2), this.camera);
    const solids = [...this.objects.values()].filter((o) => o.group.visible && o.solid.visible).map((o) => o.solid);
    const hit = ray.intersectObjects(solids, false)[0];
    return typeof hit?.object.userData.object === "number" ? hit.object.userData.object : null;
  }

  /** The box around the objects `ids` as they are drawn, or around all that are shown; null where there is nothing. */
  private boxOf(ids: number[] | null): THREE.Box3 | null {
    const box = new THREE.Box3();
    this.root.updateMatrixWorld(true);
    for (const o of this.objects.values()) {
      if (ids ? !ids.includes(o.of.id) : !o.of.shown) continue;
      const shared = o.of.mesh === null ? undefined : this.meshes.get(o.of.mesh);
      if (shared && !shared.box.isEmpty()) box.union(shared.box.clone().applyMatrix4(o.group.matrixWorld));
      else box.expandByPoint(new THREE.Vector3().setFromMatrixPosition(o.group.matrixWorld));
    }
    return box.isEmpty() ? null : box;
  }

  /** Looks at the objects `ids`, or at everything shown, from where the view stands. */
  frame(ids: number[] | null) {
    const box = this.boxOf(ids?.length ? ids : null);
    if (!box) return;
    this.framed = true;
    const middle = box.getCenter(new THREE.Vector3());
    const reach = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 1e-3);
    const away = this.camera.position.clone().sub(this.controls.target);
    if (away.lengthSq() < 1e-12) away.set(0, 0, 1);
    const far = (reach / Math.sin(THREE.MathUtils.degToRad(FOV / 2))) * 1.15;
    this.controls.target.copy(middle);
    this.camera.position.copy(middle).add(away.setLength(far));
    this.spread = reach * 1.15;
    this.parallel.zoom = 1;
    this.grid.scale.setScalar(Math.max(reach / 4, 0.001));
    this.resize();
  }

  lookFrom(side: ViewName) {
    const far = this.camera.position.distanceTo(this.controls.target);
    this.camera.position.copy(this.controls.target).add(new THREE.Vector3(...FROM[side]).setLength(far));
    this.controls.update();
    this.draw();
  }

  /** The matrices that take numbers in `frame` (or the file's own, without one) to the screen and back. */
  view(frame?: number[]): View {
    this.camera.updateMatrixWorld();
    this.root.updateMatrixWorld();
    const mvp = new THREE.Matrix4().multiplyMatrices(this.camera.projectionMatrix, this.camera.matrixWorldInverse).multiply(this.root.matrixWorld);
    if (frame) mvp.multiply(new THREE.Matrix4().fromArray(frame));
    return { mvp: mvp.elements, inv: mvp.clone().invert().elements, width: this.host.clientWidth, height: this.host.clientHeight };
  }

  /** How long the handles are, in the numbers of `frame`, as drawn now. */
  handleSize(frame: number[]): number {
    return handleSize(this.view(frame), [0, 0, 0], HANDLE_PIXELS);
  }

  resize() {
    const [w, h] = [Math.max(this.host.clientWidth, 1), Math.max(this.host.clientHeight, 1)];
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2)); // the screen's scale may have changed with the size
    this.renderer.setSize(w, h, false);
    this.renderer.domElement.style.width = "100%";
    this.renderer.domElement.style.height = "100%";
    this.perspective.aspect = w / h;
    this.perspective.updateProjectionMatrix();
    const half = this.spread;
    this.parallel.left = (-half * w) / h;
    this.parallel.right = (half * w) / h;
    this.parallel.top = half;
    this.parallel.bottom = -half;
    this.parallel.updateProjectionMatrix();
    this.controls.update();
    this.draw();
  }

  private render() {
    if (this.frameAt) {
      const frame = this.frameAt.toArray();
      const size = this.handleSize(frame);
      this.handles.matrix.copy(this.frameAt).scale(new THREE.Vector3(size, size, size));
      this.handles.matrixWorldNeedsUpdate = true;
    }
    // A mark of an object without a mesh is as large on screen wherever the view stands.
    for (const o of this.objects.values()) {
      if (!o.empty.visible) continue;
      const at = new THREE.Vector3().setFromMatrixPosition(o.group.matrix);
      const one = handleSize(this.view(), [at.x, at.y, at.z], EMPTY_PIXELS);
      const own = new THREE.Vector3().setFromMatrixScale(o.group.matrix);
      o.empty.scale.set(one / Math.max(own.x, 1e-9), one / Math.max(own.y, 1e-9), one / Math.max(own.z, 1e-9));
    }
    this.head.position.copy(this.camera.position);
    this.renderer.render(this.scene, this.camera);
  }

  /** Draws at the next frame, once however often it is asked. */
  draw() {
    if (this.frameAsked || this.gone) return;
    this.frameAsked = requestAnimationFrame(() => {
      this.frameAsked = 0;
      if (!this.gone) this.render();
    });
  }

  /** The view as a square picture `side` pixels wide, clear where nothing is drawn: no grid, no handles, no marks of
   *  what is selected. Null where the drawing cannot be read. */
  picture(side: number): Uint8ClampedArray | null {
    if (this.gone) return null;
    const target = new THREE.WebGLRenderTarget(side, side, { samples: 4, colorSpace: THREE.SRGBColorSpace });
    const hidden: THREE.Object3D[] = [this.grid, this.handles];
    for (const o of this.objects.values()) hidden.push(o.wire, o.empty);
    const was = hidden.map((o) => o.visible);
    const [aspect, left, right] = [this.perspective.aspect, this.parallel.left, this.parallel.right];
    const clear = this.renderer.getClearAlpha();
    try {
      hidden.forEach((o) => (o.visible = false));
      this.perspective.aspect = 1;
      this.perspective.updateProjectionMatrix();
      this.parallel.left = -this.spread;
      this.parallel.right = this.spread;
      this.parallel.updateProjectionMatrix();
      this.renderer.setClearAlpha(0);
      this.renderer.setRenderTarget(target);
      this.renderer.clear();
      this.renderer.render(this.scene, this.camera);
      const out = new Uint8Array(side * side * 4);
      this.renderer.readRenderTargetPixels(target, 0, 0, side, side, out);
      // The card gives the rows bottom up.
      const upright = new Uint8ClampedArray(out.length);
      for (let y = 0; y < side; y++) upright.set(out.subarray((side - 1 - y) * side * 4, (side - y) * side * 4), y * side * 4);
      return upright;
    } catch {
      return null;
    } finally {
      this.renderer.setRenderTarget(null);
      this.renderer.setClearAlpha(clear);
      hidden.forEach((o, i) => (o.visible = was[i]!));
      this.perspective.aspect = aspect;
      this.perspective.updateProjectionMatrix();
      this.parallel.left = left;
      this.parallel.right = right;
      this.parallel.updateProjectionMatrix();
      target.dispose();
      this.draw();
    }
  }

  /** What the view shows, cut to the objects and made a square `side` pixels wide with `margin` of it left clear
   *  around them: the same picture a model's view saves (components/modelPicture.ts). Null where nothing is drawn. */
  cut(side: number, margin: number): Uint8ClampedArray | null {
    if (this.gone) return null;
    const hidden: THREE.Object3D[] = [this.grid, this.handles];
    for (const o of this.objects.values()) hidden.push(o.wire, o.empty);
    try {
      return viewPicture(this.renderer, this.scene, this.camera, hidden, side, margin);
    } finally {
      this.draw();
    }
  }

  /** How many geometries and pictures the graphics card holds for this view: what repeated opening must not grow. */
  held(): { geometries: number; textures: number } {
    return { geometries: this.renderer.info.memory.geometries, textures: this.renderer.info.memory.textures };
  }

  get canvas(): HTMLCanvasElement {
    return this.renderer.domElement;
  }

  dispose() {
    this.gone = true;
    cancelAnimationFrame(this.frameAsked);
    const canvas = this.renderer.domElement;
    canvas.removeEventListener("webglcontextlost", this.lost);
    canvas.removeEventListener("webglcontextrestored", this.restored);
    this.controls.dispose();
    this.setHandles("select", null);
    this.setObjects([]);
    for (const map of this.pictures.values()) map.dispose();
    this.pictures.clear();
    this.emptyGeometry.dispose();
    this.grid.geometry.dispose();
    (this.grid.material as THREE.Material).dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss();
    canvas.remove();
  }
}
