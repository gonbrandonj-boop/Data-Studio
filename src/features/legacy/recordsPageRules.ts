// The Items, Monsters and Models pages of a client's own page (Direction D v31's client page): the client's records as
// a list in the table's own order, with the selected one's model and numbers beside it. Models shows one of the client's
// model lists at a time (the monsters', the NPCs', an item type's), chosen on the page. Its rules: which open table a
// page shows, what it says, where the arrows go and which numbers the preview names. Pure.

import type { ColumnView, RowView } from "../../lib/api.ts";
import { railTableOf } from "../../components/frame/rail.ts";
import { numberOf, pagesOf } from "../lineup/rules.ts";
import type { OpenTable } from "../shelf/rules.ts";

export type RecordsPage = "items" | "monsters" | "models";

/** A page's words. `label`: its tab and the table it shows, as the rail names it. */
export const RECORD_PAGES: Record<RecordsPage, { label: string; one: string; many: string; title: string }> = {
  items: { label: "Items", one: "item", many: "items", title: "The client's items in their table's order, the selected one with its model and its numbers" },
  monsters: { label: "Monsters", one: "monster", many: "monsters", title: "The client's monsters in their table's order, the selected one with its model and its numbers" },
  models: { label: "Models", one: "model", many: "models", title: "The client's model lists, one at a time: the selected model drawn, with the way to it in its list" },
};

export const isRecordsPage = (to: unknown): to is RecordsPage => to === "items" || to === "monsters" || to === "models";

/** The table of `page` of `client` among the open ones: the one opened from that client itself. A table file of the
 *  disk is no client's, and another client's rows are never shown in this one's place. */
export function tableOf(open: readonly OpenTable[], client: number, page: Exclude<RecordsPage, "models">): OpenTable | null {
  return open.find((t) => !t.file && t.archiveId === client && railTableOf(t.title) === RECORD_PAGES[page].label) ?? null;
}

const n = (v: number) => v.toLocaleString("en-US");

/** Beside the table's name: "16,949 rows", and with words typed "238 / 16,949". */
export const countSaid = (matched: number, count: number, searching: boolean): string => (searching ? `${n(matched)} / ${n(count)}` : `${n(count)} ${count === 1 ? "row" : "rows"}`);

/** Rows a page key moves. */
export const PAGE_STEP = 8;

/** Where the selection goes among the rows shown (`rows`: their places in the list, in the order drawn) for a key;
 *  null when the key moves nothing. From no selection the first key selects the first row. */
export function stepped(rows: readonly number[], at: number | null, key: string): number | null {
  if (rows.length === 0) return null;
  const i = at === null ? -1 : rows.indexOf(at);
  const to = (k: number) => rows[Math.max(0, Math.min(rows.length - 1, k))]!;
  if (key === "Home") return to(0);
  if (key === "End") return to(rows.length - 1);
  const by = key === "ArrowDown" ? 1 : key === "ArrowUp" ? -1 : key === "PageDown" ? PAGE_STEP : key === "PageUp" ? -PAGE_STEP : 0;
  if (by === 0) return null;
  return i < 0 ? to(0) : to(i + by);
}

export interface Fact { label: string; value: string }

/** The numbers the preview names under a row: up to three of the Lineup's own (lineup/rules.ts), in its order; an
 *  item's least and most attack as one ("24 – 33"). A number the row has not, or a 0 that says nothing, is left out,
 *  but the level always stands. */
export function factsOf(schemaId: string, row: RowView, columns: ColumnView[]): Fact[] {
  const get = (key: string) => numberOf(row, columns, key);
  const all = pagesOf(schemaId).flatMap((p) => p.stats).map((s) => ({ id: s.id, label: s.label, value: s.of(get) }));
  const least = all.find((s) => s.id === "attack")?.value ?? null, most = all.find((s) => s.id === "attack_most")?.value ?? null;
  const facts: Fact[] = [];
  for (const s of all) {
    if (s.value === null || s.id === "attack_most") continue;
    if (s.id === "attack") {
      if (least !== null && (least !== 0 || (most ?? 0) !== 0)) facts.push({ label: "Attack", value: most !== null && most !== least ? `${n(least)} – ${n(most)}` : n(least) });
      continue;
    }
    if (s.value === 0 && s.label !== "Level") continue;
    facts.push({ label: s.label, value: n(s.value) });
  }
  return facts.slice(0, 3);
}

/** A model list of a client: its path as the client holds it and its entry there. */
export interface ModelSource { path: string; entry: number }

/** The lists whose rows are models the stage draws: a monster or NPC list (`.MON`), an item type's (`.ITM`), a
 *  character's (`.MLT`). */
const MODEL_LIST = /\.(mon|itm|mlt)$/i;
const below = (path: string) => path.replace(/^data[\\/]/i, "");

/** The model lists among a client's tables: the monsters' and the NPCs' first, then the rest by path. */
export function modelSources(tables: readonly ModelSource[]): ModelSource[] {
  const rank = (p: string) => (/monster\.mon$/i.test(p) ? 0 : /\.mon$/i.test(p) ? 1 : 2);
  return tables.filter((t) => MODEL_LIST.test(t.path)).map((t) => ({ path: t.path, entry: t.entry })).sort((a, b) => rank(a.path) - rank(b.path) || below(a.path).localeCompare(below(b.path), "en", { numeric: true, sensitivity: "base" }));
}

/** What the chooser calls a list: its path below `Data\`. */
export const sourceLabel = (s: ModelSource): string => below(s.path);

/** The list shown: the one kept, while the client still has it; else the first. */
export const sourceOf = (sources: readonly ModelSource[], kept: string): ModelSource | null => sources.find((s) => s.path.toLowerCase() === kept.toLowerCase()) ?? sources[0] ?? null;

/** Rows of a model list read at once: the lists are short (a few hundred models), and their rows are narrowed here. */
export const MODEL_ROWS = 4000;

/** A model list's row in words. `name`: the row's own name (a monster's first part), else the first file a cell of it
 *  names (an item model's mesh), else its number. `second`: the next file it names (the texture), with its column. */
export function modelWords(row: RowView, columns: readonly ColumnView[]): { name: string; second: string; secondOf: string | null } {
  const files = row.cells.flatMap((c, i) => (c.label?.trim() ? [{ label: c.label.trim(), key: columns[i]?.key ?? null }] : []));
  const own = row.name?.trim();
  const next = own ? files[0] : files[1];
  return { name: own || files[0]?.label || row.label, second: next?.label ?? "", secondOf: next?.key ?? null };
}

/** The rows of a model list that the words typed leave: every word stands in the row's name, a file it names or its
 *  number, in any case. A model's name is made of its parts and is no column: the table's filter cannot look for it. */
export function modelRows(rows: readonly RowView[], typed: string): RowView[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...rows];
  return rows.filter((r) => {
    const hay = [r.name ?? "", r.label, ...r.cells.map((c) => c.label ?? "")].join("\n").toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** What the page says where it has no table to show. */
export function emptySaid(page: RecordsPage, why: "reading" | "none" | "closed"): string {
  const w = RECORD_PAGES[page];
  if (page === "models") return why === "reading" ? "Reading this client's model lists…" : why === "none" ? "This client has no model list. Tables lists what it has." : "The model list was closed. Its rows are read from that list.";
  if (why === "reading") return `Reading this client's ${w.many}…`;
  if (why === "none") return `This client has no ${w.label} table. Tables lists what it has.`;
  return `The ${w.one} table of this client was closed. Its rows are read from that table.`;
}
