// The dungeon builder's rules: the grid a piece snaps to, the edits each button makes, and Undo. Pure: no imports but
// types, so the tests run it.

import type { DungeonOp, DungeonPiece, V3 } from "../../../lib/legacy/dungeonApi";

/** The grid sizes offered, in the game's steps. */
export const GRIDS = [0.5, 1, 2, 4, 8] as const;

/** What the panel keeps of its edits: the file they began on (its SHA-256 and name), the client's index as read, and
 *  the edits. */
export interface DungeonDraft {
  base: string | null;
  name: string | null;
  seen: string | null;
  ops: DungeonOp[];
}

export const NO_DUNGEON_DRAFT: DungeonDraft = { base: null, name: null, seen: null, ops: [] };

/** `v` on the grid of side `grid`. */
export const snap = (v: number, grid: number): number => (grid > 0 ? Math.round(v / grid) * grid : v);

/** A move of `p` by `steps` grid steps on each axis, after which its low corner is on the grid. */
export function moveOp(p: DungeonPiece, steps: V3, grid: number): DungeonOp {
  const by = p.min.map((m, k) => snap(m, grid) - m + steps[k]! * grid) as V3;
  return { op: "move", node: p.node, object: p.object, by };
}

export const turnOp = (p: DungeonPiece, quarters: number): DungeonOp => ({ op: "turn", node: p.node, object: p.object, quarters });

export const deleteOp = (p: DungeonPiece): DungeonOp => ({ op: "delete", node: p.node, object: p.object });

/** A copy of `p` of the dungeon at entry `from` (named `fromName`; null for this one) with its low corner at `at` on
 *  the grid. */
export function placeOp(p: DungeonPiece, from: { entry: number; name: string } | null, at: V3, grid: number, quarters: number, solid: boolean): DungeonOp {
  return {
    op: "place",
    from: from?.entry ?? null,
    fromName: from?.name ?? null,
    source: { node: p.node, object: p.object, mesh: null },
    at: at.map((v) => snap(v, grid)) as V3,
    quarters,
    solid,
  };
}

/** The piece an edit leaves selected: a placed piece is the root's last object; a deleted one leaves none. */
export function selectedAfter(op: DungeonOp, pieces: DungeonPiece[]): DungeonPiece | null {
  if (op.op === "delete") return null;
  if (op.op === "place") return pieces.filter((p) => p.node === 0).at(-1) ?? null;
  return pieces.find((p) => p.node === op.node && p.object === op.object) ?? null;
}

/** `d` with `op` after its edits; the first edit keeps the file it was made on. */
export const withDungeonOp = (d: DungeonDraft, read: { base: string; name: string; seen: string }, op: DungeonOp): DungeonDraft =>
  d.ops.length ? { ...d, ops: [...d.ops, op] } : { base: read.base, name: read.name, seen: read.seen, ops: [op] };

/** `d` without its last edit; none left begins again on the file as it is then. */
export const undoDungeon = (d: DungeonDraft): DungeonDraft => (d.ops.length > 1 ? { ...d, ops: d.ops.slice(0, -1) } : NO_DUNGEON_DRAFT);

/** Where a dungeon's unsaved edits are kept, so closing its map tab or the studio loses none: by the client's path and
 *  the .DG's name (a tab's number is new each time it opens), after the client map draft's `map-client:` key. */
export const dungeonDraftKey = (clientPath: string, dg: string): string => `map-client:dungeon:${clientPath.toLowerCase()}|${dg.toLowerCase()}`;

const text = (v: unknown): v is string | null => v === null || typeof v === "string";
const whole = (v: unknown): v is number => Number.isSafeInteger(v) && (v as number) >= 0;
const turns = (v: unknown): v is number => Number.isSafeInteger(v);
const v3 = (v: unknown): v is V3 => Array.isArray(v) && v.length === 3 && v.every((n) => typeof n === "number" && Number.isFinite(n));

