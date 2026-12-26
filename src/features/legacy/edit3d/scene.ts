// The editing view's three.js scene: the document's source mesh drawn solid, as wires and as points, what is selected
// drawn over it, and the handles of the tool in hand. It draws only what it is given: every number comes from the
// studio (wire.ts), and what a drag shows before it is a step is worked out from those and thrown away.
//
// The scene holds the file's own axes under a group that mirrors Z, as every model view of the studio does, so
// what is picked and dragged (pick.ts, gizmo.ts) is in the file's numbers throughout.

import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { handleSize, through, type Handle, type M34, type Tool } from "./gizmo.ts";
import { BACKDROP, FOV, HANDLE_PIXELS, HOT, SELECTED, handleMesh, handleShapes, lookNow } from "./handles.ts";
import type { V3, View } from "./pick.ts";
import { bounds } from "./select.ts";
import { heatColour } from "./skin.ts";
import type { Drawn, SourceMesh } from "./wire.ts";

export interface Look {
  solid: boolean;
  wire: boolean;
  grid: boolean;
  textured: boolean;
  /** Parallel lines stay parallel (front, side and top views are drawn so). */
  flat: boolean;
  /** The box around what is selected, or around the whole mesh. */
  bounds: boolean;
  /** A line from each face corner along its normal. */
  normals: boolean;
  /** How long those lines are, as a multiple of the studio's own length. */
  normalLength: number;
  /** The back of every face, by the order its corners go round in, drawn in a colour of its own. */
  backs: boolean;
}
export type ViewName = "front" | "back" | "right" | "left" | "top" | "bottom";
export interface Picture { width: number; height: number; rgba: Uint8ClampedArray }

const FROM: Record<ViewName, V3> = { front: [0, 0, 1], back: [0, 0, -1], right: [1, 0, 0], left: [-1, 0, 0], top: [0, 1, 0.0001], bottom: [0, -1, 0.0001] };

/** The colours of the back of a face and of the normals: neither is a colour of the handles or of what is selected. */
const BACK = 0xd6409f;
const NORMAL = 0x2fc7c9;
/** The colours of what an edit would make and of a cut being drawn. */
const WOULD = 0x6fe36f;
const PATH = 0xff8a3d;
/** How long a normal is drawn, of the mesh's size from corner to corner. */
const NORMAL_SHARE = 0.02;

/** How long the normals of the mesh are drawn, in its own units, at `factor` times the studio's own length. */
export function normalLength(m: SourceMesh, factor: number): number {
  const box = bounds(m, []);
  return box ? Math.hypot(...box.max.map((v, k) => v - box.min[k]!)) * NORMAL_SHARE * factor : 0;
}

/** A line for each face corner, from its point `long` along its normal, whatever length the file gives the normal:
 *  two places a line, and the corner each line is of. A normal of no length, or that is no number, has no line. */
export function normalLines(m: SourceMesh, long: number): { at: Float32Array; corners: Uint32Array } {
  const at: number[] = [], corners: number[] = [];
  for (let c = 0; c < m.cornerPoint.length; c++) {
    const p = m.cornerPoint[c]!;
    const n = [0, 1, 2].map((k) => m.cornerNormal[c * 3 + k]!);
    const size = Math.hypot(...n);
    if (!(size > 1e-12) || !Number.isFinite(size)) continue;
    const from = [0, 1, 2].map((k) => m.positions[p * 3 + k]!);
    at.push(...from, ...from.map((v, k) => v + (n[k]! / size) * long));
    corners.push(c);
  }
  return { at: Float32Array.from(at), corners: Uint32Array.from(corners) };
}

/** A geometry that draws some of another's points: it shares the other's positions and has an index of its own. */
function sharing(position: THREE.BufferAttribute): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", position);
  g.setIndex(new THREE.BufferAttribute(new Uint32Array(0), 1));
  return g;
}

