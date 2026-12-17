// Check client: the damaged and odd files of an open client, each with why. Read only.
// It runs as a job: its progress comes as the job's events, and the check as `legacy-client-check` just before its end.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** One file of a group, as the client's tree shows its path. */
export interface Found {
  entry: number;
  path: string;
  /** Why, for this file; null when the group's words say it. */
  why: string | null;
}

/** Files flagged for one reason, or not checked for one reason. */
export interface Group {
  title: string;
  /** Why, for every file of the group; null when each file says its own. */
  why: string | null;
  files: Found[];
}

export interface ClientCheck {
  client: string;
  files: number;
  /** Files a reader took with nothing flagged. */
  fine: number;
  flagged: Group[];
  /** Files no reader here judged: never counted as fine. */
  notChecked: Group[];
}

interface Checked {
  jobId: number;
  check: ClientCheck;
}

export const checkApi = {
  /** Starts the check of the open client `id`; its job's id. */
  start: (id: number) => invoke<number>("legacy_check_client", { id }),
  onChecked: (cb: (checked: Checked) => void): Promise<UnlistenFn> =>
    listen<Checked>("legacy-client-check", (e) => cb(e.payload)),
};