/** Edit `o` read back with its fields checked, only the ones it has; null when it is not an edit the panel makes. */
function opOf(o: unknown): DungeonOp | null {
  if (typeof o !== "object" || o === null) return null;
  const r = o as Record<string, unknown>;
  if (r.op !== "place") {
    if (!whole(r.node) || !whole(r.object)) return null;
    const at = { node: r.node, object: r.object };
    if (r.op === "move") return v3(r.by) ? { op: "move", ...at, by: [...r.by] as V3 } : null;
    if (r.op === "turn") return turns(r.quarters) ? { op: "turn", ...at, quarters: r.quarters } : null;
    return r.op === "delete" ? { op: "delete", ...at } : null;
  }
  const src = r.source as Record<string, unknown> | null | undefined;
  if (typeof src !== "object" || src === null || !whole(src.node) || !whole(src.object) || !(src.mesh === null || whole(src.mesh))) return null;
  if (!(r.from === null || whole(r.from)) || !text(r.fromName) || !v3(r.at) || !turns(r.quarters) || typeof r.solid !== "boolean") return null;
  return { op: "place", from: r.from, fromName: r.fromName, source: { node: src.node, object: src.object, mesh: src.mesh }, at: [...r.at] as V3, quarters: r.quarters, solid: r.solid };
}

/** A kept draft read back, every edit's fields checked. Nothing kept is none; anything else that is not a draft (another
 *  version's, or edited by hand) is none too, its words given to `dropped` so that it is said and taken out once,
 *  not refused on each edit. The backend checks each edit again when it applies it. */
export function readDungeonDraft(raw: string | null, dropped?: (why: string) => void): DungeonDraft {
  if (raw === null) return NO_DUNGEON_DRAFT;
  const drop = (why: string) => (dropped?.(why), NO_DUNGEON_DRAFT);
  let d: unknown;
  try {
    d = JSON.parse(raw);
  } catch {
    return drop("they are not readable");
  }
  const r = (typeof d === "object" && d !== null ? d : {}) as Record<string, unknown>;
  if (typeof r.base !== "string" || typeof r.seen !== "string" || !text(r.name) || !Array.isArray(r.ops) || !r.ops.length) return drop("they do not name the file they were made on, or hold no edit");
  const ops = r.ops.map(opOf);
  const bad = ops.findIndex((o) => o === null);
  if (bad >= 0) return drop(`edit ${bad + 1} of ${ops.length} is not one the builder makes`);
  return { base: r.base, name: r.name, seen: r.seen, ops: ops as DungeonOp[] };
}

/** The text `d` is kept as; null: nothing is kept (no edit). */
export const dungeonDraftText = (d: DungeonDraft): string | null => (d.ops.length ? JSON.stringify(d) : null);

/** How a keep went: kept; refused, as another tab or window kept its own edits there since; or not kept (the storage
 *  refused it). */
export type DungeonKept = "kept" | "other" | "failed";

/** `d` kept under `key`, when what is kept there is still `was` (what this panel last read or kept): else another tab
 *  or window kept its edits since, and they are not overwritten ("other"). None left (saved, every edit undone or
 *  discarded) forgets it. A storage that refuses (full, or blocked) is answered "failed", and the older edits it holds
 *  are taken out, so that they never come back over the newer ones the studio holds while it runs. */
export function keepDungeonDraft(store: Pick<Storage, "getItem" | "setItem" | "removeItem">, key: string, d: DungeonDraft, was: string | null): DungeonKept {
  try {
    if (store.getItem(key) !== was) return "other";
    const now = dungeonDraftText(d);
    if (now === null) store.removeItem(key);
    else store.setItem(key, now);
    return "kept";
  } catch {
    try {
      store.removeItem(key);
    } catch {
      // The storage refuses everything: the panel then holds the edits in memory only.
    }
    return "failed";
  }
}

/** "a.dds, node 3 object 2" */
export const pieceLabel = (p: DungeonPiece): string => `${p.texture || "(no texture)"}, node ${p.node} object ${p.object}`;

/** The pieces whose texture or place in the octree has `text` in it. */
export function piecesLike(pieces: DungeonPiece[], text: string): DungeonPiece[] {
  const t = text.trim().toLowerCase();
  return t ? pieces.filter((p) => pieceLabel(p).toLowerCase().includes(t)) : pieces;
}
