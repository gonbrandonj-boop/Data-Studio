// A scene being built (scene_doc.rs): a model's source project of several objects, which belongs to no client.
// Every change is a step the studio makes and answers; the page draws what it is told.

import { invoke } from "@tauri-apps/api/core";
import type { MeshOp } from "../../features/legacy/edit3d/ops";
import type { Report } from "../../features/legacy/edit3d/seen";
import type { Reshape } from "../../features/legacy/mlxRules";
import type { Step } from "../api";
import type { ClientChanges } from "./editApi";

export type V3 = [number, number, number];
/** Three rows of four: where an object stands. */
export type Pose = [[number, number, number, number], [number, number, number, number], [number, number, number, number]];

/** Where an object stands on what it hangs on: moved, turned (x, y, z, w), scaled, all about its pivot. */
export interface Place { moved: V3; turned: [number, number, number, number]; scaled: V3; pivot: V3 }

export type Prim =
  | { shape: "plane"; size: [number, number]; squares: [number, number] }
  | { shape: "box"; size: V3 }
  | { shape: "cylinder"; radius: number; height: number; sides: number; ends: boolean }
  | { shape: "sphere"; radius: number; around: number; rings: number };

export type Axes = "world" | "local";
export type Change = { how: "move"; by: V3 } | { how: "turn"; degrees: V3 } | { how: "scale"; by: V3 };
export type MeshStep = { step: "reshape"; edit: Reshape } | { step: "edit"; op: MeshOp };
export interface Reference { path: string; sha256: string; size: number }

export type SceneOp =
  | { op: "addPrimitive"; prim: Prim; name?: string | null; parent?: number | null }
  | { op: "addGroup"; name: string; parent?: number | null }
  | { op: "mesh"; object: number; step: MeshStep }
  | { op: "transform"; objects: number[]; change: Change; axes: Axes }
  | { op: "place"; object: number; place: Place }
  | { op: "pivot"; object: number; pivot: V3 }
  | { op: "origin"; object: number; to: V3 }
  | { op: "rename"; object: number; name: string }
  | { op: "order"; object: number; before: number | null }
  | { op: "reparent"; objects: number[]; parent: number | null; keep: boolean }
  | { op: "hide"; objects: number[]; hidden: boolean }
  | { op: "lock"; objects: number[]; locked: boolean }
  | { op: "export"; objects: number[]; exported: boolean }
  | { op: "duplicate"; objects: number[]; linked: boolean }
  | { op: "independent"; objects: number[] }
  | { op: "group"; objects: number[]; name: string }
  | { op: "remove"; objects: number[] }
  | { op: "merge"; objects: number[] }
  | { op: "split"; object: number; faces: number[] }
  | { op: "collectionAdd"; name: string }
  | { op: "collectionRename"; collection: number; name: string }
  | { op: "collectionRemove"; collection: number }
  | { op: "collectionPut"; collection: number; objects: number[]; inside: boolean }
  | { op: "refRemove"; id: number }
  | { op: "picture"; objects: number[]; picture: number | null }
  | { op: "modAdd"; object: number; shape: ModShape; at?: number | null }
  | { op: "modSet"; object: number; modifier: number; shape: ModShape }
  | { op: "modMove"; object: number; modifier: number; to: number }
  | { op: "modSwitch"; object: number; modifier: number; view?: boolean | null; export?: boolean | null }
  | { op: "modCopy"; object: number; modifier: number }
  | { op: "modRemove"; object: number; modifier: number }
  | { op: "modBake"; object: number }
  | { op: "curveAdd"; curve: Curve; name?: string | null; parent?: number | null }
  | { op: "curveSet"; object: number; curve: Curve };

/** What a modifier builds on what came before it in its object's stack (studio-art scene/stack.rs `Shape`). The
 *  axes are the mesh's own: 0 X, 1 Y, 2 Z. */
export type ModShape =
  | { kind: "mirror"; axis: number; at: number; weld: number }
  | { kind: "array"; count: number; offset: V3; weld: number }
  | { kind: "bevel"; angle: number; width: number; segments: number }
  | { kind: "subdivide"; levels: number; smooth: boolean }
  | { kind: "solidify"; thickness: number; offset: number }
  | { kind: "triangulate" }
  | { kind: "decimate"; keep: number; tolerance: number }
  | { kind: "boolean"; with: number; how: "union" | "difference" | "intersect" }
  | { kind: "deform"; how: "twist" | "bend" | "taper" | "stretch"; axis: number; amount: number; from: number; to: number }
  | { kind: "shrinkwrap"; onto: number; offset: number; reach: number };
export type ModKind = ModShape["kind"];

/** One modifier of an object. `name`: its kind in a word. `view`, `export`: built for the view, for the export. */
export interface Modifier { id: number; name: string; shape: ModShape; view: boolean; export: boolean }

