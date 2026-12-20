// The placed models among what changed between two versions (proofApi.ts `Ghost`), as the map draws them: each model
// itself, see-through and in the colour of how it changed, where it stands, or stood for one that went away. Pure: the
// reading of the models' shapes is useModelShapes.ts, the drawing diffDraw.ts.
import { placed } from "../clientModels.ts";
import type { Diffed, How } from "./proofApi.ts";

/** One model to draw: how its row changed, and three.js's matrix of where it stands. */
export interface Stand { how: How; matrix: number[] }

/** The most different files drawn as models; the rows of the others keep their dot alone. */
export const MOST_FILES = 96;

/** A file's path as the models are kept by it: the client finds a file in either case. */
export const fileKey = (file: string) => file.toLowerCase();

/** The models to draw of what `found` holds, by the file each is; a placement that is no placement (a forward or an
 *  up that is nothing, or not a number) draws nothing. `left`: the files past the most drawn, and their rows. */
export function standsOf(found: readonly Diffed[], most = MOST_FILES): { stands: Map<string, Stand[]>; left: { files: number; rows: number } } {
  const stands = new Map<string, Stand[]>(), left = { files: new Set<string>(), rows: 0 };
  for (const d of found) {
    for (const g of d.ghosts ?? []) {
      const item = d.items[g.item], p = g.placement;
      if (!item || p.length !== 9) continue;
      const matrix = placed({ position: { x: p[0]!, y: p[1]!, z: p[2]! }, forward: { x: p[3]!, y: p[4]!, z: p[5]! }, up: { x: p[6]!, y: p[7]!, z: p[8]! } });
      if (!matrix || !matrix.every(Number.isFinite)) continue;
      const key = fileKey(g.file), list = stands.get(key);
      if (list) list.push({ how: item.how, matrix });
      else if (stands.size < most) stands.set(key, [{ how: item.how, matrix }]);
      else (left.files.add(key), left.rows++);
    }
  }
  return { stands, left: { files: left.files.size, rows: left.rows } };
}

/** What the panel says of the models: how many are drawn, how many wait for their file, and those whose file the
 *  client does not have or that does not open (`shapes`: a file's shapes, null when it has none to draw). */
export function modelFacts(stands: ReadonlyMap<string, readonly Stand[]>, shapes: ReadonlyMap<string, readonly unknown[] | null>): { drawn: number; waiting: number; missing: { file: string; rows: number }[] } {
  let drawn = 0, waiting = 0;
  const missing: { file: string; rows: number }[] = [];
  for (const [file, rows] of stands) {
    const got = shapes.get(file);
    if (got === undefined) waiting += rows.length;
    else if (got === null || got.length === 0) missing.push({ file, rows: rows.length });
    else drawn += rows.length;
  }
  return { drawn, waiting, missing };
}
