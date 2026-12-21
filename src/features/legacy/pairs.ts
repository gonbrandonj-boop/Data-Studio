// An old client's table and the linked old server's copy, paired (legacy/pairs.rs). The pairs
// Step one found the same, the key of their tab, and the words of a place in them. Imported by the client's views only.

import type { Step } from "../../lib/api";

export type PairKind = "NpcQuest" | "KillStatus";

/** The server's own file beside the unsaved changes of the client's table (pairs_review.rs): what it holds at each
 *  changed value; `seen` names the file as read, for the save; `refused`: why it takes none of them. */
export interface FileBeside {
  kind: PairKind;
  name: string;
  seen: string;
  values: { path: (string | number)[]; server: string; same: boolean }[];
  refused: string | null;
}

/** Each pair: the client's file below Data, and the server's at the top of its Data folder. SetItem and GuildHouse are
 *  not paired: their .ini holds other values. */
export const PAIRS: readonly { kind: PairKind; client: string; server: string }[] = [
  { kind: "NpcQuest", client: "Npc\\NpcQuest.SData", server: "NpcQuest.SData" },
  { kind: "KillStatus", client: "Character\\KillStatus.SData", server: "KillStatus.SData" },
];

/** The tab of pair `kind` of the client open as `archiveId`: a client's file tab, closed with the client. */
export const pairKey = (archiveId: number, kind: PairKind): string => `legacy:${archiveId}:pair:${kind}`;

/** The client and pair a tab's key names; null for another key. */
export function parsePairKey(key: string): { archiveId: number; kind: PairKind } | null {
  const m = /^legacy:(\d+):pair:(NpcQuest|KillStatus)$/.exec(key);
  return m ? { archiveId: Number(m[1]), kind: m[2] as PairKind } : null;
}

/** A place's words, as the backend's: `quests 12 › results 0`. */
export function placeWords(path: readonly Step[]): string {
  let out = "";
  for (const step of path) out += typeof step === "number" ? ` ${step}` : out ? ` › ${step}` : step;
  return out;
}

/** The page of `size` rows that holds row `row`: its first row. */
export const pageOf = (row: number, size: number): number => Math.floor(row / size) * size;
