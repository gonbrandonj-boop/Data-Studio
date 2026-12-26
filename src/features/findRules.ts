// The rules of Find's files and of a record by its number. Pure: findMore.ts asks the studio.
import type { EntryRow, Identity, LabelTarget } from "../lib/api.ts";
import { shownKey } from "../lib/format.ts";

/** Names of buttons that take something away, close it or write over it. */
export const TAKES_AWAY = /^(cancel|clean|clear|close|confirm|delete|disconnect|discard|dismiss|drop|empty|leave|put back|remove|replace|reset|restore|revert|set aside|stop|switch off|take|turn off|undo|unpin|use the|wipe|withdraw)\b/i;

/** Whether Find offers the button that says `says`: only one that opens something (it has a popup, or its name ends with an
 *  ellipsis, which no name of work under way does) or that is marked `data-find`: it goes to a page, changes the view or
 *  is the open table's Save. One that sends or writes at once is pressed where one sees what it does. */
export const offers = (says: string, popup: boolean, marked: boolean): boolean => !TAKES_AWAY.test(says) && (popup || marked || (/(…|\.\.\.)$/.test(says) && !/ing ?(…|\.\.\.)$/.test(says)));

/** A file found in an open client. */
export type FileHit = Pick<EntryRow, "name" | "folder" | "formatId" | "index"> & { archiveId: number };

/** Why a file was found, in a word: its whole name, the start of it, a part of it, or its folder's name. */
export function fileWhy(f: Pick<FileHit, "name">, q: string): string {
  const text = q.toLowerCase();
  const name = f.name.toLowerCase().split(/[\\/]/).pop()!;
  if (name === text || name.replace(/\.[^.]*$/, "") === text) return "name";
  const at = name.indexOf(text);
  return at === 0 ? "start" : at > 0 ? "part" : "folder";
}

/** What the change list of a client names (src-tauri legacy/rebase.rs `ListedEntries`); null: it could not be read. */
export type Listed = { entries: readonly number[]; unsure: boolean } | null;

/** How a file found in a client stands: `unsaved`, an editor of it holds work not saved; `listed`, the change list
 *  names it; `saved`, neither, and the whole list was read; `unknown`, the list was not read or changes whole
 *  folders. What is not known is never said to be saved. */
export function fileStands(entry: number, listed: Listed, unsaved: boolean): "unsaved" | "listed" | "saved" | "unknown" {
  if (unsaved) return "unsaved";
  if (!listed) return "unknown";
  if (listed.entries.includes(entry)) return "listed";
  return listed.unsure ? "unknown" : "saved";
}

/** What each open client is called where two may be named alike: those are told apart by the folders they are in,
 *  as few of them as it takes, counted from the client's own. */
export function toldApart(clients: readonly { id: number; name: string; path: string }[]): Record<number, string> {
  const folders = (path: string) => path.split(/[\\/]/).filter(Boolean).slice(0, -1).reverse();
  return Object.fromEntries(
    clients.map((c) => {
      const alike = clients.filter((o) => o.name === c.name && o.id !== c.id);
      if (!alike.length) return [c.id, c.name];
      const own = folders(c.path);
      for (let n = 1; n <= own.length; n++) {
        const tail = own.slice(0, n).join("\\");
        if (alike.every((o) => folders(o.path).slice(0, n).join("\\") !== tail)) return [c.id, `${c.name} (${own.slice(0, n).reverse().join("\\")})`];
      }
      return [c.id, `${c.name} (${c.path})`];
    }),
  );
}

/** The row that stays chosen when the rows change under it: the one with the chosen row's identity, wherever it is
 *  now; when it is gone, or nothing was chosen, the place `at` (kept inside the rows). */
export function heldAt(keys: readonly string[], chosen: string | null, at: number): number {
  const held = chosen === null ? -1 : keys.indexOf(chosen);
  if (held >= 0) return held;
  return at < 0 ? at : Math.min(at, keys.length - 1);
}

/** The rows' keys, each its own: rows alike in all they say (the same table open from two clients, two tabs with one
 *  title) are told apart by which of them it is, so that the keys can go from one to the next and Enter opens the one
 *  that is shown chosen. */
export function distinctKeys(keys: readonly string[]): string[] {
  const seen = new Map<string, number>();
  return keys.map((key) => {
    const n = seen.get(key) ?? 0;
    seen.set(key, n + 1);
    return n ? `${key}\u0002${n}` : key;
  });
}