/** `smooth`: the line bends through the point, and not: it turns there sharply. `width`: times the curve's radius. */
export interface CurvePoint { at: V3; smooth: boolean; width: number }
/** A curve object's curve: a line through points with a tube round it (studio-art edit/curve.rs). */
export interface Curve { points: CurvePoint[]; closed: boolean; steps: number; radius: number; sides: number; caps: boolean }

/** A line said while an object was built: by a modifier, or by its base (null). */
export interface BuiltLine { modifier: number | null; text: string }
/** What is said of an object as its modifiers build it. `failed`: the modifier that could not be built, and why;
 *  the mesh is then as far as it was built before that one. */
export interface BuiltSaid { stamp: number; applied: number[]; notes: BuiltLine[]; failed: BuiltLine | null; points: number; faces: number; triangles: number }

export interface SceneObject {
  id: number;
  name: string;
  parent: number | null;
  /** How deep it hangs in the tree. */
  depth: number;
  mesh: number | null;
  kind: "item" | "character" | null;
  /** One more whenever its mesh changes. */
  stamp: number;
  /** The other objects that show the same mesh. */
  linked: number[];
  place: Place;
  /** Its turn as degrees about X, then Y, then Z. */
  degrees: V3;
  world: Pose;
  hidden: boolean;
  locked: boolean;
  exported: boolean;
  picture: number | null;
  vertices: number;
  triangles: number;
  /** The vertex frames of an item mesh and the bones of a character mesh; 0 for the other kind. */
  frames: number;
  bones: number;
  from: string;
  /** What is built on its mesh, in order. */
  modifiers: Modifier[];
  /** A curve object's curve; such an object has no mesh of its own. */
  curve: Curve | null;
  /** The view draws it as its modifiers or its curve build it, not as its own mesh: one more whenever what is built
   *  changes. Null: it is drawn as its own mesh. */
  built: number | null;
}

export interface SceneCollection { id: number; name: string; objects: number[] }
export interface SceneRef { id: number; path: string; size: number; users: number }
export interface SceneCheckpoint { id: number; name: string; at: number; steps: number }

export interface SceneView {
  docId: number;
  title: string;
  revision: number;
  /** The project file a save goes to. */
  file: string | null;
  /** The file it was opened from, when a save does not go there. */
  cameFrom: string | null;
  layout: number;
  /** The scene holds what its project file does not. */
  changed: boolean;
  /** Every object, as the outliner lists them. */
  objects: SceneObject[];
  collections: SceneCollection[];
  refs: SceneRef[];
  steps: string[];
  done: number;
  checkpoints: SceneCheckpoint[];
  notes: string[];
  unkept: string | null;
  damage: string | null;
}

/** `notes` and `review`: what an edit of points and faces says of its own result, and what it did to the joins,
 *  seams, weights and vertex frames, a line each; empty for every other step. */
export interface SceneStepped { view: SceneView; objects: number[]; points: number[]; faces: number[]; notes: string[]; review: string[] }
export interface Stands { id: number; world: Pose }

export interface ExportPart { object: number; name: string; fate: "joined" | "leftOut" | "noMesh"; hidden: boolean; mirrored: boolean; triangles: number }
/** What the game would get of the scene. `stops`: why nothing can be written as it is. */
export interface ExportSeen {
  parts: ExportPart[];
  kind: "item" | "character" | null;
  vertices: number;
  triangles: number;
  frames: number;
  bones: number;
  picture: number | null;
  /** The one exported object's own file goes out as it is. */
  own: boolean;
  stops: string[];
  notes: string[];
}

export type RefFound = { id: number; at: string } & ({ state: "same" } | { state: "changed"; sha256: string; size: number } | { state: "missing"; why: string });

/** A scene's unsaved steps a studio that is not running left. */
export interface SceneKept {
  file: string;
  title: string;
  at: number;
  steps: number;
  done: number;
  objects: number;
  project: string | null;
  how: "stopped" | "closed" | "aside";
  damage: string | null;
  why: string | null;
}

export interface ScenePicture { width: number; height: number; alpha: boolean; rgba: Uint8ClampedArray }

/** The row a scene is linked to: `part`, which mesh of its record when it has several; `picture`, the scene's
 *  picture takes the place of the record's too. */
export interface LinkTo { tableId: number; list: Step[]; row: number; part: number | null; picture: boolean }
export interface LinkPart { mesh: string; held: boolean; texture: string | null; fits: boolean }
export interface LinkFile { path: string; what: "mesh" | "picture"; added: boolean; size: number }
/** What a link changes, or on a look would. */
export interface SceneLinked {
  /** The client's folder. */
  client: string;
  /** The list file whose record names the files, and the record's number there. */
  list: string;
  record: number;
  parts: LinkPart[];
  part: number | null;
  files: LinkFile[];
  notes: string[];
  /** Why the scene cannot be linked as asked. Empty: it can. */
  stops: string[];
  base: string;
  changes: ClientChanges | null;
}

