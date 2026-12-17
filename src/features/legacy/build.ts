// The build dialog's rules: its title, why Start is off, its progress and its end, in words. Pure:
// no React, no Tauri.
import type { Episode } from "../../lib/legacy/buildApi.ts";
import { formatCount } from "../../lib/format.ts";

/** Rebuild the open client, build one from a folder, or make an empty one. */
export type BuildKind = "rebuild" | "folder" | "new";

export const BUILD_TITLE: Record<BuildKind, string> = {
  rebuild: "Rebuild",
  folder: "Build a client from a folder",
  new: "New empty client",
};

/** The episodes a client is built for, as the dialog offers them. */
export const EPISODES: { episode: Episode; label: string }[] = [
  { episode: 4, label: "EP4" },
  { episode: 5, label: "EP5" },
  { episode: 6, label: "EP6" },
  { episode: 8, label: "EP8" },
];

/** Why Start cannot run yet, or null. A rebuild takes the client's own episode, so it needs none. */
export function startWhy(kind: BuildKind, from: string | null, into: string | null, episode: Episode | null): string | null {
  if (kind === "folder" && !from) return "Choose the folder to build from first";
  if (kind !== "rebuild" && episode === null) return "Choose the episode the client is for first";
  if (!into) return "Choose the folder for the new client first";
  return null;
}

/** "Writing 1,234 of 24,633 files (5%)", then "Reading back …": a job's `done` runs to twice the files. */
export function buildProgressText(job: { done: number; total: number } | undefined): string {
  if (!job?.total) return "Starting…";
  const files = job.total / 2;
  const [step, done] = job.done <= files ? ["Writing", job.done] : ["Reading back", job.done - files];
  return `${step} ${formatCount(done)} of ${formatCount(files)} files (${Math.floor((done / files) * 100)}%)`;
}

/** A build's end in words: one that ended well asks to open the new client; a Cancel or a failure keeps nothing. */
export function endWords(finished: { ok: boolean; cancelled: boolean }): { tone: "ok" | "warn" | "err"; text: string } {
  if (!finished.ok) return { tone: "err", text: "Nothing was kept: the words above say why." };
  if (finished.cancelled) return { tone: "warn", text: "Cancelled: nothing was kept." };
  return { tone: "ok", text: "Done. Open it?" };
}
