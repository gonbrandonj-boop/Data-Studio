// The model picker's rules (ModelPicker.tsx, useModelPick.ts): the search, its keys, the preview drawn as a draft and the
// words of a model. The catalog and its use counts come from `table_model_choices` / `legacy_model_choices`. Pure.

import type { FieldEdit, Step } from "../../lib/api";
import { keyOf } from "./form.ts";

/** One model of a catalog: its number, its row in the catalog's list, its file name and how many rows name it. */
export interface Choice { model: number; row: number | null; name: string; uses: number }
/** The model one faction sees of a weapon skin (model_choices.rs `SkinSide`): its column of DBWeaponSkinData. */
export interface SkinSide { column: "weapon" | "weapon1"; faction: string; model: number }
/** A weapon skin's row of DBWeaponSkinData (`SkinChoice`): `entry` null, the client has no such table; `row` null, none yet. */
export interface SkinChoice { skin: number; weapon: number; entry: number | null; row: number | null; sides: SkinSide[] }
/** What a row's model field picks from (model_choices.rs `ModelChoices`); a weapon skin's model is kept in `skin`. */
export interface ModelChoices { catalog: string; archiveId: number; entry: number; list: string | null; note: string | null; rows: string; models: Choice[]; skin?: SkinChoice | null }
/** The catalog, or why the game reads none for this row. */
export type Choices = ModelChoices | { why: string };

/** Rows a page key moves. */
const PAGE = 8;

const fileOf = (path: string) => path.slice(path.lastIndexOf("\\") + 1);
const numberOf = (text: string) => (/^\d+$/.test(text.trim()) ? Number(text.trim()) : null);
const wordsOf = (query: string) => query.trim().toLowerCase().split(/\s+/).filter(Boolean);
export const nameOf = (c: Choice): string => c.name || `Model ${c.model}`;

/** "used by 14 monsters", "used by 1 NPC", "unused". */
export const usedBy = (uses: number, rows: string): string =>
  uses === 0 ? "unused" : `used by ${uses} ${uses === 1 ? rows.replace(/s$/, "") : rows}`;

