// A picture's document (paint_doc.rs): one for a file, whatever views paint on it. A brush stroke is drawn by the
// page and sent whole when the brush is lifted; strokes are kept, undone and made again in Rust; the picture goes
// into the client's change list or into a new file with only its painted parts written over.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { KeptSteps } from "./meshDocApi";
import type { ClientChanges } from "./editApi";

/** A document as its views show it. `steps`: how many strokes it keeps, the first `done` in effect; `changed`: the
 *  strokes in effect are not what the change list holds; `stale`: the change list holds another file than the one
 *  the strokes were made on. */
export interface PaintDocView {
  docId: number;
  archiveId: number;
  entry: number;
  title: string;
  width: number;
  height: number;
  /** One more whenever the pixels change. */
  revision: number;
  steps: number;
  done: number;
  changed: boolean;
  stale: boolean;
  notes: string[];
  holders: string[];
  mostSteps: number;
  /** Strokes a studio that stopped left of this picture (step_keep.rs): brought back or discarded when asked. */
  kept: KeptSteps[];
  /** Why this document's strokes are not kept on disk, when they are not. */
  unkept: string | null;
  /** Why the last look at the change list failed, when it did: `changed` and `stale` are then what the document
   *  knew before, and nothing of it goes into the list until a look worked. */
  unchecked: string | null;
}

/** `unchecked` is the document's: a look that failed moves no `revision`, and a view shows it all the same. */
export interface PaintDocChanged { docId: number; archiveId: number; entry: number; revision: number; changed: boolean; stale: boolean; unchecked: string | null; holders: string[] }

/** A document's pixels as they were at `revision`. */
export interface PaintPixels { revision: number; width: number; height: number; rgba: Uint8ClampedArray }

/** What `paint_doc_pixels` answers: the revision (8 bytes), width and height (4 each), then RGBA. */
export function readPixels(buf: ArrayBuffer): PaintPixels {
  if (buf.byteLength < 16) throw new Error("The picture did not arrive whole.");
  const v = new DataView(buf);
  const [revision, width, height] = [v.getUint32(0, true) + v.getUint32(4, true) * 2 ** 32, v.getUint32(8, true), v.getUint32(12, true)];
  if (buf.byteLength !== 16 + width * height * 4) throw new Error("The picture did not arrive whole.");
  return { revision, width, height, rgba: new Uint8ClampedArray(buf, 16) };
}

export const paintDocApi = {
  /** The document of the picture `slot` of the open model `modelId`; `holder`: the view's own name (its tab). */
  open: (modelId: number, slot: number, holder: string) => invoke<PaintDocView>("paint_doc_open", { modelId, slot, holder }),
  /** The document after a look at the change list. */
  view: (docId: number) => invoke<PaintDocView>("paint_doc_view", { docId }),
  pixels: async (docId: number) => readPixels(await invoke<ArrayBuffer>("paint_doc_pixels", { docId })),
  /** One stroke: the rectangle at (`x`, `y`) has the pixels `rgba` from now on. */
  stroke: (docId: number, at: { x: number; y: number; width: number; height: number }, rgba: Uint8Array) =>
    invoke<PaintDocView>("paint_doc_stroke", rgba, { headers: { doc: String(docId), x: String(at.x), y: String(at.y), width: String(at.width), height: String(at.height) } }),
  undo: (docId: number) => invoke<PaintDocView>("paint_doc_undo", { docId }),
  redo: (docId: number) => invoke<PaintDocView>("paint_doc_redo", { docId }),
  /** The document again on the file as the change list has it: its strokes go. */
  startOver: (docId: number) => invoke<PaintDocView>("paint_doc_start_over", { docId }),
  /** One Replace of the file in the client's change list; `seen`: the client as the page saw it. */
  stage: (docId: number, seen: string) => invoke<{ doc: PaintDocView | null; client: ClientChanges }>("paint_doc_stage", { docId, seen }),
  /** A new file in the form of the one the strokes began on, never in a client; its notes. */
  saveAs: (docId: number, target: string) => invoke<string[]>("paint_doc_save_as", { docId, target }),
  release: (holder: string) => invoke<void>("paint_doc_release", { holder }),
  /** The strokes of the kept file `file` painted again; the document must have none of its own. */
  bringBack: (docId: number, file: string) => invoke<PaintDocView>("paint_doc_bring_back", { docId, file }),
  discardKept: (docId: number, file: string) => invoke<PaintDocView>("paint_doc_discard_kept", { docId, file }),
  onChanged: (heard: (e: PaintDocChanged) => void): Promise<UnlistenFn> => listen<PaintDocChanged>("paint-doc", (e) => heard(e.payload)),
};
