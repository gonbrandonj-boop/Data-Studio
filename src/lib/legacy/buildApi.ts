// The commands that write a new old client without a project: Rebuild of an open client, Build from
// a folder of its files, and New empty client. Each starts a job; its progress and end come as the job's events.

import { invoke } from "@tauri-apps/api/core";

/** The episode a new client is built for: its layout (EP8's has a `data` root and version 1) and the 4 GiB rule. */
export type Episode = 4 | 5 | 6 | 8;

/** A build that started: its job, and the new client's data.sah once it ends well. What it wrote and left out is in
 *  the job's last words. */
export interface Building {
  jobId: number;
  sah: string;
}

export const buildApi = {
  /** Rebuilds the open client `id` into the empty folder `out`. */
  rebuild: (id: number, out: string) => invoke<Building>("legacy_rebuild", { id, out }),
  /** Builds a client of every file below `input` into `out`, for `episode`. */
  build: (input: string, episode: Episode, out: string) => invoke<Building>("legacy_build", { input, episode, out }),
  /** Makes a new empty client in `out`, for `episode`. */
  newClient: (episode: Episode, out: string) => invoke<Building>("legacy_new_client", { episode, out }),
};
