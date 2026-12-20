// What was copied last, kept by the studio so a paste works after it starts again (src-tauri world_clip.rs keeps it
// in the studio's own folder, `world\clip.json`). The rows are the copy as a paste on another map reads it: each file
// by its name and each place from the copy's middle (crossMap.ts), so nothing here is a row number or a name's index
// of the map it was copied on. What is read back is checked whole before a paste may use it.

import { invoke } from "@tauri-apps/api/core";
import type { CrossBody } from "./crossMap";

/** A copy as the studio keeps it. `rows` is as it was written, by this studio or not: `keptBody` reads it. */
export interface KeptClip { at: number; from: string; rows: unknown; left: string[] }

export const clipApi = {
  get: () => invoke<KeptClip | null>("world_clip"),
  set: (from: string, rows: CrossBody, left: string[]) => invoke<KeptClip>("world_clip_set", { from, rows, left }),
};

/** The most rows of a kept copy a paste takes: more than any copy made on a map page, and few enough to be one edit. */
export const MOST_KEPT_ROWS = 20000;
const SERVER_LISTS = new Set(["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"]);
const CLIENT_LAYERS = new Set(["place", "objects", "effects", "sounds", "portals", "npcs"]);

const isObject = (x: unknown): x is Record<string, unknown> => typeof x === "object" && x !== null && !Array.isArray(x);
/** A row's values: text by column name. */
const isRec = (x: unknown): boolean => isObject(x) && Object.values(x).every((v) => typeof v === "string");

function isServerRow(x: unknown): boolean {
  if (!isObject(x) || typeof x.group !== "string" || typeof x.list !== "string" || !SERVER_LISTS.has(x.list) || !isRec(x.fields)) return false;
  if (x.anyMonster !== undefined && typeof x.anyMonster !== "boolean") return false;
  const n = x.nested;
  return n === null || (isObject(n) && typeof n.key === "string" && Array.isArray(n.rows) && n.rows.every(isRec));
}

const isClientRow = (x: unknown): boolean =>
  isObject(x) && typeof x.group === "string" && typeof x.layer === "string" && CLIENT_LAYERS.has(x.layer) && Number.isInteger(x.list) && typeof x.name === "string" && isRec(x.values);

/** The rows of a kept copy as a paste reads them; null when they are not whole (another program's file, an older
 *  studio's, a damaged one): nothing of such a copy is pasted. */
export function keptBody(rows: unknown): CrossBody | null {
  if (!isObject(rows) || !Array.isArray(rows.server) || !Array.isArray(rows.client)) return null;
  const n = rows.server.length + rows.client.length;
  if (n === 0 || n > MOST_KEPT_ROWS) return null;
  return rows.server.every(isServerRow) && rows.client.every(isClientRow) ? (rows as unknown as CrossBody) : null;
}

/** What a kept copy is, in words: how much, where it was copied and when. */
export function keptWords(clip: Pick<KeptClip, "from" | "at">, body: CrossBody, now: number): string {
  const n = new Set([...body.server, ...body.client].map((r) => r.group)).size, mins = Math.max(0, Math.round((now - clip.at) / 60000));
  const ago = mins < 1 ? "just now" : mins < 60 ? `${mins} min ago` : mins < 48 * 60 ? `${Math.round(mins / 60)} h ago` : `${Math.round(mins / 1440)} days ago`;
  return `${n} thing${n === 1 ? "" : "s"} copied on ${clip.from || "another map"}, ${ago}`;
}
