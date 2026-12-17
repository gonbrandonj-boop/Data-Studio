// The rules of an .MLX page, pure: a set's part or name typed, a set added, the paths its parts
// name in the client; and of a mesh's new file: the other layout, three factors.

import type { MlxSet, MlxView, SetPart } from "../../lib/legacy/mlxApi";
import type { MeshReader } from "../../lib/legacy/modelsApi";

/** A set's four parts, in the file's order (mlx.rs `PARTS`). */
export const PART_NAMES = ["Upper", "Lower", "Foot", "Hand"] as const;

/** The sets with part `part` of set `set` given `field`; a number that is not a whole number from 0 keeps the old one. */
export function withPart(sets: MlxSet[], set: number, part: number, field: keyof SetPart, text: string): MlxSet[] {
  const value = field === "number" ? Number(text) : text;
  if (field === "number" && (text.trim() === "" || !Number.isInteger(value) || (value as number) < 0 || (value as number) > 0xffffffff)) return sets;
  return sets.map((s, i) => (i !== set ? s : { ...s, parts: s.parts.map((p, j) => (j !== part ? p : { ...p, [field]: value })) }));
}

export const withName = (sets: MlxSet[], set: number, name: string): MlxSet[] => sets.map((s, i) => (i === set ? { ...s, name } : s));

/** A new set after the others: the next id, no name, the last set's parts (four empty ones when there is none). */
export function addSet(sets: MlxSet[], second: boolean): MlxSet[] {
  const last = sets[sets.length - 1];
  // A new set's number is its place in the list, as the reader requires (mlx.rs `with`).
  const id = sets.length;
  const parts = last ? last.parts.map((p) => ({ ...p })) : PART_NAMES.map(() => ({ texture: "", mesh: "", number: second ? 0 : null }));
  return [...sets, { id, name: "", parts }];
}

export const sameSets = (a: MlxSet[], b: MlxSet[]): boolean => JSON.stringify(a) === JSON.stringify(b);

/** What a tab left typed: its sets and the SHA-256 of the file they were typed over. */
export type MlxDraft = { base: string; sets: MlxSet[] };

/** What the page shows when its tab opens: what the tab left typed, over the bytes it was typed over (a save over others
 *  is refused), else the file's sets. */
export const shownSets = (left: MlxDraft | undefined, view: Pick<MlxView, "sets" | "sha256">): MlxDraft => left ?? { base: view.sha256, sets: view.sets };

/** The folder of the file `path` names (`Character\Human` of `Character\Human\humf.MLX`). */
export const folderOf = (path: string): string => path.replace(/\\[^\\]*$/, "");

/** The client path of a set's mesh (`3DC`) or texture (`DDS`) beside the set list at `path`. */
export const partPath = (path: string, kind: "mesh" | "texture", name: string): string => `${folderOf(path)}\\${kind === "mesh" ? "3DC" : "DDS"}\\${name}`;

/** One line per file naming something, or what says none does. */
/** Only the folder's .MLT, .ITM, .MON and .MLX are looked at, so "none" says what was not. */
export const NOT_LOOKED_AT = "Other files may still use it: cloak profiles (.pc), lists in other folders and the names in the game's own code are not looked at.";
export const usersText = (users: { words: string }[]): string[] => (users.length ? users.map((u) => u.words) : [`No .MLT, .ITM, .MON or .MLX of its folder names it. ${NOT_LOOKED_AT}`]);

/** The layout a character mesh is read in (`layout 333 (...)`), and the other one; null for any other mesh. */
export function otherLayout(reader: MeshReader, layout: string): { from: 333 | 444; to: 333 | 444 } | null {
  const found = reader === "character" ? /layout (333|444) \(/.exec(layout) : null;
  if (!found) return null;
  return found[1] === "333" ? { from: 333, to: 444 } : { from: 444, to: 333 };
}

/** Three factors, each a number above 0; null while one is not. */
export function factorsOf(texts: string[]): [number, number, number] | null {
  const values = texts.map((t) => Number(t.trim()));
  return values.length === 3 && texts.every((t) => t.trim() !== "") && values.every((v) => Number.isFinite(v) && v > 0) ? (values as [number, number, number]) : null;
}
