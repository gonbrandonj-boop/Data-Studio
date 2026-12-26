// What is said before a record of an open old client is taken away: its row removed, or given another number
// (src-tauri checks/guard.rs decides whether there is anything to say; ofRow.ts asks). Pure: types only.
import type { Asked } from "../../lib/legacy/graph.ts";
import { seenName } from "./rules.ts";

/** Holders and records named in the question; the rest are counted. */
const NAMED = 4;

const n = (count: number, one: string, many = `${one}s`): string => `${count.toLocaleString("en-US")} ${count === 1 ? one : many}`;

const listed = (names: readonly string[], all: number): string => {
  const more = all > NAMED ? ` and ${(all - NAMED).toLocaleString("en-US")} more` : "";
  return `${names.slice(0, NAMED).join(", ")}${more}`;
};

export interface Said { title: string; text: string; yes: string }

/** The question about `asked`, in the client named `client`. `rows`: how many rows the edit is of. It says what would
 *  be gone, what names it and would lead nowhere (the direct breaks), what follows through those, which tables
 *  were not read, and which kinds of reference name such a record and cannot be read at all: none of that is left
 *  out because the count of breaks is zero. */
export function changeSaid(asked: Asked, client: string, rows: number): Said {
  const remove = asked.op === "remove";
  const [it, one] = rows === 1 ? ["it", "this row"] : ["them", "these rows"];
  const yes = remove ? (rows === 1 ? "Remove the row" : `Remove the ${rows.toLocaleString("en-US")} rows`) : "Change the number";
  const where = client ? ` in ${client}` : "";
  const undo = remove ? "Removing can be undone." : "The change can be undone.";
  if (!asked.known) {
    const what = remove ? `what names ${one}` : "what names the number it has now";
    return {
      title: remove ? `What names ${one} is not known` : "What names this row's number is not known",
      text: `The tables${where} could not be read as they are now, so ${what} is not known.\n\n${undo}`,
      yes: remove ? `Remove ${rows === 1 ? "it" : "them"} anyway` : "Change it anyway",
    };
  }
  const i = asked.impact;
  const breaks = i?.breaks ?? 0;
  const parts: string[] = [];
  const gone = listed(asked.gone.map(seenName), asked.goneCount);
  if (remove) {
    if (asked.goneCount > 0) parts.push(`${asked.goneCount === 1 ? `${gone} would be gone` : `${n(asked.goneCount, "record")} would be gone${where}: ${gone}`}${asked.goneCount === 1 ? `${where}.` : "."}`);
    if (asked.kept > 0) parts.push(`${n(asked.kept, "record")} of ${rows === 1 ? "this row" : "these rows"} ${asked.kept === 1 ? "stays" : "stay"}: another row of the table has the same number, and what names it still finds that row.`);
  } else {
    const now = asked.now ? seenName(asked.now) : "another record";
    parts.push(`${gone} would be ${now}${where}.`);
    if (asked.taken) parts.push("A row of this client is that record already: two rows would have the same number.");
  }
  if (breaks > 0 && i) {
    const holders = [...new Set(i.hits.filter((h) => h.level === "breaks").map((h) => (h.holder ? seenName(h.holder) : (h.name ?? "a row"))))];
    const follows = i.follows > 0 ? ` ${n(i.follows, "more reference")} ${i.follows === 1 ? "follows" : "follow"} through those; ${n(i.records, "record")} ${i.records === 1 ? "is" : "are"} reached in all${i.cut ? ", and there are more" : ""}.` : "";
    parts.push(`${n(breaks, "reference")} would lead nowhere: ${listed(holders, holders.length)}.${follows}`);
  } else if (asked.goneCount > 0) {
    parts.push(`No row that was read names ${remove ? it : "the number it has now"}.`);
  }
  if (i?.unread.length) parts.push(`${i.unread.length === 1 ? "A table of the client was" : `${n(i.unread.length, "table")} of the client were`} not read (${i.unread.map((u) => u.title).join(", ")}): a row there may name ${it}.`);
  if (asked.gaps.length) parts.push(`This cannot be checked from a client's tables, and may name ${remove ? it : "the old number"} too:\n${asked.gaps.map((g) => `• ${g.what}`).join("\n")}`);
  const title = breaks > 0 ? (remove ? `Other rows name ${one}` : "Other rows name this row's number") : remove ? `What names ${one} is not all known` : "This row would be another record";
  return { title, text: `${parts.join("\n\n")}\n\n${undo} The references are not changed.`, yes };
}