export const sceneApi = {
  new: () => invoke<SceneView>("scene_new"),
  open: (file: string) => invoke<SceneView>("scene_open", { file }),
  view: (docId: number) => invoke<SceneView>("scene_view", { docId }),
  /** Makes `op` the next step. `seen`: the revision it was asked of; a scene that changed since refuses it. */
  step: (docId: number, op: SceneOp, seen?: number) => invoke<SceneStepped>("scene_step", { docId, op, seen: seen ?? null }),
  /** Where the objects would stand after `op`, with nothing changed. */
  wouldStand: (docId: number, op: SceneOp) => invoke<Stands[]>("scene_would_stand", { docId, op }),
  addFile: (docId: number, file: string) => invoke<SceneStepped>("scene_add_file", { docId, file }),
  undo: (docId: number) => invoke<SceneView>("scene_undo", { docId }),
  redo: (docId: number) => invoke<SceneView>("scene_redo", { docId }),
  go: (docId: number, done: number) => invoke<SceneView>("scene_go", { docId, done }),
  checkpoint: (docId: number, name: string) => invoke<SceneView>("scene_checkpoint", { docId, name }),
  restore: (docId: number, checkpoint: number) => invoke<SceneView>("scene_restore", { docId, checkpoint }),
  dropCheckpoint: (docId: number, checkpoint: number) => invoke<SceneView>("scene_checkpoint_drop", { docId, checkpoint }),
  /** One source mesh for a view (edit3d/wire.ts reads it). */
  mesh: (docId: number, mesh: number) => invoke<ArrayBuffer>("scene_mesh", { docId, mesh }),
  /** What the view draws of an object with modifiers, or of a curve (scene/built.ts reads it). */
  built: (docId: number, object: number) => invoke<ArrayBuffer>("scene_built", { docId, object }),
  /** What the view would draw after a step on an object's modifiers or curve, with nothing made. */
  builtSeen: (docId: number, op: SceneOp, seen?: number) => invoke<ArrayBuffer>("scene_built_seen", { docId, op, seen: seen ?? null }),
  /** What the edit `op` would make of the mesh of `object`, with nothing made (edit3d/seen.ts reads it). `seen`:
   *  the revision of the scene it is asked of. */
  editSeen: (docId: number, object: number, op: MeshOp, seen?: number) => invoke<ArrayBuffer>("scene_edit_seen", { docId, object, op, seen: seen ?? null }),
  /** What a source mesh of the scene is checked for. Nothing changes. */
  meshCheck: (docId: number, mesh: number) => invoke<Report>("scene_mesh_check", { docId, mesh }),
  exportSeen: (docId: number) => invoke<ExportSeen>("scene_export_seen", { docId }),
  export: (docId: number, file: string) => invoke<ExportSeen>("scene_export", { docId, file }),
  /** Looks at the link of the scene to a row of a client whose index the page shows as `seen`; with the `base` that
   *  look gave, makes it: the files go into that client's change list as one change. */
  link: (docId: number, to: LinkTo, seen: string, base: string | null) => invoke<SceneLinked>("scene_link", { docId, to, seen, base }),
  save: (docId: number) => invoke<SceneView>("scene_save", { docId }),
  saveAs: (docId: number, file: string) => invoke<SceneView>("scene_save_as", { docId, file }),
  /** Names a picture file in the scene; `relink`: as the file of a picture it names already. */
  refAdd: (docId: number, file: string, relink?: number) => invoke<SceneStepped>("scene_ref_add", { docId, file, relink: relink ?? null }),
  refsFound: (docId: number) => invoke<RefFound[]>("scene_refs_found", { docId }),
  refPicture: async (docId: number, reference: number): Promise<ScenePicture> => {
    const buf = await invoke<ArrayBuffer>("scene_ref_picture", { docId, reference });
    const head = new Uint32Array(buf, 0, 3);
    return { width: head[0]!, height: head[1]!, alpha: head[2] === 1, rgba: new Uint8ClampedArray(buf.slice(12)) };
  },
  /** Closes the scene; without `discard` one that holds unsaved steps is not closed. What could not be cleaned up. */
  close: (docId: number, discard: boolean, seen?: number) => invoke<string[]>("scene_close", { docId, discard, seen }),
  kept: () => invoke<SceneKept[]>("scene_kept"),
  keptOpen: (file: string) => invoke<SceneView>("scene_kept_open", { file }),
  keptDiscard: (file: string) => invoke<void>("scene_kept_discard", { file }),
};
