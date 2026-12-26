// Saved and built-in views of one list: a layout (columns, chips, typed filter, sort, density, grid or tiles) kept per schema and path.
// Pure module: erasable syntax; skillTabs.ts (no forms) is its one value import. It repeats the empty layout and densities.
import type { ColumnView, SavedView, SortKey, Step } from "../../lib/api";
import type { ColumnLayout, Density } from "./layout";
import type { Chip } from "./filters";
import { skillsDefault } from "./skillTabs.ts";
import { PINNED } from "../record/pinnedRows.ts";
import { EDITED } from "./filters.ts";

/** The chips a stored view keeps: "only the rows with unsaved changes" is of this sitting, or a table would open on
 *  no rows at all. */
const kept = (chips: Chip[]): Chip[] => (chips.some((c) => c.quick === EDITED) ? chips.filter((c) => c.quick !== EDITED) : chips);

/** `kinds`: the order and the hidden columns the user gave a kind of item (and slot) while "By kind" is shown; not saved. */
export type ViewLayout = { columns: ColumnLayout; chips: Chip[]; expression: string; sort: SortKey[]; density: Density; mode: "grid" | "tiles" | "record"; kinds?: Record<string, Pick<ColumnLayout, "order" | "hidden">> };
export type View = { id: string; name: string; builtin: boolean; layout: ViewLayout };

export const DEFAULT_LAYOUT: ViewLayout = {
  columns: { order: [], hidden: [], widths: {}, pinned: [] },
  chips: [],
  expression: "",
  sort: [],
  density: "comfortable",
  mode: "grid",
};

/** `"<schemaId>:<steps joined by .>"`, a row index being `*`, so every row's sub-list shares one set of views. */
export const viewKey = (schemaId: string, path: Step[]): string => `${schemaId}:${path.map((s) => (typeof s === "number" ? "*" : s)).join(".")}`;

const DENSITIES = ["compact", "comfortable", "spacious"];
const OPS = ["contains", "not", "equals", "startsWith", "empty", "notEmpty", "eq", "gt", "lt", "between", "in", "isNot"];
const obj = (v: unknown): Record<string, unknown> | null => (v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : null);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

/** Each field is taken only when it has the right shape; anything else is the default. */
export function readLayout(raw: Record<string, unknown>): ViewLayout {
  const c = obj(raw.columns);
  const widths: Record<string, number> = {};
  for (const [k, w] of Object.entries(obj(c?.widths) ?? {})) if (typeof w === "number" && Number.isFinite(w) && w >= 48 && w <= 800) widths[k] = w;
  const chips: Chip[] = [];
  if (Array.isArray(raw.chips)) {
    for (const x of raw.chips) {
      const o = obj(x);
      if (!o || typeof o.key !== "string" || typeof o.value !== "string" || typeof o.op !== "string" || !OPS.includes(o.op) || o.quick === EDITED) continue;
      const more = Object.fromEntries((["value2", "label", "quick"] as const).flatMap((k) => (typeof o[k] === "string" ? [[k, o[k]]] : [])));
      chips.push({ key: o.key, op: o.op as Chip["op"], value: o.value, ...more });
    }
  }
  const sort: SortKey[] = [];
  if (Array.isArray(raw.sort)) {
    for (const x of raw.sort) {
      const o = obj(x);
      if (o && typeof o.key === "string" && typeof o.descending === "boolean") sort.push({ key: o.key, descending: o.descending });
    }
  }
  return {
    columns: { order: strings(c?.order), hidden: strings(c?.hidden), widths, pinned: strings(c?.pinned) },
    chips,
    expression: typeof raw.expression === "string" ? raw.expression : "",
    sort,
    density: DENSITIES.includes(raw.density as string) ? (raw.density as Density) : DEFAULT_LAYOUT.density,
    mode: raw.mode === "tiles" || raw.mode === "record" ? raw.mode : "grid",
  };
}

/** The stored form: fields a newer studio wrote survive under the ones this studio owns. */
export const toSaved = (view: View, raw: Record<string, unknown> | undefined): SavedView => ({
  id: view.id,
  name: view.name,
  layout: { ...raw, ...view.layout, chips: kept(view.layout.chips) },
});

