// An old client's map tab (its server .svmap and client .wld): history, saved copies, take back, bring back, problems,
// notes and the outline's folders and labels, kept in the studio's own folder (src-tauri commands/world_store.rs,
// crates/studio-world).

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
/** One record: a Save, the first look at the map, or a snapshot. A half a save does not name did not change; a
 *  snapshot names every half the map had and has a `name`, which the oldest records going does not take out. */
export interface Entry { id: number; at: number; server: HalfSave | null; client: HalfSave | null; name?: string }
export interface Compared { half: Half; changes: Change[]; more: number }
/** `applied`: the halves that went back; `partial`: one asked for did not, and `message` says why. */
export interface BroughtBack { message: string; table: TableState | null; changes: ClientChanges | null; applied: Half[]; partial: boolean }
export interface Problem { half: Half; list: string; row: number; rule: string; words: string; error: boolean }
export interface Note { id: number; at: number; x: number; z: number; text: string; done: boolean }
/** A folder the user made in the map's outline. */
/** A folder of the editor's own, and a layer: `hidden`, its rows are not drawn; `locked`, they are not changed. */
export interface OutlineFolder { id: number; name: string; hidden?: boolean; locked?: boolean }
/** A row put in a folder or given a label: `name` and `at` are what it held then and `of` how many rows its list had,
 *  to find it again after rows shift. `gone`: no row of the map was it when this was kept. */
export interface OutlineThing { list: string; row: number; name: string; at: [number, number, number] | null; folder: number | null; label: string; of: number; gone: boolean }
/** The map's outline as the user arranged it: `group` is how the list is grouped, `closed` the groups shown closed. */
export interface Outline { folders: OutlineFolder[]; things: OutlineThing[]; group: string; closed: string[] }
/** A proposal file of the map's proposals folder: its text, or why it was not read. */
export interface ProposalFile { name: string; text: string | null; problem: string | null }
export interface Proposals { folder: string; files: ProposalFile[] }

/** The client half's edits a tab had not saved, as kept on the disk: `draft` is the tab's own record of them. */
export interface ClientLeft { at: number; base: string; count: number; draft: unknown }
/** The server half a tab had not saved: when it was kept, and what bringing it back changes in the map as it is now. */
export interface ServerLeft { at: number; changes: Change[]; more: number }
/** What is kept of a map's unsaved edits; a half that is kept and does not read is its problem. */
export interface Unsaved { client: ClientLeft | null; clientProblem: string | null; server: ServerLeft | null; serverProblem: string | null }

/** What a map's history holds on the disk; past `mostRecords` the oldest saves go by themselves. */
export interface Kept { records: number; snapshots: number; copies: number; bytes: number; mostRecords: number; mostSnapshots: number }

export const worldApi = {
  kept: (map: MapRef) => invoke<Kept>("world_kept", { map }),
  /** Keeps the newest `keep` saves, every snapshot and each half's last copy; the older are removed. */
  trim: (map: MapRef, keep: number) => invoke<Kept>("world_trim", { map, keep }),
  /** The edits of the map that a tab had not saved when the studio stopped (world_unsaved.rs). */
  unsaved: (map: MapRef) => invoke<Unsaved>("world_unsaved", { map }),
  unsavedKeepClient: (map: MapRef, base: string, count: number, draft: unknown) => invoke<void>("world_unsaved_keep_client", { map, base, count, draft }),
  /** Keeps the server map as its table holds it while it has edits; with none, drops what was kept. True: kept. */
  unsavedKeepServer: (map: MapRef) => invoke<boolean>("world_unsaved_keep_server", { map }),
  unsavedDrop: (map: MapRef, half: Half) => invoke<void>("world_unsaved_drop", { map, half }),
  unsavedBackServer: (map: MapRef) => invoke<BroughtBack>("world_unsaved_back_server", { map }),
  /** The maps of the client that hold unsaved edits kept from an earlier run, by number. */
  unsavedList: (archiveId: number) => invoke<number[]>("world_unsaved_list", { archiveId }),
  history: (map: MapRef) => invoke<Entry[]>("world_history", { map }),
  /** `note`: what the user is told besides, as a walked mark written anew. */
  record: (map: MapRef) => invoke<{ entry: Entry | null; note: string | null }>("world_record", { map }),
  compare: (map: MapRef, id: number) => invoke<Compared[]>("world_compare", { map, id }),
  /** `clientHeld`: the tab holds edits of the client's map that are not saved; the command refuses that half then. */
  bringBack: (map: MapRef, id: number, halves: Half[], clientHeld: boolean) => invoke<BroughtBack>("world_bring_back", { map, id, halves, clientHeld }),
  takeBack: (map: MapRef, id: number, clientHeld: boolean) => invoke<BroughtBack>("world_take_back", { map, id, clientHeld }),
  /** Keeps the map as saved now under `name`; the history after it, newest first. */
  snapshot: (map: MapRef, name: string) => invoke<Entry[]>("world_snapshot", { map, name }),
  /** Another name for the snapshot `id`; an empty one makes it a record like any other. The history, newest first. */
  snapshotName: (map: MapRef, id: number, name: string) => invoke<Entry[]>("world_snapshot_name", { map, id, name }),
  problems: (map: MapRef, base: string | null, ops: MapOp[]) => invoke<Problem[]>("world_problems", { map, base, ops }),
  notes: (map: MapRef) => invoke<Note[]>("world_notes", { map }),
  noteAdd: (map: MapRef, x: number, z: number, text: string) => invoke<Note[]>("world_note_add", { map, x, z, text }),
  noteSet: (map: MapRef, id: number, done: boolean | null, remove: boolean) => invoke<Note[]>("world_note_set", { map, id, done, remove }),
  /** The map's outline as it was last kept; an empty one when none was. */
  outline: (map: MapRef) => invoke<Outline>("world_outline", { map }),
  /** Keeps `outline` whole, or refuses it whole; what was written comes back, trimmed and without rows that hold nothing. */
  outlineSet: (map: MapRef, outline: Outline) => invoke<Outline>("world_outline_set", { map, outline }),
  /** The JSON files of the map's proposals folder (commands/ProposalsPanel.tsx). */
  proposals: (map: MapRef) => invoke<Proposals>("world_proposals", { map }),
  /** Proposal `name` decided: renamed `<name>.done`, so it is not shown again. */
  proposalDone: (map: MapRef, name: string) => invoke<void>("world_proposal_done", { map, name }),
};
