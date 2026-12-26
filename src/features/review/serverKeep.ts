// Values typed for the server's database (serverDrafts.ts) kept on the disk, in the client's own work folder, so a
// studio that stops loses none of them: written on every change, newest only, and brought back when the client opens
// again. They come back as what they were, typed and waiting: nothing is sent but by Review changes.
import { invoke } from "@tauri-apps/api/core";
import { isCommandError } from "../../lib/api";
import { useApp } from "../../stores/app";
import { markWaiting } from "../../components/QuickServer";
import { latestOnly } from "../table/typedKeep";
import { draftsFromKept, keptWords, useServerDrafts, type ServerDraft } from "./serverDrafts";

type Kept = Record<number, ServerDraft> | null;
const senders = new Map<number, (kept: Kept) => void>();
const said = new Set<number>();
/** The clients asked for what was left, and those answered: nothing is written for a client before its answer, so
 *  what a stopped studio left is never replaced by an empty list before it was read. */
const asked = new Set<number>();
const ready = new Set<number>();

/** The newest drafts of one client go to the disk, one write at a time; a refusal is said once. */
function send(archiveId: number, kept: Kept): void {
  let to = senders.get(archiveId);
  if (!to) {
    const write = (k: Kept) =>
      invoke("legacy_server_typed_keep", { archiveId, kept: k === null ? null : JSON.stringify(k) }).catch((e: unknown) => {
        if (!isCommandError(e) || said.has(archiveId)) return;
        said.add(archiveId);
        useApp.getState().toast("warn", `The values typed for the server's database are not kept for crash recovery: ${e.message}`, true);
      });
    senders.set(archiveId, (to = latestOnly(write)));
  }
  to(kept);
}

const when = (ms: number): string => new Date(ms).toLocaleString();

/** What a studio that stopped left for the client `archiveId`, brought back once: over nothing typed since. */
async function bringBack(archiveId: number): Promise<void> {
  if (asked.has(archiveId)) return;
  asked.add(archiveId);
  try {
    // A studio that keeps none (the browser preview) says nothing; a file that was not read is named, and stays.
    const found = await invoke<string | null>("legacy_server_typed_found", { archiveId }).catch((e: unknown) => {
      if (isCommandError(e)) useApp.getState().toast("warn", `Values typed for the server's database were kept when the studio stopped, and could not be read back: ${e.message}`, true);
      return null;
    });
    if (!found) return;
    let kept: unknown = null;
    try {
      kept = JSON.parse(found);
    } catch {
      kept = null;
    }
    const { drafts, bad } = draftsFromKept(kept);
    const mine = useServerDrafts.getState().drafts[archiveId] ?? {};
    const back = Object.fromEntries(Object.entries(drafts).filter(([mob]) => !(Number(mob) in mine)));
    if (Object.keys(back).length === 0 && bad === 0) return;
    useServerDrafts.setState((s) => ({ drafts: { ...s.drafts, [archiveId]: { ...back, ...s.drafts[archiveId] } } }));
    markWaiting(archiveId);
    useApp.getState().toast("warn", keptWords(back, bad, when), true);
  } finally {
    // From here on every change is written; what was typed while the answer was on its way goes first.
    ready.add(archiveId);
    const now = useServerDrafts.getState().drafts[archiveId];
    if (now) send(archiveId, now);
  }
}

let started = false;
/** Started once by the window: keeps every change of the drafts, and asks for what was left when a client opens. */
export function startServerKeep(): void {
  if (started) return;
  started = true;
  useServerDrafts.subscribe((now, was) => {
    for (const id of new Set([...Object.keys(now.drafts), ...Object.keys(was.drafts)].map(Number))) {
      if (now.drafts[id] !== was.drafts[id] && ready.has(id)) send(id, now.drafts[id] ?? null);
    }
  });
  const open = (ids: string[]) => ids.forEach((id) => void bringBack(Number(id)));
  open(Object.keys(useApp.getState().archives));
  useApp.subscribe((now, was) => {
    if (now.archives !== was.archives) open(Object.keys(now.archives));
  });
}
