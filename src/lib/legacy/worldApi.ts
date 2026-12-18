// An old client's map tab (its server .svmap and client .wld): history, saved copies, take back, bring back, problems
// and notes, kept in the studio's own folder (src-tauri commands/world_store.rs, crates/studio-world).

import { invoke } from "@tauri-apps/api/core";
import type { TableState } from "../api";
import type { ClientChanges } from "./editApi";
import type { MapOp } from "./mapEditApi";

/** A map tab: its server map's table, and the client's .wld when it has one. */
export interface MapRef { tableId: number; archiveId: number | null; entry: number | null }
export type Half = "server" | "client";

export interface Change { list: string; row: number | null; words: string }
/** A half as a record found it: its copy, and what changed since the copy before it. */
export interface HalfSave { sha: string; first: boolean; changes: Change[]; more: number }
/** One record: a Save, or the first look at the map. A half it does not name did not change. */
export interface Entry { id: number; at: number; server: HalfSave | null; client: HalfSave | null }
export interface Compared { half: Half; changes: Change[]; more: number }
/** `applied`: the halves that went back; `partial`: one asked for did not, and `message` says why. */
export interface BroughtBack { message: string; table: TableState | null; changes: ClientChanges | null; applied: Half[]; partial: boolean }
export interface Problem { half: Half; list: string; row: number; rule: string; words: string; error: boolean }
export interface Note { id: number; at: number; x: number; z: number; text: string; done: boolean }
/** A proposal file of the map's proposals folder: its text, or why it was not read. */
export interface ProposalFile { name: string; text: string | null; problem: string | null }
export interface Proposals { folder: string; files: ProposalFile[] }

export const worldApi = {
  history: (map: MapRef) => invoke<Entry[]>("world_history", { map }),
  /** `note`: what the user is told besides, as a walked mark written anew. */
  record: (map: MapRef) => invoke<{ entry: Entry | null; note: string | null }>("world_record", { map }),
  compare: (map: MapRef, id: number) => invoke<Compared[]>("world_compare", { map, id }),
  /** `clientHeld`: the tab holds edits of the client's map that are not saved; the command refuses that half then. */
  bringBack: (map: MapRef, id: number, halves: Half[], clientHeld: boolean) => invoke<BroughtBack>("world_bring_back", { map, id, halves, clientHeld }),
  takeBack: (map: MapRef, id: number, clientHeld: boolean) => invoke<BroughtBack>("world_take_back", { map, id, clientHeld }),
  problems: (map: MapRef, base: string | null, ops: MapOp[]) => invoke<Problem[]>("world_problems", { map, base, ops }),
  notes: (map: MapRef) => invoke<Note[]>("world_notes", { map }),
  noteAdd: (map: MapRef, x: number, z: number, text: string) => invoke<Note[]>("world_note_add", { map, x, z, text }),
  noteSet: (map: MapRef, id: number, done: boolean | null, remove: boolean) => invoke<Note[]>("world_note_set", { map, id, done, remove }),
  /** The JSON files of the map's proposals folder (commands/ProposalsPanel.tsx). */
  proposals: (map: MapRef) => invoke<Proposals>("world_proposals", { map }),
  /** Proposal `name` decided: renamed `<name>.done`, so it is not shown again. */
  proposalDone: (map: MapRef, name: string) => invoke<void>("world_proposal_done", { map, name }),
};
