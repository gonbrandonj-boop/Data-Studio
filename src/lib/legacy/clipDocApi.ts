// A clip's document (clip_doc.rs): one for a file, whatever views change it. A step (a part kept, another length,
// one bone's key) is a value kept, undone and made again in Rust; the clip goes into the client's change list or
// into a new file as the game's reader reads it, and a clip no step changed is its file byte for byte.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ModelInfo } from "../api";
import type { ClientChanges } from "./editApi";
import type { KeptSteps } from "./meshDocApi";
import type { ClipOp, SpanSeen } from "./clipSteps.ts";

/** A document as its views show it. `steps`: its steps in words, the first `done` in effect; `changed`: the steps
 *  in effect are not what the change list holds; `stale`: the change list holds another file than the one the
 *  steps were made on; `signed`: the file has the ANI_V2 signature. */
export interface ClipDocView {
  docId: number;
  archiveId: number;
  entry: number;
  title: string;
  /** One more whenever the clip changes. */
  revision: number;
  steps: string[];
  done: number;
  changed: boolean;
  stale: boolean;
  notes: string[];
  holders: string[];
  mostSteps: number;
  lastFrame: number;
  seconds: number;
  bones: number;
  rotationKeys: number;
  positionKeys: number;
  signed: boolean;
  /** Steps a studio that stopped left of this clip (step_keep.rs): brought back or discarded when asked. */
  kept: KeptSteps[];
  /** Why this document's steps are not kept on disk, when they are not. */
  unkept: string | null;
  /** Why the last look at the change list failed, when it did: `changed` and `stale` are then what the document
   *  knew before, and nothing of it goes into the list until a look worked. */
  unchecked: string | null;
}

/** `unchecked` is the document's: a look that failed moves no `revision`, and a view shows it all the same. */
export interface ClipDocChanged { docId: number; archiveId: number; entry: number; revision: number; changed: boolean; stale: boolean; unchecked: string | null; holders: string[] }

export const clipDocApi = {
  /** The document of the clip at `entry` of the client `archiveId`; `holder`: the view's own name (its tab). */
  open: (archiveId: number, entry: number, holder: string) => invoke<ClipDocView>("clip_doc_open", { archiveId, entry, holder }),
  /** The document after a look at the change list. */
  view: (docId: number) => invoke<ClipDocView>("clip_doc_view", { docId }),
  step: (docId: number, op: ClipOp) => invoke<ClipDocView>("clip_doc_step", { docId, op }),
  /** What making the frames `first` to `last` `frames` frames apart would do: counted, nothing made. */
  spanSeen: (docId: number, first: number, last: number, frames: number) => invoke<SpanSeen>("clip_doc_span_seen", { docId, first, last, frames }),
  undo: (docId: number) => invoke<ClipDocView>("clip_doc_undo", { docId }),
  redo: (docId: number) => invoke<ClipDocView>("clip_doc_redo", { docId }),
  /** The document again on the file as the change list has it: its steps go. */
  startOver: (docId: number) => invoke<ClipDocView>("clip_doc_start_over", { docId }),
  /** One Replace of the file in the client's change list; `seen`: the client as the page saw it. */
  stage: (docId: number, seen: string) => invoke<{ doc: ClipDocView | null; client: ClientChanges }>("clip_doc_stage", { docId, seen }),
  /** A new clip file, never in a client; its notes. */
  saveAs: (docId: number, target: string) => invoke<string[]>("clip_doc_save_as", { docId, target }),
  release: (holder: string) => invoke<void>("clip_doc_release", { holder }),
  /** How many files of steps a studio that stopped left of the clip: its tab opens the document to say so. */
  left: (archiveId: number, entry: number) => invoke<number>("clip_doc_left", { archiveId, entry }),
  /** The steps of the kept file `file` made the document's again; it must have none of its own. */
  bringBack: (docId: number, file: string) => invoke<ClipDocView>("clip_doc_bring_back", { docId, file }),
  discardKept: (docId: number, file: string) => invoke<ClipDocView>("clip_doc_discard_kept", { docId, file }),
  /** The open clip view `modelId` given the clip as it is now: its document's steps, else the change list's file. */
  reshow: (modelId: number) => invoke<ModelInfo>("legacy_clip_reshow", { modelId }),
  onChanged: (heard: (e: ClipDocChanged) => void): Promise<UnlistenFn> => listen<ClipDocChanged>("clip-doc", (e) => heard(e.payload)),
};
