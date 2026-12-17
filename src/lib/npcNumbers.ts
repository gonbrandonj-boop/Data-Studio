// NPC numbers (npc_numbers.rs): what a change of them does, and the words for it. Pure: no React, no Tauri.
import { formatCount } from "./format.ts";

type NpcChange =
  | { op: "delete"; rows: number[]; close: boolean }
  | { op: "keyFromId" | "idFromKey" | "closeGaps" | "fillGaps" | "apart"; kind: number }
  | { op: "number"; row: number; key: number; close: boolean }
  | { op: "moved"; moves: [number, number][] };

/** What a check finds wrong with a number (npc_numbers.rs `NpcWrong`). */
export type NpcWrong = "mismatch" | "gap" | "twin";
/** What the window is asked about: rows to delete, a number typed that leaves a gap (`last`: not where the NPC was), what a
 *  check found in a type, or numbers just changed by hand. */
export type NpcAsk = { tableId: number } & (
  | { about: "delete"; rows: number[] }
  | { about: "number"; row: number; key: number; last: boolean; why: string }
  | { about: NpcWrong; kind: number }
  | { about: "moved"; moves: [number, number][] }
);

/** The question that a refused edit leads to (error.rs `FormatError::Npc`), or null: it is only refused. */
export function npcAskOf(tableId: number, e: { code: string; message: string; token?: string | null }): NpcAsk | null {
  const [row, key, last] = (e.token ?? "").split(":");
  if (!row) return null;
  if (e.code === "npc_gap" && key) return { tableId, about: "number", row: Number(row), key: Number(key), last: last === "last", why: e.message };
  if (e.code === "npc_numbers") return { tableId, about: "mismatch", kind: Number(row) };
  return e.code === "npc_twins" ? { tableId, about: "twin", kind: Number(row) } : null;
}

export interface NpcLine { what: string; was: string; now: string }
export interface NpcPlace {
  title: string;
  standing: "changes" | "closed" | "fixed" | "stays" | "unread";
  why: string | null;
  tableId: number | null;
  archiveId: number | null;
  entry: number;
  file: string | null;
  /** All of its lines; `lines` holds the first of them. */
  found: number;
  lines: NpcLine[];
}
export interface NpcPlan {
  own: NpcLine[];
  ownFound: number;
  moved: number;
  places: NpcPlace[];
  looked: string[];
  seen: [number, number][];
}

interface NpcChoice { label: string; about: string; change: NpcChange }

const many = (n: number, one: string) => `${formatCount(n)} ${n === 1 ? one : `${one}s`}`;
const number = (key: number) => `${key >> 16}:${key & 0xffff}`;

export function npcTitle(ask: NpcAsk): string {
  switch (ask.about) {
    case "delete": return `Delete ${many(ask.rows.length, "NPC")}`;
    case "number": return `NPC number ${number(ask.key)}`;
    case "moved": return "What points at these NPCs";
    case "gap": return `A gap in NPC type ${ask.kind}`;
    case "twin": return `NPCs with one number in type ${ask.kind}`;
    case "mismatch": return `Wrong NPC numbers in type ${ask.kind}`;
  }
}

/** What can be done, the one that changes the least first: it is the choice until another is made. */
export function npcChoices(ask: NpcAsk): NpcChoice[] {
  switch (ask.about) {
    case "delete":
      return [
        { label: "Keep the numbers", about: "The row stays as an empty NPC: no name, no goods. Every other NPC keeps its number.", change: { op: "delete", rows: ask.rows, close: false } },
        { label: "Close the gap", about: "The row goes. Every later NPC of the type gets a new Type ID and Key, and what points at them follows.", change: { op: "delete", rows: ask.rows, close: true } },
      ];
    case "number": {
      const { row, key } = ask, to = `The NPC gets ${number(key)}, or the next number after the last of that type when ${number(key)} is behind it. What points at it follows.`;
      if (ask.last) return [{ label: "Take the next number", about: to, change: { op: "number", row, key, close: false } }];
      return [
        { label: "Keep an empty NPC in its place", about: `${to} Every other NPC keeps its number.`, change: { op: "number", row, key, close: false } },
        { label: "Close the gap", about: `${to} Every later NPC of its old type gets a new Type ID and Key, and what points at them follows.`, change: { op: "number", row, key, close: true } },
      ];
    }
    case "twin":
      return [{ label: "Give the later ones the next free numbers", about: "The next ones after the last of the type. Quests, maps and the NPC's body stay with the first one: check them after.", change: { op: "apart", kind: ask.kind } }];
    case "gap":
      return [
        { label: "Fill the gap with empty NPCs", about: "Every NPC keeps its number.", change: { op: "fillGaps", kind: ask.kind } },
        { label: "Close the gap", about: "Every later NPC of the type gets a new Type ID and Key, and what points at them follows.", change: { op: "closeGaps", kind: ask.kind } },
      ];
    case "mismatch":
      return [
        { label: "Make the Key from Type and Type ID", about: "For Type IDs that you changed and that are right.", change: { op: "keyFromId", kind: ask.kind } },
        { label: "Make Type and Type ID from the Key", about: "For Keys that are right.", change: { op: "idFromKey", kind: ask.kind } },
      ];
    case "moved":
      return [{ label: "", about: ask.moves.slice(0, 5).map(([was, now]) => `NPC ${number(was)} is ${number(now)} now`).join(", ") + (ask.moves.length > 5 ? ` and ${formatCount(ask.moves.length - 5)} more` : ""), change: { op: "moved", moves: ask.moves } }];
  }
}

/** Whether what points at the NPCs may be left as it is: it was perhaps repaired by hand already. */
export const mayLeave = (change: NpcChange) => change.op === "keyFromId" || change.op === "idFromKey";

/** What becomes of a place, in words. */
export function npcPlaceWords(place: NpcPlace, follow: boolean): string {
  const n = many(place.found, "value"), one = place.found === 1;
  const points = `${n} ${one ? "points" : "point"}`;
  switch (place.standing) {
    case "changes": return follow ? `${n} will change` : `${n} ${one ? "stays as it is" : "stay as they are"}`;
    case "closed": return `${points} there. Not open: it will not change`;
    case "fixed": return `${points} there. It cannot be changed here${place.why ? `: ${place.why}` : ""}`;
    case "stays": return `${points} at an NPC that is empty then, and ${one ? "stays" : "stay"}`;
    case "unread": return `Could not be looked at${place.why ? `: ${place.why}` : ""}`;
  }
}

/** The places that can change once they are open. */
export const closedPlaces = (plan: NpcPlan) => plan.places.filter((p) => p.standing === "closed");

/** "1:538 to 1:537", "1:537, removed" */
export const npcLineWords = ({ what, was, now }: NpcLine) => `${what}: ${was === now ? was : now.includes(":") ? `${was} to ${now}` : `${was}, ${now}`}`;

/** The server's settings files that name NPCs are in the plan, or it says that they were not found. */
export const NOT_LOOKED_AT = "Not looked at: the server's database, the client's guild house file and the game's own code.";
