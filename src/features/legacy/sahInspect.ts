// The recipe editor's pure parts: a hint's JSON Patch applied to the recipe's text, and the list of key profile files
// used lately. For the Keys dialog and its tests.
import type { SahPatchOp } from "../../lib/api.ts";

/** A JSON Pointer's parts (RFC 6901): `~1` is `/`, `~0` is `~`. */
const pointer = (path: string) => {
  if (!path.startsWith("/")) throw new Error(`the patch path "${path}" does not start with /`);
  return path.slice(1).split("/").map((p) => p.replaceAll("~1", "/").replaceAll("~0", "~"));
};

/** `text` (a recipe's JSON) with `patch` applied: add, remove and replace of members and array elements, as the
 * engine's hints use; the result pretty-printed. Throws, changing nothing, when the text is not JSON or a path leads
 * nowhere. */
export function applyPatch(text: string, patch: SahPatchOp[]): string {
  const doc: unknown = JSON.parse(text);
  const root = { doc };
  for (const op of patch) {
    const parts = ["doc", ...pointer(op.path)];
    const last = parts.pop()!;
    let at: unknown = root;
    for (const p of parts) {
      at = at && typeof at === "object" ? (at as Record<string, unknown>)[p] : undefined;
    }
    if (!at || typeof at !== "object") throw new Error(`the patch path "${op.path}" leads nowhere`);
    if (Array.isArray(at)) {
      const n = last === "-" && op.op === "add" ? at.length : Number(last);
      const ok = Number.isInteger(n) && n >= 0 && (op.op === "add" ? n <= at.length : n < at.length);
      if (!ok) throw new Error(`the patch path "${op.path}" leads nowhere`);
      if (op.op === "add") at.splice(n, 0, op.value);
      else if (op.op === "replace") at[n] = op.value;
      else at.splice(n, 1);
    } else {
      const o = at as Record<string, unknown>;
      if (op.op !== "add" && !(last in o)) throw new Error(`the patch path "${op.path}" leads nowhere`);
      if (op.op === "remove") delete o[last];
      else o[last] = op.value;
    }
  }
  return JSON.stringify(root.doc, null, 2);
}

/** Where localStorage keeps the key profile files used lately. */
export const RECENT_PROFILES = "studio.sahProfiles";

/** The most profile files remembered. */
const MAX_RECENT = 12;

/** The profile files kept (`stored` as localStorage holds it), with `path` first; bad entries left out. */
export function withRecent(stored: string | null, path: string | null): string[] {
  let kept: string[] = [];
  try {
    const read: unknown = stored ? JSON.parse(stored) : [];
    kept = Array.isArray(read) ? read.filter((p): p is string => typeof p === "string") : [];
  } catch {
    kept = [];
  }
  return (path ? [path, ...kept.filter((p) => p !== path)] : kept).slice(0, MAX_RECENT);
}

/** A head of bytes in hex, grouped by 4 bytes for reading. */
export const hexGroups = (head: string) => head.match(/.{1,8}/g)?.join(" ") ?? "";
