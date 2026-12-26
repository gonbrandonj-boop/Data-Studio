// The words of the window on one record's references (UsesLayer): what each reference's state means, what a list
// that is empty may claim, and what was not looked at. Pure: types only. docs/DEPENDENCIES.md says the same things.
import type { LabelTarget } from "../../lib/api.ts";
import { shownKey } from "../../lib/format.ts";
import type { LinkTable } from "../../lib/links.ts";
import type { Gap, Impact, Line, LinkState, Seen, Unread } from "../../lib/legacy/graph.ts";

export const TARGET_NAME: Record<LabelTarget, string> = {
  item: "Item", monster: "Monster", npc: "NPC", quest: "Quest", playerSkill: "Skill", npcSkill: "Monster skill", set: "Item set", costume: "Costume",
  map: "Map", message: "Message", meshFile: "Model file", textureFile: "Texture file", action: "Action", grade: "Drop grade",
};

type Tone = "ok" | "err" | "warn" | "info";

/** A reference's state: the word beside it, its colour, and what the word claims. */
export const STATE: Record<LinkState, { word: string; tone: Tone; says: string }> = {
  found: { word: "found", tone: "ok", says: "A row of this client answers it." },
  missing: { word: "missing", tone: "err", says: "The table it names was read and has no such row." },
  notIndexed: { word: "not indexed", tone: "warn", says: "The table it names is not in this client or could not be read, so nothing is known of the row." },
  namedOnly: { word: "named only", tone: "info", says: "A map is named by its number. No table of the client lists its maps, so there is no row to open and none to miss." },
  notConnected: { word: "not connected", tone: "info", says: "A drop grade leads into the server's database, which this list does not read." },
};

export const GAP_WHY: Record<Gap["why"], string> = { noRule: "not followed", server: "the server's", text: "inside a text", files: "files", maps: "under Maps" };

/** A record as a line names it: what it is, its number, and its name when it has one. */
export const seenName = (s: Seen): string => `${TARGET_NAME[s.target]} ${numberOf(s)}${s.name ? ` ${s.name}` : ""}`;

/** A record's number as its own table shows it: an item's type and number, an NPC's type and number, else the number. */
const numberOf = (s: Seen): string => (s.target === "npc" ? `${Math.floor(s.key / 65536)}:${s.key % 65536}` : shownKey(s.target, s.key));

const count = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** What a list of references says above itself. An empty list is "none" only when nothing was left unread and
 *  nothing is left out; else it says that it is not the whole answer. */
export function usesSaid(found: number, shown: number, complete: boolean, into: boolean): string {
  if (found > 0) {
    const all = into ? `${count(found, "reference")} to it` : `It names ${count(found, "record")}`.replace(/records?$/, found === 1 ? "other record" : "other records");
    return found > shown ? `${all}. The first ${shown.toLocaleString("en-US")} are listed.` : `${all}.`;
  }
  const none = into ? "No row of this client names it" : "It names no other record";
  return complete ? `${none}. Every table was read and nothing is left out, so this is the whole answer.` : `${none} in what was read. That is not the whole answer: see what was not looked at.`;
}

/** What a change of the record reaches, in a sentence. `gone`: its rows are removed. */
export function impactSaid(i: Pick<Impact, "breaks" | "follows" | "records" | "complete" | "cut">, gone = false): string {
  const whole = i.complete ? "" : " That is not the whole answer: see what was not looked at.";
  if (i.breaks === 0) return (i.complete ? "No other row of this client names it, so the change reaches nothing here." : "No other row names it in what was read.") + whole;
  const first = `${count(i.breaks, "reference")} would ${gone ? "lead nowhere" : "name the wrong record or none"}`;
  const then = i.follows > 0 ? `, and ${count(i.follows, "reference")} to the records that hold them follow` : "";
  const cut = i.cut ? " The walk was stopped at its limit: more records follow than are counted." : "";
  return `${first}${then}: ${count(i.records, "record")} reached.${cut}${whole}`;
}

/** The lines of a list, by the table they are in, tables in the order they were read. */
export function byTable<L extends { table: number }>(lines: readonly L[], tables: readonly LinkTable[]): { table: LinkTable; lines: L[] }[] {
  const out = new Map<number, L[]>();
  for (const line of lines) out.set(line.table, [...(out.get(line.table) ?? []), line]);
  return [...out].sort(([a], [b]) => a - b).flatMap(([at, of]) => (tables[at] ? [{ table: tables[at], lines: of }] : []));
}

/** How many of the lines stand in each state, in the order the states are explained. */
export function statesOf(lines: readonly Line[]): [LinkState, number][] {
  const order: LinkState[] = ["missing", "notIndexed", "namedOnly", "notConnected", "found"];
  return order.flatMap((s) => {
    const n = lines.filter((l) => l.state === s).length;
    return n ? [[s, n] as [LinkState, number]] : [];
  });
}

/** What was not looked at, as the heading of its list; null when everything was. */
export function notLookedAt(unread: readonly Unread[], gaps: readonly Gap[]): string | null {
  const parts = [unread.length ? `${count(unread.length, "table")} could not be read` : "", gaps.length ? `${count(gaps.length, "kind")} of reference ${gaps.length === 1 ? "is" : "are"} not followed` : ""].filter(Boolean);
  return parts.length ? `Not looked at: ${parts.join(", and ")}` : null;
}

/** A change's level, in a word and in what it means. */
export const LEVEL: Record<"breaks" | "follows", { word: string; tone: Tone; says: string }> = {
  breaks: { word: "breaks", tone: "err", says: "It names the changed record itself." },
  follows: { word: "follows", tone: "warn", says: "It names a record that holds a reference to the changed one: nothing in it breaks, and it may show or do something else." },
};