export class EditScene {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private root = new THREE.Group();
  private perspective = new THREE.PerspectiveCamera(FOV, 1, 0.01, 100000);
  private parallel = new THREE.OrthographicCamera(-1, 1, 1, -1, -100000, 100000);
  private camera: THREE.PerspectiveCamera | THREE.OrthographicCamera = this.perspective;
  private controls: OrbitControls;
  private head = new THREE.DirectionalLight(0xffffff, 2.2);
  private grid: THREE.GridHelper;
  private solid: THREE.Mesh<THREE.BufferGeometry, THREE.MeshStandardMaterial>;
  private wire: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>;
  private dots: THREE.Points<THREE.BufferGeometry, THREE.PointsMaterial>;
  private chosenDots: THREE.Points;
  private chosenLines: THREE.LineSegments;
  private chosenFaces: THREE.Mesh;
  /** The faces again, only where they are seen from behind: it draws the solid mesh's own geometry. */
  private backs: THREE.Mesh<THREE.BufferGeometry, THREE.MeshBasicMaterial>;
  private normals: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>;
  /** What an edit that is only looked at would add or move, and the places a cut being drawn passes. */
  private would: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>;
  private pathLine: THREE.Line<THREE.BufferGeometry, THREE.LineBasicMaterial>;
  private pathDots: THREE.Points<THREE.BufferGeometry, THREE.PointsMaterial>;
  /** The mesh and length the normals' lines were made for; null: none are made. */
  private normalsOf: { mesh: SourceMesh; factor: number } | null = null;
  /** For each corner, its line among the normals; -1 for none. */
  private lineOf = new Int32Array(0);
  private handles = new THREE.Group();
  private made: { geometry: THREE.BufferGeometry; material: THREE.Material }[] = [];
  private byHandle = new Map<Handle, { material: THREE.MeshBasicMaterial; color: number }[]>();
  private hot: Handle | null = null;
  private heated = false;
  private map: THREE.DataTexture | null = null;
  private mesh: SourceMesh | null = null;
  /** For each point, the corners that are it: `cornersOf[cornersAt[i] .. cornersAt[i + 1]]`. */
  private cornersAt = new Uint32Array(1);
  private cornersOf = new Uint32Array(0);
  private shownMoved: Uint32Array | null = null;
  private pivot: V3 | null = null;
  private frameAsked = 0;
  private gone = false;
  private look: Look = { solid: true, wire: true, grid: true, textured: true, flat: false, bounds: false, normals: false, normalLength: 1, backs: false };
  private readonly box = new THREE.Box3Helper(new THREE.Box3(), SELECTED);
  private boxed = false;
  private readonly host: HTMLElement;
  private readonly lost: (e: Event) => void;
  private readonly restored: () => void;

