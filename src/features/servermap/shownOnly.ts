// The things a server map's 3D page lists with everything placed and shows, but does not edit: the zones of the
// client's world\\TacticsZone.zon that lie on the map, and the pieces of the map's dungeon. The rules of both; the
// hooks (useTacticsZones.ts, useDungeonPieces.ts) read and draw them.

import type { DungeonPiece } from "../../lib/legacy/dungeonApi";
import type { LayerDef, V3 } from "../world/mapModel";

/** The layers of the zones and of the pieces in the list of everything placed. */
export const ZONES = "zones";
export const PIECES = "pieces";
const COLOUR = "#b9a37a";

/** The middle of a zone and how much ground it covers: where "Look at it" looks. */
export function zoneLook(corners: readonly V3[]): { at: V3; size: number } | null {
  const pts = corners.filter((c) => Number.isFinite(c.x) && Number.isFinite(c.z));
  if (!pts.length) return null;
  const xs = pts.map((c) => c.x), zs = pts.map((c) => c.z), x0 = Math.min(...xs), x1 = Math.max(...xs), z0 = Math.min(...zs), z1 = Math.max(...zs);
  return { at: { x: (x0 + x1) / 2, y: 0, z: (z0 + z1) / 2 }, size: Math.max(8, x1 - x0, z1 - z0) };
}

export const pieceMid = (p: DungeonPiece, k: 0 | 1 | 2) => (p.min[k] + p.max[k]) / 2;
/** What a piece is called in the list: its place in the file, then its texture. */
export const pieceName = (p: DungeonPiece) => `node ${p.node}, object ${p.object}: ${p.texture || "no texture"}`;

/** The pieces as a layer of the list: each at the middle of its box, numbered as the dungeon holds them. A piece whose
 *  box is no box of numbers is in the file and is not listed. */
export function piecesLayer(pieces: readonly DungeonPiece[]): LayerDef {
  const rows = pieces.flatMap((p, i) => ([...p.min, ...p.max].every(Number.isFinite) ? [i] : []));
  return {
    id: PIECES, label: "Dungeon pieces", group: "Dungeon", color: COLOUR, rows, total: pieces.length, defaultVisible: true,
    shapes: rows.map((i) => ({ kind: "point", x: pieceMid(pieces[i]!, 0), z: pieceMid(pieces[i]!, 2), label: pieceName(pieces[i]!) })),
    note: "The pieces of the dungeon's .DG: its rooms and passages, drawn as one model.",
  };
}

/** What the Details panel says of a piece. */
export function pieceValues(p: DungeonPiece): [string, string][] {
  const v = (a: readonly number[]) => a.map((n) => String(Math.round(n * 100) / 100)).join(", ");
  return [
    ["Node", String(p.node)], ["Object", String(p.object)], ["Texture", p.texture || "none"], ["Lightmap", p.lightmap === null ? "none the client uses" : String(p.lightmap)],
    ["Meshes", String(p.meshes)], ["Vertices", String(p.vertices)], ["Triangles", String(p.triangles)], ["Box, low corner", v(p.min)], ["Box, high corner", v(p.max)],
  ];
}

