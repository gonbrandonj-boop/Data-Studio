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

/** "a.dds, node 3 object 2" */
export const pieceLabel = (p: DungeonPiece): string => `${p.texture || "(no texture)"}, node ${p.node} object ${p.object}`;

/** The pieces whose texture or place in the octree has `text` in it. */
export function piecesLike(pieces: DungeonPiece[], text: string): DungeonPiece[] {
  const t = text.trim().toLowerCase();
  return t ? pieces.filter((p) => pieceLabel(p).toLowerCase().includes(t)) : pieces;
}