  /** `again`: the graphics card took the drawing away and gave it back; the view is made anew by whoever holds it. */
  constructor(host: HTMLElement, again: () => void) {
    this.host = host;
    this.renderer = new THREE.WebGLRenderer({ antialias: true });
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

    const points = new THREE.BufferAttribute(new Float32Array(0), 3);
    const pointGeometry = new THREE.BufferGeometry().setAttribute("position", points);
    this.solid = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshStandardMaterial({ color: back.solid, side: THREE.DoubleSide, roughness: 0.85, metalness: 0, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }));
    this.wire = new THREE.LineSegments(sharing(points), new THREE.LineBasicMaterial({ color: back.wire, transparent: true, opacity: 0.7 }));
    this.dots = new THREE.Points(pointGeometry, new THREE.PointsMaterial({ color: back.dot, size: 5, sizeAttenuation: false }));
    this.chosenDots = new THREE.Points(sharing(points), new THREE.PointsMaterial({ color: SELECTED, size: 9, sizeAttenuation: false, depthTest: false, transparent: true }));
    this.chosenLines = new THREE.LineSegments(sharing(points), new THREE.LineBasicMaterial({ color: SELECTED, depthTest: false, transparent: true }));
    this.chosenFaces = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshBasicMaterial({ color: SELECTED, opacity: 0.4, transparent: true, side: THREE.DoubleSide, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -1 }));
    // Drawn between the solid mesh and its wires, so that it covers the one and not the other.
    this.backs = new THREE.Mesh(this.solid.geometry, new THREE.MeshBasicMaterial({ color: BACK, side: THREE.BackSide, polygonOffset: true, polygonOffsetFactor: 0.5, polygonOffsetUnits: 0.5 }));
    this.normals = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: NORMAL }));
    this.would = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: WOULD, depthTest: false, transparent: true }));
    this.pathLine = new THREE.Line(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: PATH, depthTest: false, transparent: true }));
    this.pathDots = new THREE.Points(this.pathLine.geometry, new THREE.PointsMaterial({ color: PATH, size: 8, sizeAttenuation: false, depthTest: false, transparent: true }));
    this.would.renderOrder = 7;
    this.pathLine.renderOrder = this.pathDots.renderOrder = 8;
    for (const o of [this.would, this.pathLine, this.pathDots]) {
      o.frustumCulled = false;
      o.visible = false;
      this.root.add(o);
    }
    this.backs.visible = this.normals.visible = false;
    this.chosenDots.renderOrder = 6;
    this.chosenLines.renderOrder = 5;
    this.chosenFaces.renderOrder = 4;
    this.handles.renderOrder = 10;
    for (const o of [this.solid, this.backs, this.normals, this.wire, this.dots, this.chosenFaces, this.chosenLines, this.chosenDots]) o.frustumCulled = false;
    this.root.add(this.solid, this.backs, this.normals, this.wire, this.dots, this.chosenFaces, this.chosenLines, this.chosenDots, this.handles, this.box);
    this.box.visible = false;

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

  /** Whether a press of the left button turns the view (Alt is held) instead of selecting. */
  turnsWithLeft(on: boolean) {
    this.controls.mouseButtons.LEFT = on ? THREE.MOUSE.ROTATE : (null as unknown as THREE.MOUSE);
  }

  private get position(): THREE.BufferAttribute {
    return this.dots.geometry.getAttribute("position") as THREE.BufferAttribute;
  }

  /** The mesh to draw. Its buffers are made anew: a step may have added or taken away anything. */
  setMesh(m: SourceMesh, d: Drawn) {
    const first = !this.mesh;
    this.mesh = m;
    this.shownMoved = null;
    const points = new THREE.BufferAttribute(Float32Array.from(m.positions), 3).setUsage(THREE.DynamicDrawUsage);
    for (const o of [this.dots, this.wire, this.chosenDots, this.chosenLines]) {
      const index = o === this.dots ? null : new THREE.BufferAttribute(new Uint32Array(0), 1);
      o.geometry.dispose();
      o.geometry = new THREE.BufferGeometry().setAttribute("position", points);
      if (index) o.geometry.setIndex(index);
    }
    this.wire.geometry.setIndex(new THREE.BufferAttribute(d.edges, 1));

    const corners = m.cornerPoint.length;
    const at = new Float32Array(corners * 3);
    const counts = new Uint32Array(m.pointIds.length + 1);
    for (let c = 0; c < corners; c++) {
      const p = m.cornerPoint[c]!;
      at.set(m.positions.subarray(p * 3, p * 3 + 3), c * 3);
      counts[p + 1]!++;
    }
    for (let p = 0; p < m.pointIds.length; p++) counts[p + 1]! += counts[p]!;
    this.cornersAt = counts;
    this.cornersOf = new Uint32Array(corners);
    const next = Uint32Array.from(counts.subarray(0, m.pointIds.length));
    for (let c = 0; c < corners; c++) this.cornersOf[next[m.cornerPoint[c]!]!++] = c;

    this.solid.geometry.dispose();
    const solid = new THREE.BufferGeometry();
    solid.setAttribute("position", new THREE.BufferAttribute(at, 3).setUsage(THREE.DynamicDrawUsage));
    solid.setAttribute("normal", new THREE.BufferAttribute(m.cornerNormal, 3));
    solid.setAttribute("uv", new THREE.BufferAttribute(m.cornerUv, 2));
    solid.setIndex(new THREE.BufferAttribute(d.triangles, 1));
    this.solid.geometry = this.backs.geometry = solid;
    this.showNormals();
    this.heated = false;
    this.chosenFaces.geometry.dispose();
    this.chosenFaces.geometry = sharing(solid.getAttribute("position") as THREE.BufferAttribute);
    if (first) this.frame(null);
    this.draw();
  }

  /** Shows the normals' lines or puts them away, as the look says; made anew only for another mesh or length. */
  private showNormals() {
    const [m, { normals: on, normalLength: factor }] = [this.mesh, this.look];
    this.normals.visible = on;
    if (on ? !m || (this.normalsOf?.mesh === m && this.normalsOf.factor === factor) : !this.normalsOf) return;
    this.normals.geometry.dispose();
    this.normals.geometry = new THREE.BufferGeometry();
    this.normalsOf = on && m ? { mesh: m, factor } : null;
    this.lineOf = new Int32Array(0);
    if (!on || !m) return;
    const { at, corners } = normalLines(m, normalLength(m, factor));
    this.normals.geometry.setAttribute("position", new THREE.BufferAttribute(at, 3).setUsage(THREE.DynamicDrawUsage));
    this.lineOf = new Int32Array(m.cornerPoint.length).fill(-1);
    corners.forEach((c, line) => (this.lineOf[c] = line));
  }

  /** Lines drawn over the mesh for what an edit that is only looked at would add or move: two places a line, three
   *  numbers a place, in the file's axes. Null: none. */
  setWould(lines: Float32Array | null) {
    this.would.visible = !!lines?.length;
    if (lines?.length) this.would.geometry.setAttribute("position", new THREE.BufferAttribute(lines, 3));
    this.draw();
  }

  /** The places a cut being drawn passes, joined in their order: three numbers a place. Null: none. */
  setPath(places: Float32Array | null) {
    this.pathLine.visible = this.pathDots.visible = !!places?.length;
    if (places?.length) this.pathLine.geometry.setAttribute("position", new THREE.BufferAttribute(places, 3));
    this.draw();
  }

  /** What is selected, as indices: points, edges (two points each) and the corners of the selected faces' triangles. */
  setChosen(points: Uint32Array, edges: Uint32Array, triangles: Uint32Array) {
    const put = (o: { geometry: THREE.BufferGeometry }, index: Uint32Array) => o.geometry.setIndex(new THREE.BufferAttribute(index, 1));
    put(this.chosenDots, points);
    put(this.chosenLines, edges);
    put(this.chosenFaces, triangles);
    this.draw();
  }

  /** The points `moved` (indices) are drawn where `m` takes them, the rest and the file's own numbers as they are;
   *  null draws the mesh as the document has it. */
  preview(moved: Uint32Array | null, m: M34 | null) {
    const mesh = this.mesh;
    if (!mesh) return;
    const corners = this.solid.geometry.getAttribute("position") as THREE.BufferAttribute;
    const lines = this.normalsOf ? (this.normals.geometry.getAttribute("position") as THREE.BufferAttribute) : null;
    const place = (i: number, to: V3) => {
      this.position.setXYZ(i, to[0], to[1], to[2]);
      for (let k = this.cornersAt[i]!; k < this.cornersAt[i + 1]!; k++) {
        const c = this.cornersOf[k]!, line = this.lineOf[c] ?? -1;
        corners.setXYZ(c, to[0], to[1], to[2]);
        if (!lines || line < 0) continue;
        // A normal's line goes with its corner and keeps its direction, as the shading does until the step is made.
        const [from, end] = [line * 2, line * 2 + 1];
        lines.setXYZ(end, lines.getX(end) - lines.getX(from) + to[0], lines.getY(end) - lines.getY(from) + to[1], lines.getZ(end) - lines.getZ(from) + to[2]);
        lines.setXYZ(from, to[0], to[1], to[2]);
      }
    };
    const own = (i: number): V3 => [mesh.positions[i * 3]!, mesh.positions[i * 3 + 1]!, mesh.positions[i * 3 + 2]!];
    this.shownMoved?.forEach((i) => place(i, own(i)));
    this.shownMoved = moved && m ? moved : null;
    if (moved && m) moved.forEach((i) => place(i, through(m, own(i))));
    this.position.needsUpdate = true;
    corners.needsUpdate = true;
    if (lines) lines.needsUpdate = true;
    this.draw();
  }

  /** The handles of `tool` at `pivot` (the file's axes); none without a pivot. They are solid shapes one unit long,
   *  drawn over the mesh and scaled to the same size on screen wherever the view stands. */
  setHandles(tool: Tool, pivot: V3 | null) {
    this.pivot = pivot;
    this.made.forEach((o) => (o.geometry.dispose(), o.material.dispose()));
    this.made = [];
    this.byHandle.clear();
    this.hot = null;
    this.handles.clear();
    if (!pivot) return this.draw();
    for (const shape of handleShapes(tool)) {
      const o = handleMesh(shape);
      this.made.push({ geometry: o.geometry, material: o.material });
      this.byHandle.set(shape.handle, [...(this.byHandle.get(shape.handle) ?? []), { material: o.material, color: shape.color }]);
      this.handles.add(o);
    }
    this.draw();
  }

  /** The handle under the pointer, or the one held, is drawn lighter; null: none is. */
  setHot(handle: Handle | null) {
    if (handle === this.hot) return;
    this.hot = handle;
    for (const [h, parts] of this.byHandle) for (const p of parts) p.material.color.set(h === handle ? HOT : p.color);
    this.draw();
  }

  /** The box drawn when the look asks for it: around `min` and `max` in the file's axes; null for none. */
  setBounds(of: { min: V3; max: V3 } | null) {
    this.boxed = !!of;
    if (of) this.box.box.set(new THREE.Vector3(...of.min), new THREE.Vector3(...of.max));
    this.box.visible = this.boxed && this.look.bounds;
    this.draw();
  }

  setLook(look: Look) {
    const turned = look.flat !== this.look.flat;
    this.look = look;
    this.box.visible = this.boxed && look.bounds;
    this.solid.visible = look.solid;
    this.wire.visible = look.wire;
    this.grid.visible = look.grid;
    this.backs.visible = look.backs;
    this.showNormals();
    // Weights shown as colours take the place of the picture.
    const pictured = look.textured && !!this.map && !this.heated;
    this.solid.material.map = pictured ? this.map : null;
    this.solid.material.vertexColors = this.heated;
    this.solid.material.color.set(pictured || this.heated ? 0xffffff : BACKDROP[lookNow()].solid);
    this.solid.material.needsUpdate = true;
    if (turned) this.swapCamera(look.flat);
    this.draw();
  }

  /** Each point's weight (0 to 1) drawn as a colour on the mesh; null draws the mesh as it is. */
  setHeat(heat: Float32Array | null) {
    const [g, m] = [this.solid.geometry, this.mesh];
    this.heated = !!heat && !!m;
    if (!heat || !m) g.deleteAttribute("color");
    else {
      const colours = new Float32Array(m.cornerPoint.length * 3);
      const one = new THREE.Color();
      for (let c = 0; c < m.cornerPoint.length; c++) {
        const [r, gr, b] = heatColour(heat[m.cornerPoint[c]!] ?? 0);
        one.setRGB(r, gr, b, THREE.SRGBColorSpace).toArray(colours, c * 3);
      }
      g.setAttribute("color", new THREE.BufferAttribute(colours, 3));
    }
    this.setLook(this.look);
  }

  /** Points are drawn (and picked) only while points are what is selected. */
  setDots(on: boolean) {
    this.dots.visible = on;
    this.draw();
  }

  /** The picture drawn on the mesh; none draws it in one colour. */
  setPicture(p: Picture | null) {
    this.map?.dispose();
    this.map = null;
    if (p) {
      this.map = new THREE.DataTexture(p.rgba, p.width, p.height, THREE.RGBAFormat);
      this.map.colorSpace = THREE.SRGBColorSpace;
      this.map.wrapS = this.map.wrapT = THREE.RepeatWrapping;
      this.map.magFilter = THREE.LinearFilter;
      this.map.needsUpdate = true;
    }
    this.setLook(this.look);
  }

  /** The picture's pixels changed in place (a brush stroke): they are sent to the graphics card again. */
  pictureChanged() {
    if (this.map) this.map.needsUpdate = true;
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

  /** Half the height the parallel camera shows at zoom 1. */
  private spread = 1;

  /** Looks at the points `of` (indices), or at the whole mesh, from where the view stands. */
  frame(of: Uint32Array | null) {
    const m = this.mesh;
    if (!m || !m.pointIds.length) return;
    const box = new THREE.Box3();
    const one = new THREE.Vector3();
    const each = (i: number) => box.expandByPoint(one.set(m.positions[i * 3]!, m.positions[i * 3 + 1]!, -m.positions[i * 3 + 2]!));
    if (of?.length) of.forEach(each);
    else for (let i = 0; i < m.pointIds.length; i++) each(i);
    const middle = box.getCenter(new THREE.Vector3());
    const reach = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 1e-3);
    const away = this.camera.position.clone().sub(this.controls.target);
    if (away.lengthSq() < 1e-12) away.set(0, 0, 1);
    const far = (reach / Math.sin(THREE.MathUtils.degToRad(FOV / 2))) * 1.15;
    this.controls.target.copy(middle);
    this.camera.position.copy(middle).add(away.setLength(far));
    this.spread = reach * 1.15;
    this.parallel.zoom = 1;
    this.grid.position.set(middle.x, box.min.y, middle.z);
    this.grid.scale.setScalar(Math.max(reach / 4, 0.001));
    this.resize();
  }

  /** Looks at what the view looks at from one of six sides. */
  lookFrom(side: ViewName) {
    const far = this.camera.position.distanceTo(this.controls.target);
    this.camera.position.copy(this.controls.target).add(new THREE.Vector3(...FROM[side]).setLength(far));
    this.controls.update();
    this.draw();
  }

  /** The matrices that take the file's numbers to the screen and back, and the drawing's size. */
  view(): View {
    this.camera.updateMatrixWorld();
    this.root.updateMatrixWorld();
    const mvp = new THREE.Matrix4().multiplyMatrices(this.camera.projectionMatrix, this.camera.matrixWorldInverse).multiply(this.root.matrixWorld);
    return { mvp: mvp.elements, inv: mvp.clone().invert().elements, width: this.host.clientWidth, height: this.host.clientHeight };
  }

  /** How long the handles are in the file's units, as drawn now. */
  handleSize(pivot: V3): number {
    return handleSize(this.view(), pivot, HANDLE_PIXELS);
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

  /** Draws at the next frame, once however often it is asked. */
  draw() {
    if (this.frameAsked || this.gone) return;
    this.frameAsked = requestAnimationFrame(() => {
      this.frameAsked = 0;
      if (this.gone) return;
      if (this.pivot) {
        // Where a preview has taken the selection, the handles go with it: drawn at the pivot the drag began on.
        this.handles.position.set(...this.pivot);
        this.handles.scale.setScalar(this.handleSize(this.pivot));
      }
      this.head.position.copy(this.camera.position);
      this.renderer.render(this.scene, this.camera);
    });
  }

  /** The canvas the pointer is read on. */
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
    this.made.forEach((o) => (o.geometry.dispose(), o.material.dispose()));
    for (const o of [this.solid, this.backs, this.normals, this.wire, this.dots, this.chosenDots, this.chosenLines, this.chosenFaces]) {
      o.geometry.dispose();
      (o.material as THREE.Material).dispose();
    }
    // The dots of a cut's places share the line's geometry.
    for (const o of [this.would, this.pathLine]) o.geometry.dispose();
    for (const o of [this.would, this.pathLine, this.pathDots]) o.material.dispose();
    this.grid.geometry.dispose();
    (this.grid.material as THREE.Material).dispose();
    this.box.geometry.dispose();
    (this.box.material as THREE.Material).dispose();
    this.map?.dispose();
    this.renderer.dispose();
    canvas.remove();
  }
}
