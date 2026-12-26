// An item or character mesh's document (mesh_doc.rs): one for a file, whatever views show it. Its steps are made, undone and made
// again in Rust; a preview is shown and never saved; its mesh goes into the client's change list or into a new file.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Reshape } from "../../features/legacy/mlxRules";
import type { ModelInfo } from "../api";
import type { ClientChanges } from "./editApi";
import type { ClientPart } from "./stageApi";
import type { MeshOp } from "../../features/legacy/edit3d/ops";
import type { Report } from "../../features/legacy/edit3d/seen";

/** Steps a studio that stopped left of a file (mesh_doc_keep.rs): brought back or discarded when asked. `fits`: they
 *  began on the file the document shows; `why`: why they cannot be brought back; `torn`: the end was not whole. */
import type { KeptSteps } from "./keptWords";
export type { KeptSteps };

/** A document as its views show it. `steps`: each in words, the first `done` in effect; `preview`: the edit shown and
 *  not made; `changed`: the steps in effect are not what the change list holds; `stale`: the change list holds another
 *  file than the one the steps were made on. */
export interface MeshDocView {
  docId: number;
  archiveId: number;
  entry: number;
  title: string;
  kind: "item" | "character";
  /** The bones a character mesh's points are weighted to; 0 for an item mesh. */
  bones: number;
  /** One more whenever the ids of points and faces start anew: a selection made before means nothing after. */
  ids: number;
  revision: number;
  vertices: number;
  triangles: number;
  frames: number;
  steps: string[];
  done: number;
  preview: string | null;
  changed: boolean;
  stale: boolean;
  notes: string[];
  views: number;
  /** The tabs that have it open, each by its key. */
  holders: string[];
  mostSteps: number;
  kept: KeptSteps[];
  /** Why this document's steps are not kept on disk, when they are not. */
  unkept: string | null;
  /** Why the last look at the change list failed, when it did: `changed` and `stale` are then what the document
   *  knew before, and nothing of it goes into the list until a look worked. */
  unchecked: string | null;
}

/** A document changed: told to every view, the one that changed it too. `revision` moves with what it shows;
 *  `unchecked` is the document's, which a look that failed sets without moving `revision`. */
export interface MeshDocChanged { docId: number; archiveId: number; entry: number; revision: number; changed: boolean; stale: boolean; unchecked: string | null; holders: string[] }

/** The file a view edits: by its entry (its own tab) or by the path a row names it by. */
export type MeshDocFile = { entry: number } | { path: string };

/** The endings of the model files a mesh is exported as and replaced from. */
export const MODEL_ENDINGS = ["glb", "gltf", "fbx", "obj"];

export const meshDocApi = {
  /** `holder`: the view's own name (its tab), by which `release` lets go of every document it opened. */
  open: (archiveId: number, file: MeshDocFile, holder: string) =>
    invoke<MeshDocView>("mesh_doc_open", { archiveId, entry: "entry" in file ? file.entry : null, path: "path" in file ? file.path : null, holder }),
  /** The document after a look at the change list: one with no step shows the file the list has now. */
  view: (docId: number) => invoke<MeshDocView>("mesh_doc_view", { docId }),
  /** Every document of the client looks at its change list, which changed; each one the look changed is told. */
  look: (archiveId: number) => invoke<MeshDocView[]>("mesh_doc_look", { archiveId }),
  /** Shows `edit` without making it; null shows the steps alone. */
  preview: (docId: number, edit: Reshape | null) => invoke<MeshDocView>("mesh_doc_preview", { docId, edit }),
  apply: (docId: number, edit: Reshape) => invoke<MeshDocView>("mesh_doc_apply", { docId, edit }),
  undo: (docId: number) => invoke<MeshDocView>("mesh_doc_undo", { docId }),
  redo: (docId: number) => invoke<MeshDocView>("mesh_doc_redo", { docId }),
  /** The document again on the file as the change list has it: its steps go. */
  startOver: (docId: number) => invoke<MeshDocView>("mesh_doc_start_over", { docId }),
  /** One Replace of the file in the client's change list; `seen`: the client as the page saw it. `doc` is null when
   *  the document's last view closed while it went in. */
  stage: (docId: number, seen: string) => invoke<{ doc: MeshDocView | null; client: ClientChanges }>("mesh_doc_stage", { docId, seen }),
  /** The mesh of a model file (.glb, .gltf, .fbx, .obj) as the document's next step: an .fbx is read in the jailed
   *  helper. Nothing goes into the change list; Undo gives the mesh before back. */
  replaceFrom: (docId: number, source: string) => invoke<MeshDocView>("mesh_doc_replace_from", { docId, source }),
  /** One edit of points or faces as the document's next step (mesh_doc_edit.rs); `ids`: the document's ids number the
   *  selection was made under. `points` and `faces`: what the step made or left selected. */
  edit: (docId: number, ids: number, op: MeshOp) => invoke<{ doc: MeshDocView; points: number[]; faces: number[]; notes: string[]; review: string[] }>("mesh_doc_edit", { docId, ids, op }),
  /** What `op` would make, with nothing made: no step, the document as it was (edit3d/seen.ts reads it). Refused
   *  in the words the step would be refused in. */
  editSeen: (docId: number, ids: number, op: MeshOp) => invoke<ArrayBuffer>("mesh_doc_edit_seen", { docId, ids, op }),
  /** What the document's mesh is checked for, as it is with its steps in effect. Nothing changes. */
  check: (docId: number) => invoke<Report>("mesh_doc_check", { docId }),
  /** The document's mesh with its steps in effect, for the editing view (edit3d/wire.ts reads it). */
  mesh: (docId: number) => invoke<ArrayBuffer>("mesh_doc_mesh", { docId }),
  bringBack: (docId: number, file: string) => invoke<MeshDocView>("mesh_doc_bring_back", { docId, file }),
  discardKept: (docId: number, file: string) => invoke<MeshDocView>("mesh_doc_discard_kept", { docId, file }),
  /** The document as a source project, a new file: the file its steps began on and every step. Its notes. */
  saveProject: (docId: number, target: string) => invoke<string[]>("mesh_doc_save_project", { docId, target }),
  /** The steps of a source project into a document that has none of its own. */
  loadProject: (docId: number, source: string) => invoke<MeshDocView>("mesh_doc_load_project", { docId, source }),
  /** A new file, never in a client; its notes. */
  saveAs: (docId: number, target: string) => invoke<string[]>("mesh_doc_save_as", { docId, target }),
  release: (holder: string) => invoke<void>("mesh_doc_release", { holder }),
  onChanged: (heard: (e: MeshDocChanged) => void): Promise<UnlistenFn> => listen<MeshDocChanged>("mesh-doc", (e) => heard(e.payload)),
  /** The file's own view `modelId` drawn anew from its document; api.modelFrame gives its meshes. */
  reshow: (modelId: number) => invoke<ModelInfo>("legacy_model_reshow", { modelId }),
  /** A row's view `modelId` drawn anew from its parts' documents, in no clip's pose. */
  reshowParts: (modelId: number, archiveId: number, parts: ClientPart[]) => invoke<ModelInfo>("legacy_model_reshow_parts", { modelId, archiveId, parts }),
};
