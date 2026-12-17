// The commands that make, open and apply an old client's patches: `ps` and four digits, a Stored ZIP
// of update.sah and update.saf in EP4's form. Making one starts a job; its progress and end come as the job's events.

import { invoke } from "@tauri-apps/api/core";
import type { ClientChanges } from "./editApi";

/** What a patch of the open client's saved changes since its last patch would hold, and the number it is offered. */
export interface PatchPlan {
  number: number;
  /** CurrentVersion of the Version.ini beside data.sah (EP4, EP5). */
  versionIni: number | null;
  /** The number of the last patch made here of this client. */
  last: number | null;
  /** What the changes are counted from, in words; null: nothing to count them from. */
  since: string | null;
  /** The first files it would hold (`Data\…`); `count` of them in all. */
  files: string[];
  count: number;
  bytes: number;
  /** What was deleted or renamed since: a patch cannot delete, so these stay on players' clients. */
  deleted: string[];
  deletedCount: number;
  /** Changes in the change list not saved yet: a patch holds none of them. */
  unsaved: number;
  /** The index the plan was read from: a patch of another is refused. */
  indexSha256: string;
}

/** Where a new patch's files come from. */
export type PatchFrom =
  | { kind: "client"; id: number; seen: string }
  | { kind: "patch"; id: number; seen: string; patch: string; token: string }
  | { kind: "folder"; folder: string };

/** A patch being made: its job, and the patch, there once the job ends well. */
export interface MakingPatch {
  jobId: number;
  patch: string;
}

interface PatchFile {
  /** Its path in the client (`Data\…`). */
  path: string;
  size: number;
  /** Whether the open client has a file there, which it replaces; null with no client. */
  replaces: boolean | null;
}

/** A patch, read only. */
export interface PatchView {
  path: string;
  name: string;
  /** The number its name gives (ps0056.patch); null for another name. */
  number: number | null;
  files: PatchFile[];
  bytes: number;
  /** An old tool's Deflate patch. */
  deflated: boolean;
  /** The patch as it was read: an apply or a patch made of another is refused. */
  token: string;
  /** The index of the client `replaces` was read against. */
  indexSha256: string | null;
}

export const patchApi = {
  plan: (id: number) => invoke<PatchPlan>("legacy_patch_plan", { id }),
  /** Makes patch `number` of `from` in the folder `out`, dated `at` (the local time, as saves name it). */
  make: (from: PatchFrom, out: string, number: number, at: string) => invoke<MakingPatch>("legacy_patch_make", { from, out, number, at }),
  /** The patch `path`, read only; with the open client `id`, which of its files it replaces. */
  open: (path: string, id: number | null) => invoke<PatchView>("legacy_patch_open", { path, id }),
  /** Applies `patches` (each as it was shown) to the client's change list, in number order. */
  apply: (id: number, seen: string, patches: { path: string; token: string }[]) => invoke<ClientChanges>("legacy_patch_apply", { id, seen, patches }),
  /** The patch's folder in Explorer. */
  show: (path: string) => invoke<void>("legacy_patch_show", { path }),
};
