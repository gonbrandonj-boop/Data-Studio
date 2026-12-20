// The collision view of a field: the collision meshes of its placed models, which the game collides with and never
// draws. Which rows have one follows the client: the world view collides with every placement list but grass
// (studio-worldfiles `PLACEMENT_LISTS`, `collides`), only an .SMOD holds a collision mesh the game reads (a .VANI's is
// read by nothing: studio-art `vani.rs`), and the objects (ladders) are never collided. A dungeon's own collision is
// its layout's, shown by Dungeon floors. Pure.

/** The layers of the placement lists whose models the world view collides with: buildings, shapes, trees and the two
 *  VAni lists. Grass (3) never collides; the dungeon list (6) names the layout. */
export const COLLIDING: ReadonlySet<string> = new Set(["pl:0", "pl:1", "pl:2", "pl:4", "pl:5"]);

/** A mesh as the file stores it: three numbers a position (the client's space), three indices a triangle. */
export interface Solid { positions: readonly number[]; indices: readonly number[] }
/** What was read of a file: its meshes, or why it gave none. */
export interface Read { meshes: readonly Solid[]; problem: string | null }

/** Whether a drawn row is one the game may collide with: on a list that collides, naming a static model. */
export const collides = (r: { layer: string; file: string }) => COLLIDING.has(r.layer) && /\.smod$/i.test(r.file);

/** `rows` by the file they name, in first-met order. */
export function byFile<T extends { file: string }>(rows: readonly T[]): Map<string, T[]> {
  const out = new Map<string, T[]>();
  for (const r of rows) (out.get(r.file) ?? (out.set(r.file, []), out.get(r.file)!)).push(r);
  return out;
}

/** A file's meshes as one, in the picture's space (z mirrored, as the models' own buffers are): null when no triangle
 *  is left. A triangle that names a position its mesh does not hold, or one that is not a number, is left out. */
export function merged(meshes: readonly Solid[]): { positions: Float32Array; indices: Uint32Array } | null {
  const positions: number[] = [], indices: number[] = [];
  for (const m of meshes) {
    const first = positions.length / 3, held = Math.floor(m.positions.length / 3);
    for (let i = 0; i < held; i++) positions.push(m.positions[i * 3]!, m.positions[i * 3 + 1]!, -m.positions[i * 3 + 2]!);
    const whole = (i: number) => Number.isInteger(i) && i >= 0 && i < held && [0, 1, 2].every((k) => Number.isFinite(m.positions[i * 3 + k]));
    for (let t = 0; t + 2 < m.indices.length; t += 3) {
      const [a, b, c] = [m.indices[t]!, m.indices[t + 1]!, m.indices[t + 2]!];
      if (whole(a) && whole(b) && whole(c)) indices.push(first + a, first + b, first + c);
    }
  }
  return indices.length ? { positions: new Float32Array(positions), indices: new Uint32Array(indices) } : null;
}

export interface CollisionFacts {
  /** The rows drawn with a collision mesh, their files, and the triangles of all of them together. */
  rows: number;
  files: number;
  triangles: number;
  /** The files read that hold no collision mesh, with how many rows place each: the game walks through those. Most
   *  rows first. */
  none: { file: string; rows: number }[];
  /** The files that could not be read, with why. */
  unread: { file: string; why: string }[];
  /** The files not asked for yet. */
  waiting: number;
}

/** What the rows by file and what was read of each file come to. */
export function collisionFacts(files: ReadonlyMap<string, readonly unknown[]>, read: ReadonlyMap<string, Read>): CollisionFacts {
  const out: CollisionFacts = { rows: 0, files: 0, triangles: 0, none: [], unread: [], waiting: 0 };
  for (const [file, rows] of files) {
    const r = read.get(file);
    if (!r) out.waiting++;
    else if (r.problem !== null) out.unread.push({ file, why: r.problem });
    else {
      const triangles = merged(r.meshes)?.indices.length ?? 0;
      if (!triangles) out.none.push({ file, rows: rows.length });
      else (out.files++, (out.rows += rows.length), (out.triangles += (triangles / 3) * rows.length));
    }
  }
  out.none.sort((a, b) => b.rows - a.rows || (a.file < b.file ? -1 : 1));
  return out;
}