/** The place to remember once `at` is what is shown chosen: the shown one, but never "none" for want of rows. A text
 *  whose first results have not come yet shows no chosen row, and its first row is the chosen one when they come. */
export const placeKept = (rows: number, at: number, placed: number): number => (rows > 0 ? at : placed);

/** The best names first: the whole name (also without its ending), one that starts with `q`, one that holds it, then
 *  files whose folder does. */
/** The open clients in the order a search asks them: the one in front first, the others as they were opened. Two
 *  clients hold files and records of the same name, and what is found in the client being worked in comes first of
 *  those that match equally well (the sorts after it keep this order among equals). */
export const frontFirst = <T extends { id: number }>(clients: readonly T[], front: number | null): T[] =>
  [...clients].sort((a, b) => Number(b.id === front) - Number(a.id === front));

/** The open tabs that match, apart: those of the client in front and of no client, and those of another client. The
 *  second are listed after the files, so with two clients open that hold the same names the first row under Enter is
 *  never a document of the client that is not being worked in. */
export function tabsApart<T extends { archiveId?: number }>(tabs: readonly T[], front: number | null): { own: T[]; others: T[] } {
  const elsewhere = (t: T) => front !== null && t.archiveId !== undefined && t.archiveId !== front;
  return { own: tabs.filter((t) => !elsewhere(t)), others: tabs.filter(elsewhere) };
}

export function rankFiles(all: FileHit[], q: string): FileHit[] {
  const text = q.toLowerCase();
  const rank = (f: FileHit) => {
    const name = f.name.toLowerCase().split(/[\\/]/).pop()!;
    if (name === text || name.replace(/\.[^.]*$/, "") === text) return 0;
    const at = name.indexOf(text);
    return at === 0 ? 1 : at > 0 ? 2 : 3;
  };
  return [...all].sort((a, b) => rank(a) - rank(b) || a.name.length - b.name.length || a.name.localeCompare(b.name));
}

/** The filter that finds `q` as it is typed in the rows' texts; null for one letter, which is in most, and for a number. */
export const nameQuery = (q: string): string | null => (q.length < 2 || /^\d+$/.test(q) ? null : `"${q.replaceAll('"', '""')}"`);

/** How a list is asked for the row people know by the number `q`: by its key column, or by its place. An item's ItemID
 *  is its type x 1000 + type id, its key type x 256 + type id. Null: its rows have no number. */
export function numberedRow(identity: Identity, q: string, item: boolean): { field: string; key: string } | { row: number } | null {
  const n = Number(q);
  if (identity.by === "position" || identity.by === "locked") return { row: n };
  const field = "field" in identity && identity.by !== "firstMatchText" ? identity.field : identity.by === "together" && identity.fields.length === 1 ? identity.fields[0]! : null;
  if (field === null) return null;
  if (!item) return { field, key: String(n) };
  return n % 1000 > 255 ? null : { field, key: String(Math.floor(n / 1000) * 256 + (n % 1000)) };
}

/** What Find is asked to look through: everything, the commands, the files, the texts of the clients' records, the
 *  work under way, or the records of one kind. */
export type Scope = "any" | "command" | "file" | "text" | "task" | RecordKind;

/** The kinds of record a client's own tables name (src-tauri legacy/map_names.rs `naming`), in the order shown. */
export const RECORD_KINDS = ["item", "monster", "npc", "quest", "playerSkill", "npcSkill", "set"] as const satisfies readonly LabelTarget[];
export type RecordKind = (typeof RECORD_KINDS)[number];

export const KIND_NAME: Record<RecordKind, string> = { item: "Item", monster: "Monster", npc: "NPC", quest: "Quest", playerSkill: "Skill", npcSkill: "Monster skill", set: "Item set" };

/** The first words that say what is looked for. */
const SCOPE_WORDS: Record<string, Scope> = {
  item: "item", items: "item", mob: "monster", mobs: "monster", monster: "monster", monsters: "monster", npc: "npc", npcs: "npc",
  quest: "quest", quests: "quest", skill: "playerSkill", skills: "playerSkill", mobskill: "npcSkill", npcskill: "npcSkill",
  set: "set", sets: "set", file: "file", files: "file", text: "text", texts: "text", task: "task", tasks: "task", job: "task", jobs: "task",
};