/** Find by name shows its row in the working layout: no chips, no sort, the query as the filter; density, columns and grid or tiles stay. */
export const focusLayout = (work: ViewLayout, query: string): ViewLayout => ({ ...work, chips: [], sort: [], expression: query });

const canon = (v: unknown): string =>
  JSON.stringify(v, (_, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : x));
/** A quick chip's label is only its choice's name of today (quick.ts `refreshed`), and the pinned-rows chip's numbers
 *  are the pins of today and of this client (record/pinnedRows.ts): neither is a change to a view. */
const unnamed = (v: ViewLayout): ViewLayout => ({ ...v, chips: kept(v.chips).map((c) => (c.quick ? { ...c, label: undefined, ...(c.quick === PINNED && { value: "" }) } : c)) });
export const sameLayout = (a: ViewLayout, b: ViewLayout): boolean => canon(unnamed(a)) === canon(unnamed(b));
/** A view as shown: a built-in one takes the quick chips chosen in place of its own, so they are no change to it. */
export const withQuick = (v: View, quick: Chip[]): ViewLayout => (v.builtin ? { ...v.layout, chips: [...quick, ...v.layout.chips.filter((c) => !c.quick)] } : v.layout);

const hideAllBut = (columns: ColumnView[], keep: (c: ColumnView) => boolean): ViewLayout => ({
  ...DEFAULT_LAYOUT,
  columns: { ...DEFAULT_LAYOUT.columns, hidden: columns.filter((c) => !keep(c)).map((c) => c.key) },
});
/** The lists with a bar of quick filters (quick.ts). */
export const QUICK_LISTS = ["ITEM:items", "SKIL:skills", "NPCQ:npcs", "NPCQ:quests", "CASH:products", "MONS:monsters", "SKIL:npc_skills", "SETI:sets", "DLCL:records"];
/** In this order; the row's header has the name. */
const ITEM_STATS = (
  "type type_id item_id required_level attack attack_spread defense resistance absorption str dex rec int wis luc restore record2a attack_range element slots quality set_id family jobs mode"
).split(" ");
/** A list's own view of shStudio's columns, in its order: its id, name and columns (session/inside.rs names the values
 *  inside a row). NPCs: Type, UID, Name, Cntr, Shape, Profession, # Items, Dest 1 to 3, # Qst In and Out, Qst In and Out
 *  (start_quests is the first list after an NPC's record). Skills: ID, Type, Icon, Anim, Desc,
 *  the classes and PrevSkill of level 1. Quests: ID, Name, Lvl min and max, Type (the objective), Mode (how it starts),
 *  Reward, Default, Repeat. */
const LISTS: Record<string, [string, string, string[]]> = {
  "NPCQ:npcs": [
    "builtin:npc-list", "NPC list",
    "type template_id name country model merchant_subtype shop_items_count gates[0].label gates[1].label gates[2].label start_quests_count end_quests_count start_quests end_quests".split(" "),
  ],
  "SKIL:skills": [
    "builtin:skill-list", "Skill list",
    ["id", ...["type_detail", "type_show", "icon", "animation_selector", "description", "job_flags", "previous_skill_id"].map((k) => `levels[0].${k}`), "levels"],
  ],
  "NPCQ:quests": [
    "builtin:quest-list", "Quest list",
    "id name minimum_level maximum_level end_type start_type result_user_select result_type receive_time".split(" "),
  ],
};

/** The item list's own view: every column with all kinds shown, and for a kind those that matter for it. */
export const BY_KIND = "builtin:by-kind";
const choosesKind = (c: Chip) => /^(kind|slot):/.test(c.quick ?? "");
/** The kind chosen, and its slot: Lapisia has other columns than Lapis. */
const kindOf = (w: ViewLayout): string => w.chips.filter(choosesKind).map((c) => c.quick).join(" ");
const inFilter = (key: string, filter: string) => new RegExp(`(^|[,|])\\s*${key}\\s*(\\[\\d+\\]\\s*)?[!<>=~^@]`, "i").test(filter);

/** The column layout shown: in "By kind" (`byKind`) the one the user made for the kind and slot chosen, else its columns
 *  that matter (`ColumnView.place`, record/names.ts). `filter`: the typed filter by column keys; a column it, a chip or
 *  the sort uses is shown too, also one the user hid. */
