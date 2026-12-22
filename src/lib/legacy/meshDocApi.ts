// An item mesh's document (mesh_doc.rs): one for a file, whatever views show it. Its steps are made, undone and made
// again in Rust; a preview is shown and never saved; its mesh goes into the client's change list or into a new file.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Reshape } from "../../features/legacy/mlxRules";
import type { ModelInfo } from "../api";
import type { ClientChanges } from "./editApi";
import type { ClientPart } from "./stageApi";

/** A document as its views show it. `steps`: each in words, the first `done` in effect; `preview`: the edit shown and
 *  not made; `changed`: the steps in effect are not what the change list holds; `stale`: the change list holds another
 *  file than the one the steps were made on. */
export interface MeshDocView {
  docId: number;
  archiveId: number;
  entry: number;
  title: string;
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
}

/** A document changed: told to every view, the one that changed it too. `revision` moves with what it shows. */
export interface MeshDocChanged { docId: number; archiveId: number; entry: number; revision: number; changed: boolean; stale: boolean; holders: string[] }

/** The file a view edits: by its entry (its own tab) or by the path a row names it by. */
export type MeshDocFile = { entry: number } | { path: string };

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
  /** A new file, never in a client; its notes. */
  saveAs: (docId: number, target: string) => invoke<string[]>("mesh_doc_save_as", { docId, target }),
  release: (holder: string) => invoke<void>("mesh_doc_release", { holder }),
  onChanged: (heard: (e: MeshDocChanged) => void): Promise<UnlistenFn> => listen<MeshDocChanged>("mesh-doc", (e) => heard(e.payload)),
  /** The file's own view `modelId` drawn anew from its document; api.modelFrame gives its meshes. */
  reshow: (modelId: number) => invoke<ModelInfo>("legacy_model_reshow", { modelId }),
  /** A row's view `modelId` drawn anew from its parts' documents, in no clip's pose. */
  reshowParts: (modelId: number, archiveId: number, parts: ClientPart[]) => invoke<ModelInfo>("legacy_model_reshow_parts", { modelId, archiveId, parts }),
};