/** What was typed, as a scope and the text looked for in it: `item 1001`, `mob wolf`, `file .3dc`, `> compare`.
 *  A scope word with nothing after it is a name like any other: a record can be called Item. */
export function asked(q: string): { scope: Scope; text: string } {
  const typed = q.trim();
  if (typed.startsWith(">")) return { scope: "command", text: typed.slice(1).trim() };
  const [, first, rest] = /^(\S+)\s+(.*)$/.exec(typed) ?? [];
  const scope = first === undefined ? undefined : SCOPE_WORDS[first.toLowerCase()];
  return scope && rest ? { scope, text: rest.replace(/\s+/g, " ") } : { scope: "any", text: typed.replace(/\s+/g, " ") };
}

/** The kinds of record a client is asked for under `scope`. */
export const kindsAsked = (scope: Scope): readonly RecordKind[] => (scope === "any" ? RECORD_KINDS : scope === "command" || scope === "file" || scope === "text" || scope === "task" ? [] : [scope]);

/** A row number people type: at most 15 digits, so it is a whole number here. */
const NUMBER = /^\d{1,15}$/;
const PAIR = /^(\d{1,5}):(\d{1,5})$/;
/** `#258`: the key itself, as a table's Key column and a filter (`key=258`) hold it. */
const PACKED = /^#(\d{1,15})$/;

/** The key of the record `text` names under one kind, as the client makes it; null when the text is no such number.
 *  An item is its ItemID (type x 1000 + type id) or `type:id`, each half a byte; an NPC is `type:id`; any other its number.
 *  The same item has three writings, and each is read as what it is, never as another: `1:2`, the ItemID `1002` and the
 *  key `#258` (type x 256 + type id). A half that does not fit its byte names no item: it is never cut to fit. */
function keyOf(kind: RecordKind, text: string): number | null {
  const packed = PACKED.exec(text);
  if (packed) {
    const key = Number(packed[1]);
    if (kind === "item") return key <= 0xffff ? key : null;
    return kind === "npc" ? (key <= 0xffffff ? key : null) : key;
  }
  const pair = PAIR.exec(text);
  if (pair) {
    const [a, b] = [Number(pair[1]), Number(pair[2])];
    if (kind === "item") return a <= 255 && b <= 255 ? a * 256 + b : null;
    return kind === "npc" && a <= 255 && b <= 65535 ? a * 65536 + b : null;
  }
  if (!NUMBER.test(text) || kind === "npc") return null;
  const n = Number(text);
  if (kind !== "item") return n;
  return n >= 1000 && n % 1000 <= 255 && Math.floor(n / 1000) <= 255 ? Math.floor(n / 1000) * 256 + (n % 1000) : null;
}

/** The records `text` can name by number under `scope`: one per kind it is a number of. */
export function keysAsked(scope: Scope, text: string): { target: RecordKind; key: number }[] {
  return kindsAsked(scope).flatMap((target) => {
    const key = keyOf(target, text);
    return key === null ? [] : [{ target, key }];
  });
}

/** A record's number as people write it for its kind. */
export const recordId = (kind: RecordKind, key: number): string => (kind === "npc" ? `${Math.floor(key / 65536)}:${key % 65536}` : shownKey(kind, key));

/** Why a record was found (src-tauri legacy/find_records.rs `By`), in a word. */
export const WHY = { key: "number", whole: "name", start: "starts with", word: "word", part: "holds", near: "near" } as const;
export type FoundBy = keyof typeof WHY;

/** How many found rows Find draws at first, and how many more each time its end is neared: eleven clients answer one
 *  common word with over a thousand rows, and drawing them all held every arrow key up (docs/PERFORMANCE.md). */
export const ROWS_DRAWN = 120;

/** How many of `found` rows are drawn: `asked` (what scrolling has asked for so far), and always the chosen row `at`
 *  with a screenful after it, so that a key never chooses a row that is not there. */
export const drawnOf = (found: number, asked: number, at: number): number => Math.min(found, Math.max(asked, at + 1 + ROWS_DRAWN / 4));

/** How long after a key a search of the clients' records starts, in Find and in Quick edit: long enough for keys that come in one burst to count as one, short enough that
 *  the results are painted within 100 ms of the key (docs/PERFORMANCE.md: the search and its painting take about 35 ms). */
export const SEARCH_AFTER_MS = 40;
