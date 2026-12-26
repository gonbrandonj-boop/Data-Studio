// The words of what a record leads to that is no row of a table (the Files, Texts and Maps tabs of UsesLayer, and
// the window on a file): how each line stands and what a list may claim. Pure: types only. docs/DEPENDENCIES.md
// ("Files, texts and maps") says the same things.
import type { BrokenLink } from "../../lib/links.ts";
import type { FileLine, FileState, FileUser, MapFile, ModelLine, RecordFiles, RecordMaps, RecordTexts, ServerSide } from "../../lib/legacy/graph.ts";
import type { LabelTarget, Step } from "../../lib/api.ts";

type Tone = "ok" | "err" | "warn" | "info";

const count = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** A file's state: the word beside it, its colour, and what the word claims. */
export const FILE_STATE: Record<FileState, { word: string; tone: Tone; says: string }> = {
  found: { word: "found", tone: "ok", says: "A file of this client has that name." },
  added: { word: "in the change list", tone: "info", says: "The client's change list adds this file. It is not in the client's files until that list is saved." },
  fallback: { word: "stand-in found", tone: "warn", says: "The file is not there. The file the game takes in its place is." },
  missing: { word: "missing", tone: "err", says: "No file of this client has that name, as the game looks for it." },
};

export const MODEL_STATE: Record<ModelLine["state"], { word: string; tone: Tone; says: string }> = {
  found: { word: "found", tone: "ok", says: "The list it picks from has that record." },
  missing: { word: "missing", tone: "err", says: "The list it picks from was read and has no such record." },
  notIndexed: { word: "not indexed", tone: "warn", says: "The list it picks from is not in this client or could not be read, so nothing is known of the record or its files." },
};

/** What the list of a record's files says above itself. "None" is the whole answer only when every table was read
 *  and every model's list was found. */
export function filesSaid(f: Pick<RecordFiles, "filesFound" | "missing" | "complete">, shown: number): string {
  const whole = f.complete ? "" : " That is not the whole answer: see what was not read.";
  if (f.filesFound === 0) return (f.complete ? "It names no file by the routes the studio follows. Every table was read." : "It names no file in what was read.") + whole;
  const gone = f.missing ? `, ${count(f.missing, "is", "are")} not in the client` : ", all of them in the client";
  const first = f.filesFound > shown ? ` The first ${shown.toLocaleString("en-US")} are listed.` : "";
  return `It names ${count(f.filesFound, "file")}${gone}.${first}${whole}`;
}

/** A model line in words: what the row picks. */
export const modelSaid = (m: ModelLine): string => `model ${m.model.toLocaleString("en-US")} of ${m.source}`;

/** How a file is reached from the record: its own row, or the picks in between. */
export const throughSaid = (through: readonly string[]): string => (through.length ? `through ${through.join(", then ")}` : "its own row");

/** What the list of the rows that name a file says above itself. */
export function namedBySaid(found: number, shown: number, complete: boolean): string {
  const whole = complete ? "" : " That is not the whole answer: a table could not be read.";
  if (found === 0) return (complete ? "No row of this client names it by the routes the studio follows. Every table was read." : "No row names it in what was read.") + whole;
  const first = found > shown ? ` The first ${shown.toLocaleString("en-US")} are listed.` : "";
  return `${count(found, "row")} ${found === 1 ? "names" : "name"} it.${first}${whole}`;
}

/** What the list of a record's texts says above itself. */
export function textsSaid(t: Pick<RecordTexts, "found" | "missing" | "unread">, shown: number): string {
  const unread = t.unread.length ? ` ${count(t.unread.length, "file")} could not be read: ${t.unread.length === 1 ? "its" : "their"} texts are not known.` : "";
  if (t.found === 0) return `It has no text in what was read.${unread}`;
  const gone = t.missing ? ` ${count(t.missing, "text")} ${t.missing === 1 ? "is" : "are"} missing in a language that was read.` : " No language that was read lacks one.";
  const first = t.found > shown ? ` The first ${shown.toLocaleString("en-US")} are listed.` : "";
  return `${count(t.found, "text field")}.${gone}${first}${unread}`;
}

/** A language as a line shows it: the one a table opens in has no name of its own. */
export const languageName = (language: string): string => language || "the table's own";

/** What is known of a server's maps, in a sentence. */
export function serverSaid(s: ServerSide): string {
  if (s.linked) return `${count(s.maps, "server map")} ${s.maps === 1 ? "was" : "were"} read: those in the client and those of the linked server folder.`;
  const inClient = s.maps ? `${count(s.maps, "server map")} inside the client ${s.maps === 1 ? "was" : "were"} read. ` : "";
  return `${inClient}A server's own maps are not known: ${s.why ?? "no server folder is linked to this client"}`;
}

/** Whether a kind of record is placed by a server's maps alone (a monster), by both (an NPC), or by no map. */
const PLACED_BY: Partial<Record<LabelTarget, "server" | "both">> = { monster: "server", npc: "both", map: "server" };

/** What the list of the maps that name a record says above itself. A list without a server's maps is never called
 *  whole for a record a server's map may place. */
export function mapsSaid(m: Pick<RecordMaps, "found" | "worlds" | "server" | "unread">, target: LabelTarget): string {
  const by = PLACED_BY[target];
  if (!by) return "No map names a record of this kind by a rule the studio follows.";
  // What was not read is a map, a folder of the server's maps, or a map the change list adds or deletes: each is
  // named in the list under this line.
  const unread = m.unread.length ? ` Not read, and named below: ${m.unread.length.toLocaleString("en-US")}.` : "";
  const worlds = by === "both" ? `${count(m.worlds, "world file")} of the client ${m.worlds === 1 ? "was" : "were"} read. ` : "";
  const whole = m.server.linked && !m.unread.length;
  const head = m.found === 0 ? (whole ? "No map places it." : "No map places it in what was read.") : `${count(m.found, "map")} ${m.found === 1 ? "names" : "name"} it.`;
  return `${head} ${worlds}${serverSaid(m.server)}${unread}`;
}

/** A map file in a word. */
export const mapKind = (m: MapFile): string => (m.kind === "world" ? "client map" : m.entry === null ? "server map (linked folder)" : "server map (in the client)");

/** The line of a row for the helpers that open a row (checks/store openLine). */
export const rowLine = (line: Pick<FileLine | FileUser | ModelLine, "table" | "path">): BrokenLink => ({ table: line.table, path: line.path, key: null, held: null, name: null, why: "", files: [], filesFound: 0 });

/** The row a model line picks, as a line to open; null when the list has no such row. */
export const pickedRow = (m: ModelLine): BrokenLink | null => (m.catalog === null || m.row === null ? null : rowLine({ table: m.catalog, path: [m.list, m.row] as Step[] }));
