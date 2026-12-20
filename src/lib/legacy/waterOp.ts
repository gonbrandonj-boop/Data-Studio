// The edit of a field's water layout (`MapOp` "water"; src-tauri legacy/map_edit_water.rs `Own`) and its words in the
// tab's edit list. No imports, so the tests run it.

/** What a water layout holds, as the page shows it: its tile size, its colour as the file's number, its frame time and
 *  its frames' names in order. */
export interface WaterShown { tile: number; color: number; interval: number; frames: string[] }

/** The field given a water layout of its own: `to`, a copy of the layout `from` it names (`from` itself when that is
 *  its own already), with what the edit names set in it, written when the map is saved. A setting it does not name is
 *  as the edits before it on the same layout left it, else as `from` holds it then. An edit kept from before a layout
 *  had more settings to edit names `tile` alone. `was`: what the page showed of the layout when the edit was made; the
 *  words are made from it, and nothing is written from it. */
export interface WaterOp {
  op: "water";
  from: string;
  to: string;
  tile?: number;
  /** The number the file holds in bytes 4 to 8. */
  color?: number;
  interval?: number;
  /** Every frame's name, in order: the layout is left with these frames and no other. */
  frames?: string[];
  was?: WaterShown;
}

/** A colour as the number the file holds, eight hex digits: `0x98FFFFFF`. */
export const colourHex = (color: number) => `0x${(color >>> 0).toString(16).toUpperCase().padStart(8, "0")}`;

const formerly = (value: string | number | undefined) => (value === undefined ? "" : ` (was ${value})`);
const quoted = (name: string) => `"${name}"`;

/** What an edit does to a layout's frames, one phrase for each frame it changes: all of `now` when what was there
 *  before (`before`) is not known. */
function frameWords(now: readonly string[], before: readonly string[] | undefined): string[] {
  if (!before) return [`${now.length} frame${now.length === 1 ? "" : "s"}${now.length ? `: ${now.map(quoted).join(", ")}` : ""}`];
  const out: string[] = [], gone = before.length - now.length;
  if (gone === 1) out.push(`its last frame ${quoted(before[before.length - 1]!)} taken away`);
  else if (gone > 1) out.push(`its last ${gone} frames taken away`);
  now.forEach((name, i) => {
    const had = before[i];
    if (had === undefined) out.push(`a frame ${quoted(name)} added after the last`);
    else if (had !== name) out.push(`frame ${i + 1} named ${quoted(name)} (was ${quoted(had)})`);
  });
  return out;
}

/** What `op` changes, in words: each setting it names that is not what the layout held when it was made (`op.was`);
 *  every setting it names when that is not known. */
export function waterWords(op: WaterOp): string {
  const before = op.was, parts: string[] = [];
  if (op.tile !== undefined && (!before || Math.fround(op.tile) !== Math.fround(before.tile))) parts.push(`the tile size ${op.tile}${formerly(before?.tile)}`);
  if (op.color !== undefined && op.color !== before?.color) parts.push(`the colour ${colourHex(op.color)}${formerly(before && colourHex(before.color))}`);
  if (op.interval !== undefined && op.interval !== before?.interval) parts.push(`the frame time ${op.interval}${formerly(before?.interval)}`);
  if (op.frames) parts.push(...frameWords(op.frames, before?.frames));
  const set = parts.length ? parts.join(", ") : "nothing it did not hold already";
  return op.from.toLowerCase() === op.to.toLowerCase() ? `Water: in ${op.to}, ${set}` : `Water: its own layout ${op.to}, a copy of ${op.from} with ${set}`;
}