/** The models whose name or number holds every word of `query`; that very number first, then numbers holding it. */
export function searchModels(models: readonly Choice[], query: string): Choice[] {
  const words = wordsOf(query);
  if (words.length === 0) return [...models];
  const digits = words.filter((w) => /^\d+$/.test(w));
  const rank = (c: Choice) => {
    const n = String(c.model);
    if (words.length === 1 && n === words[0]) return 0;
    return digits.length > 0 && digits.every((d) => n.includes(d)) ? 1 : 2;
  };
  const hits = models.filter((c) => {
    const text = `${nameOf(c)} ${c.model}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
  return hits.map((c, i) => [rank(c), i, c] as const).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, , c]) => c);
}

/** `text` cut where the words of `query` are found in it, those parts marked. */
export function marked(text: string, query: string): { text: string; hit: boolean }[] {
  const lower = text.toLowerCase();
  const hit = new Array<boolean>(text.length).fill(false);
  for (const w of wordsOf(query)) {
    for (let at = lower.indexOf(w); at >= 0; at = lower.indexOf(w, at + 1)) hit.fill(true, at, at + w.length);
  }
  const parts: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = parts.at(-1);
    const on = hit[i] === true;
    if (last && last.hit === on) last.text += text.charAt(i);
    else parts.push({ text: text.charAt(i), hit: on });
  }
  return parts;
}

/** What a key does to the combobox: closed, only the arrows open it (Escape stays the window's, which closes it). */
export function comboKey(open: boolean, key: string): "open" | "move" | "choose" | "putBack" | null {
  if (!open) return key === "ArrowDown" || key === "ArrowUp" ? "open" : null;
  if (["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End"].includes(key)) return "move";
  if (key === "Enter") return "choose";
  return key === "Escape" || key === "Tab" ? "putBack" : null;
}

/** The option a moving key goes to among `count`; -1 when there is none. */
export function moveActive(active: number, key: string, count: number): number {
  if (count === 0) return -1;
  const steps: Record<string, number> = { ArrowDown: active + 1, ArrowUp: active - 1, PageDown: active + PAGE, PageUp: active - PAGE, Home: 0, End: count - 1 };
  return Math.min(Math.max(steps[key] ?? active, 0), count - 1);
}

/** The draft the stage draws while a model is looked at: the window's draft with `writes` in place of its own. */
export function peekEdits(edits: readonly FieldEdit[], writes: readonly FieldEdit[]): FieldEdit[] {
  const mine = new Set(writes.map((w) => keyOf(w.path)));
  return [...edits.filter((e) => !mine.has(keyOf(e.path))), ...writes];
}

/** Whether the stage's draft answer (`seen`) is of the draft `edits` itself, so a chosen model needs no holding. */
export const caughtUp = (seen: readonly FieldEdit[] | undefined, edits: readonly FieldEdit[]): boolean => edits.length === 0 || seen === edits;

/** Words for a number the catalog does not have; `null` when it has it, or there is no catalog, or no number yet. */
export function notInCatalog(choices: Choices | null, text: string): string | null {
  const n = numberOf(text);
  if (!choices || "why" in choices || n === null || choices.models.some((c) => c.model === n)) return null;
  return `${n} is not a model of ${fileOf(choices.catalog)}: the game draws nothing for it`;
}

/** A model number as the picker shows it: "Wolf_02.3DC (217)"; one the catalog lacks keeps its number: "300 (not in Monster.MON)". */
export function modelLabel(choices: Choices | null, text: string): string {
  const n = numberOf(text);
  if (!choices || "why" in choices || n === null) return text;
  const c = choices.models.find((m) => m.model === n);
  return c ? `${nameOf(c)} (${n})` : `${n} (not in ${fileOf(choices.catalog)})`;
}

/** The model of `text` whose record the » opens in its catalog: one the catalog has, as a row of a list; else null. */
export function openable(choices: Choices | null, text: string): Choice | null {
  const n = numberOf(text);
  if (!choices || "why" in choices || !choices.list || n === null) return null;
  return choices.models.find((c) => c.model === n && c.row !== null) ?? null;
}

/** Where the list of `count` models drawn `size` at a time starts so that the one at `at` (the current model; -1: none)
 *  is in it: the first page when it is there, else a page around it. */
export function listStart(count: number, at: number, size: number): number {
  if (at < size) return 0;
  return Math.min(at - Math.floor(size / 2), Math.max(0, count - size));
}

/** What picks a row's catalog (model_choices.rs `row_pick`): an item's type (`key`), the body that wears it (`family`, `jobs`,
 *  `special`, and their copies in the fixed record, bytes 6, 7-12 and 38: item.ts), the fixed record's type and Episode 8
 *  bytes (0, 95), a weapon skin's skin number (bytes 114-117), a monster's level. */
const ROUTE = new Set(["key", "family", "jobs", "special", "level"]);
const ROUTE_BYTES = new Set([0, 6, 7, 8, 9, 10, 11, 12, 38, 95, 114, 115, 116, 117]);
const routes = ([field, at]: readonly Step[]): boolean =>
  ROUTE.has(String(field)) || (field === "fixed_record" && (at === undefined || ROUTE_BYTES.has(Number(at))));

/** The draft the catalog is asked with: only what picks it, never the model's own places (`model`, by `keyOf`), so typing
 *  a name, looking or choosing asks nothing. */
export const askedEdits = (edits: readonly FieldEdit[], model: readonly string[]): FieldEdit[] =>
  edits.filter((e) => routes(e.path) && !model.includes(keyOf(e.path)));

/** Where a model field picks: its table, list and row, its own places (`keyOf`), and whether the table is an old client's. */
export interface PickAt { tableId: number; list: Step[]; row: number; model: string[]; client: boolean }

/** All the catalog of `at` is asked with, the tables' `revisions` too: a list read with another key is not this row's as it is now. */
export const askKey = (at: PickAt, edits: readonly FieldEdit[], revisions: readonly number[]): string =>
  JSON.stringify([at.tableId, at.list, at.row, at.client, askedEdits(edits, at.model), revisions]);

/** The list shown (`got`, read with its `key`) and whether the row's list as it is now (`key`) is still being read: while it
 *  is, choosing by name waits, so a number of the list before is never written. */
export const shownChoices = (got: { key: string; choices: Choices } | null, key: string): { choices: Choices | null; reading: boolean } => ({
  choices: got?.choices ?? null,
  reading: got?.key !== key,
});

/** The words under a weapon skin's Model: where its model is kept. */
export const skinWhere = (s: SkinChoice): string =>
  s.entry === null
    ? "A weapon skin's model is kept in DBWeaponSkinData, and this client has none: the game draws the weapon's own."
    : `Stored in DBWeaponSkinData (skin ${s.skin}, type ${s.weapon})${s.row === null ? ", which has no row for it yet: choosing a model adds one" : ""}. A choice is written to that table at once (its own tab, Undo there); save it as any table.`;

/** The skin model typed as `text` to write for a faction whose row holds `now`: a number 0 to 65535 that differs, else null. */
export function skinTyped(text: string, now: number): number | null {
  const n = numberOf(text);
  return n !== null && n <= 0xffff && n !== now ? n : null;
}
