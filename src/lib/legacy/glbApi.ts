// A row's model, a mesh or a clip of an old client to a new .glb, and back as one change of its change list.

import { invoke } from "@tauri-apps/api/core";
import type { Step } from "../api";
import type { ClientChanges } from "./editApi";

/** A row of a .MON, .MLT, .ITM or .ALT, or a mesh or clip by itself. */
export type GlbOf = { tableId: number; list: Step[]; row: number } | { archiveId: number; entry: number };
export interface GlbExport { name: string; lost: string[]; notes: string[] }
/** `narrow`: no mesh of the client has three weights a vertex, so these got one; `base`: what the dry run was made from. */
export interface GlbReplaced { files: string[]; lost: string[]; filled: string[]; notes: string[]; narrow: boolean; base: string; client: ClientChanges | null }

export const glbApi = {
  /** Without a target, only what the file would leave out. */
  export: (of: GlbOf, seen: string, target: string | null) => invoke<GlbExport>("legacy_glb_export", { of, seen, target }),
  /** Without the `base` a dry run gave, a dry run: nothing changes. */
  replace: (of: GlbOf, seen: string, source: string, three: boolean, base: string | null) => invoke<GlbReplaced>("legacy_glb_replace", { of, seen, source, three, base }),
};