export function shownColumns(w: ViewLayout, byKind: boolean, columns: ColumnView[], filter: string): ColumnLayout {
  const kind = byKind && kindOf(w);
  if (!kind) return w.columns;
  const used = (key: string) => w.sort.some((s) => s.key === key) || w.chips.some((c) => !choosesKind(c) && c.key.split("[")[0] === key) || inFilter(key, filter);
  const own = w.kinds?.[kind];
  if (own) return { ...w.columns, order: own.order, hidden: own.hidden.filter((key) => !used(key)) };
  if (!columns.some((c) => c.place !== undefined)) return w.columns;
  return {
    ...w.columns,
    order: columns.filter((c) => c.place !== undefined).sort((a, b) => a.place! - b.place!).map((c) => c.key),
    hidden: columns.filter((c) => c.place === undefined && !used(c.key)).map((c) => c.key),
  };
}

/** The working layout after the columns shown (`was`) became `next`: for a kind, its order and hidden columns are the
 *  user's own from then on, until "Restore default" empties both; widths and pinned columns are every kind's. A column
 *  they hid and only the sort or a filter shows (`shownColumns`) stays hidden after it. */
export function withColumns(w: ViewLayout, byKind: boolean, was: ColumnLayout, next: ColumnLayout): ViewLayout {
  const kind = byKind && kindOf(w);
  if (!kind) return { ...w, columns: next };
  const { order, hidden, ...rest } = next;
  const work = { ...w, columns: { ...w.columns, ...rest } };
  if (canon([order, hidden]) === canon([was.order, was.hidden])) return work;
  const { [kind]: _, ...others } = w.kinds ?? {};
  const lent = (w.kinds?.[kind]?.hidden ?? []).filter((key) => !was.hidden.includes(key) && !hidden.includes(key));
  const kinds = order.length || hidden.length ? { ...others, [kind]: { order, hidden: [...hidden, ...lent] } } : others;
  return { ...work, kinds: Object.keys(kinds).length ? kinds : undefined };
}

export function builtinViews(schemaId: string, path: Step[], columns: ColumnView[], identityField: string | null): View[] {
  // Nine slots are wider than the window: the monster a rate belongs to stays in view.
  const layout = schemaId === "sDRP" ? { ...DEFAULT_LAYOUT, columns: { ...DEFAULT_LAYOUT.columns, pinned: ["mobid"] } } : DEFAULT_LAYOUT;
  const out: View[] = [{ id: "builtin:all", name: "All columns", builtin: true, layout }];
  if (viewKey(schemaId, path) === "ITEM:items") out.unshift({ id: BY_KIND, name: "By kind", builtin: true, layout });
  const text = (c: ColumnView) => c.key === identityField || c.partOf === "key" || c.partOf === "#" || c.kind === "utf8" || c.kind === "codePage";
  if (columns.some(text)) out.push({ id: "builtin:text", name: "Names and text", builtin: true, layout: hideAllBut(columns, text) });
  if (viewKey(schemaId, path) === "ITEM:items" && columns.some((c) => c.partOf)) {
    const { columns: shown, ...rest } = hideAllBut(columns, (c) => ITEM_STATS.includes(c.key));
    out.push({ id: "builtin:item-stats", name: "Stats", builtin: true, layout: { ...rest, columns: { ...shown, order: ITEM_STATS } } });
  }
  const list = LISTS[viewKey(schemaId, path)];
  if (list && columns.some((c) => list[2].includes(c.key))) {
    const [id, name, order] = list;
    const { columns: shown, ...rest } = hideAllBut(columns, (c) => order.includes(c.key));
    out.push({ id, name, builtin: true, layout: { ...rest, columns: { ...shown, order: order.filter((k) => columns.some((c) => c.key === k)) } } });
  }
  // The skill list opens on Character skills.
  return viewKey(schemaId, path) === "SKIL:skills" ? out.map((v) => ({ ...v, layout: { ...v.layout, chips: skillsDefault() } })) : out;
}

export function newViewId(existing: string[], now: number): string {
  const base = "v" + now.toString(36);
  let id = base;
  for (let n = 2; existing.includes(id); n++) id = `${base}-${n}`;
  return id;
}
