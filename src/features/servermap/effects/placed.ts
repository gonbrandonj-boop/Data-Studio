// A placed effect on the map page: what its row plays, in words, and the edit that makes it play another sequence of
// the map's effect file. Pure.

import type { WorldDoc } from "../../world/mapModel.ts";
import { KINDS } from "../library/library.ts";
import { replaceOps } from "../library/replace.ts";

const EFFECTS = KINDS.find((k) => k.id === "effects")!;

/** A sequence in a list: its number and its name when it has one. */
export const sequenceWords = (names: readonly string[], sequence: number): string => (names[sequence] ? `${sequence}: ${names[sequence]}` : String(sequence));

/** What the game plays for a row that names `sequence` of a file with `count` sequences: the sequence itself; the
 *  file's last one for a number past it; nothing for a negative number or a file without any (Episode 6's Game.exe,
 *  0x459350). null while the file's sequences are not known. */
export function played(sequence: number, count: number | null): { plays: number | null; why: string | null } | null {
  if (count === null) return null;
  if (sequence < 0) return { plays: null, why: "A negative sequence: the game plays nothing for this row" };
  if (count === 0) return { plays: null, why: "The map's effect file holds no sequence: the game plays nothing for this row" };
  if (sequence >= count) return { plays: count - 1, why: `The map's effect file has no sequence ${sequence}: the game plays its last one, ${count - 1}, instead` };
  return { plays: sequence, why: null };
}

/** The edit that makes effect row `row` play `sequence`, as the Content Browser's replace writes it; none when it
 *  plays it already or the row is not there. */
export function replaced(doc: WorldDoc, row: number, sequence: number) {
  if (!Number.isInteger(sequence) || sequence < 0) return [];
  return replaceOps(doc, EFFECTS, [row], String(sequence)).ops;
}
