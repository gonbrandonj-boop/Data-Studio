// The quick filters over a list: an item's kind, slot, class and faction, a skill's class, an NPC's role. Each choice is
// one filter chip, or a few, marked `quick` (`filter:choice`), so a saved view keeps it. Pure: no React.

import type { IconCell } from "../../lib/api";
import { ROLES, MALL_TABS, SKILL_TABS } from "../record/forms.ts";
import type { Option } from "../record/form.ts";
import { CLASSES, FITS, itemCategory, WEAPONS } from "../record/item.ts";
import type { Chip } from "./filters.ts";
import { NO_OWN, type OwnNames } from "./ownShown.ts";
import { keysIn, insideWords, slotName, typesIn } from "./ownWords.ts";
import { chipsOf, NONZERO, SKILL_GROUPS } from "./skillTabs.ts";

type Condition = { key: string; value: string; op?: Chip["op"] };
/** `op`: `in` unless it says another. `and`: more conditions, a chip each. `title`: the rule in plain words. `color`, `icon`: an own category's. */
export type Choice = Condition & { id: string; name: string; and?: Condition[]; title?: string; color?: string; icon?: IconCell | null };
/** `all`: the tab of no choice when it is not "All" (drawn last). */
export type Quick = { id: string; name: string; as: "tabs" | "menu"; choices: Choice[]; all?: { name: string; title: string } };

/** The kinds of item, each with its slots: a name and the game's item categories. */
export const KINDS: [string, string, [string, number[]][]][] = [
  ["weapons", "Weapons", WEAPONS.map((name, i) => [name, [i + 1]])],
  ["armor", "Armor", [["Helmets", [16, 31]], ["Upper armor", [17, 32]], ["Lower armor", [18, 33]], ["Gloves", [20, 35]], ["Boots", [21, 36]], ["Shields", [19, 34]]]],
  ["accessories", "Accessories", [["Necklaces", [23]], ["Rings", [22]], ["Bracelets", [40]]]],
  ["cloaks", "Cloaks", [["Cloaks", [24, 39]]]],
  ["lapis", "Lapis", [["Lapis", [30]], ["Lapisia", [95]]]],
  ["mounts", "Mounts", [["Mounts", [42, 125]]]],
  ["pets", "Pets", [["Pets", [120, 123]]]],
  ["wings", "Wings", [["Wings", [121, 221]]]],
  ["costumes", "Costumes", [["Costumes", [150, 151]]]],
  // The newer Episode 8 client's (item.ts EP8_KINDS): a skin of type 200 + n is drawn on weapons of type n.
  ["sigils", "Sigils", [["Sigils", [140]]]],
  ["skins", "Weapon skins", [...WEAPONS.map((name, i): [string, number[]] => [name, [201 + i]]), ["Shields", [219, 234]]]],
  ["consumables", "Consumables", [["Consumables", [25, 100]]]],
  // Types 27 and 99: what the game calls quest items. Saved views keep the id.
  ["materials", "Quest items", [["Quest items", [27]]]],
];
const TYPES = Array.from({ length: 256 }, (_, t) => t);
const KNOWN = KINDS.flatMap(([, , slots]) => slots.flatMap(([, of]) => of));

/** The item keys (`type << 8 | id`) of every type whose category passes, as a filter's ranges. */
function keysOf(test: (category: number) => boolean): string {
  const out: [number, number][] = [];
  for (let type = 0; type < 256; type++) {
    if (!test(itemCategory(type))) continue;
    const last = out.at(-1);
    if (last?.[1] === type - 1) last[1] = type;
    else out.push([type, type]);
  }
  return out.map(([lo, hi]) => `${lo * 256}..${hi * 256 + 255}`).join("|");
}
const LAPIS = KINDS.find(([id]) => id === "lapis")![2].flatMap(([, of]) => of);
/** The keys of every item but the lapis, which keep what they fit where others keep their level, faction and classes. */
export const notLapis = (): string => keysOf((c) => !LAPIS.includes(c));

const oneOf = (key: string, options: readonly Option[]): Choice[] => options.map(([n, name]) => ({ id: String(n), name, key, value: String(n) }));
const classes = (key: string): Quick => ({ id: "class", name: "Class", as: "menu", choices: CLASSES.map((name, i) => ({ id: String(i), name, key: `${key}[${i}]`, value: NONZERO })) });
/** 0 to 2 are Light, 3 to 5 Fury, 6 both; of an item every other number too. */
const faction = (key: string, most = 6): Quick => ({
  id: "faction", name: "Faction", as: "menu",
  choices: [{ id: "light", name: "Light", key, value: most > 6 ? `0..2|6..${most}` : "0..2|6" }, { id: "fury", name: "Fury", key, value: `3..${most}` }],
});
/** A lapis and a lapisia keep what they fit where other items keep who can use them, in the order of `FITS`. */
const FIT_KEYS = ["required_level", "family", ...CLASSES.map((_, i) => `jobs[${i}]`), "mode", "record16"];

const KIND: Quick = {
  id: "kind", name: "Kind", as: "tabs",
  choices: [
    ...KINDS.map(([id, name, slots]) => ({ id, name, key: "key", value: keysOf((c) => slots.some(([, of]) => of.includes(c))) })),
    { id: "other", name: "Other", key: "key", value: keysOf((c) => !KNOWN.includes(c)) },
  ],
};
/** The user's own categories are kinds too, after the built-in ones. */
const OWN = "own-";
export const isOwnKind = (kind: string | null): boolean => kind?.startsWith(OWN) ?? false;
const ownKinds = (own: OwnNames): Choice[] =>
  own.categories.map((c) => ({ id: OWN + c.id, name: c.name, key: "key", value: keysIn(c), title: `Your category ${c.name}: ${insideWords(c)}`, color: c.color, icon: c.icon }));
/** Whether a kind has lapis in it. */
const hasLapis = (kind: string, own: OwnNames): boolean =>
  kind === "lapis" || own.categories.some((c) => OWN + c.id === kind && typesIn(c).some((t) => LAPIS.includes(itemCategory(t))));
/** An item whose name is `???014`: labels.rs `is_placeholder`. */
const NAMES: Quick = {
  id: "names", name: "Names", as: "menu",
  choices: [{ id: "named", name: "With a name", key: "name_text", value: "??", op: "not" }, { id: "unnamed", name: "No name (???)", key: "name_text", value: "??", op: "contains" }],
};

/** Only the rows the rule `c` keeps. */
const valid = (title: string, c: Condition, ...and: Condition[]): Quick => ({ id: "valid", name: "Rows", as: "menu", choices: [{ id: "valid", name: "Valid only", title, ...c, and }] });
const named = (key: string): Quick => valid("Rows with a name that is not ???", { key, value: "??", op: "not" }, { key, value: "", op: "notEmpty" });
/** shStudio's MobSkillList and RawSkillList: its other skill lists leave out an effect of 0 (skillTabs.ts). */
const NPC_SKILL_TABS: Quick = {
  id: "group", name: "Kind", as: "tabs",
  choices: [{ id: "mobs", name: "Mobs", key: "levels[0].type_detail", value: NONZERO, title: "Mobs: skills that do something (level 1's Effect is not None)" }],
  all: { name: "Raw", title: "Raw: every skill, also those whose Effect is None" },
};

/** shStudio's tabs of the NPC list: merchants (role 1), gate keepers (role 2) and every other role. */
const NPC_TABS: Quick = {
  id: "group", name: "Kind", as: "tabs",
  choices: [{ id: "standard", name: "Standard NPCs", key: "type", value: "0|3..255" }, { id: "gate", name: "Gate keepers", key: "type", value: "2" }, { id: "merchant", name: "Merchants", key: "type", value: "1" }],
};

/** `who`: class and faction are offered for every kind too, by a list that leaves the lapis out itself (goods.ts). */
function items(kind: string | null, own: OwnNames, who = kind !== null && !(isOwnKind(kind) && hasLapis(kind, own))): Quick[] {
  const slots = KINDS.find(([id]) => id === kind)?.[2] ?? [];
  const slot: Quick = { id: "slot", name: kind === "weapons" ? "Weapon" : "Type", as: "menu", choices: slots.map(([name, of]) => ({ id: name, name: slotName(name, TYPES.filter((t) => of.includes(itemCategory(t))), own), key: "key", value: keysOf((c) => of.includes(c)) })) };
  const fits: Quick = { id: "fits", name: "Fits", as: "menu", choices: FITS.map((name, i) => ({ id: String(i), name, key: FIT_KEYS[i] as string, value: NONZERO })) };
  // With every kind shown, "class" would also find the lapis that fit a slot: it is offered once a kind is chosen.
  const use = !who ? [] : kind === "lapis" ? [fits] : [classes("jobs"), faction("family", 255)];
  return [own.categories.length ? { ...KIND, choices: [...KIND.choices, ...ownKinds(own)] } : KIND, ...(slots.length > 1 ? [slot] : []), ...use, NAMES];
}

/** Kinds only the newer Episode 8 client's items have: a tab only where the table holds one. */
const HELD_ONLY = ["sigils", "skins"];
/** The kind tabs of a table that holds the item types `held`: a kind of `HELD_ONLY` none of them is of is left out. */
export function heldKinds(filters: Quick[], held: readonly number[] | undefined): Quick[] {
  if (!held) return filters;
  const has = (id: string) => KINDS.find(([k]) => k === id)![2].some(([, of]) => of.some((t) => held.includes(t)));
  return filters.map((q) => (q.id !== "kind" ? q : { ...q, choices: q.choices.filter((c) => !HELD_ONLY.includes(c.id) || has(c.id)) }));
}

/** The quick filters of a list (views.ts `viewKey`) with these chips set. `own`: the user's names and categories. */
export function quickFilters(list: string, chips: Chip[], own = NO_OWN): Quick[] {
  switch (list) {
    case "ITEM:items": return items(chosen(chips, "kind"), own);
    case "ITEM:goods": return items(chosen(chips, "kind"), own, true);
    case "SKIL:skills":
      return [SKILL_GROUPS, classes("levels[0].job_flags"), faction("levels[0].race_faction_selector"), { id: "tab", name: "Tab", as: "menu", choices: oneOf("levels[0].type_show", SKILL_TABS) }];
    // A filter cannot read the name, which is in the levels. Its description is ??? in the same rows (all 324 of Episode 4, 642 of Episode 6).
    case "SKIL:npc_skills": return [NPC_SKILL_TABS, classes("levels[0].job_flags"), valid("Skills whose text is not ???", { key: "levels[0].description", value: "??", op: "not" })];
    case "MONS:monsters": return [named("display_name")];
    case "SETI:sets": return [named("name")];
    // The whole list as text, so this holds for records of 6 parts, the only count there is (episode_small.rs, ep8_tables.rs):
    // the filter language cannot say "any part is not 0".
    case "DLCL:records": return [valid("Costumes with at least one part that is not 0", { key: "parts", value: "0 0 0 0 0 0", op: "isNot" })];
    case "NPCQ:npcs": return [NPC_TABS, { id: "role", name: "Type", as: "menu", choices: oneOf("type", ROLES) }];
    case "NPCQ:quests": return [classes("job_allowed"), faction("faction")];
    case "CASH:products": return [{ id: "tab", name: "Tab", as: "tabs", choices: oneOf("category", MALL_TABS) }];
    default: return [];
  }
}

/** The choice a quick filter is on, or null. */
export const chosen = (chips: Chip[], id: string): string | null => chips.find((c) => c.quick?.startsWith(`${id}:`))?.quick?.slice(id.length + 1) ?? null;

/** Quick chips no filter offers (a saved view of another studio version): the bar shows them to be removed. */
export const strays = (list: string, chips: Chip[], own = NO_OWN): Chip[] => {
  const offered = quickFilters(list, chips, own).flatMap((q) => q.choices.flatMap((c) => [c, ...(c.and ?? [])].map((x) => `${q.id}:${c.id} ${x.key} ${x.value}`)));
  return chips.filter((c) => c.quick && !offered.includes(`${c.quick} ${c.key} ${c.value}`));
};

/** The chips with each choice meaning what it does in this table: a view is kept for every item table; its label is the choice's name of today. The same array when nothing changes. */
export function refreshed(list: string, chips: Chip[], own = NO_OWN): Chip[] {
  const now = new Map<string, Chip>(quickFilters(list, chips, own).flatMap((q) => q.choices.map((c) => [`${q.id}:${c.id}`, chipsOf(q, c)[0]!] as const)));
  const next = chips.map((c) => {
    const chip = c.quick && c.op === "in" ? now.get(c.quick) : undefined;
    return chip?.key !== c.key || (chip.value === c.value && chip.label === c.label) ? c : { ...c, value: chip.value, label: chip.label };
  });
  return next.some((c, i) => c !== chips[i]) ? next : chips;
}

/** The chips with quick filter `q` set to `choice` (null: off). A new kind drops the choices it does not have. */
export function choose(list: string, chips: Chip[], q: Quick, choice: string | null, own = NO_OWN): Chip[] {
  const c = q.choices.find((x) => x.id === choice);
  const chip = c ? chipsOf(q, c) : [];
  const next = [...chips.filter((x) => !x.quick?.startsWith(`${q.id}:`)), ...chip];
  const gone = strays(list, next, own).filter((x) => !strays(list, chips, own).includes(x));
  return next.filter((x) => !gone.includes(x));
}

/** How far the mouse moves, in pixels, before a press on the tabs becomes a drag (a shorter move is still a click). */
export const DRAG_START = 4;

/** The strip's scroll while the mouse, pressed at `fromX` with the strip at `fromLeft`, is at `x`: null until the move
 * passes [`DRAG_START`]. The tabs follow the mouse, so moving right shows the tabs to the left. */
export const dragScroll = (fromX: number, fromLeft: number, x: number): number | null =>
  Math.abs(x - fromX) < DRAG_START ? null : fromLeft - (x - fromX);

/** The least room the quick filters take, in px, as QuickBar.tsx draws them: a strip of kinds (128) between its two
 *  arrows (20 each), "Grades…" (68), a drop-down (88) and a filter that is not one of the list's (64), each with the
 *  8 between two parts. Measured 2026-12-25: counted short, the filters lay over the tools beside them. */
/** `narrow`: under 860 of the table's pane a strip is one drop-down, and counts as one. */
export const leastWidth = (strips: number, menus: number, grades: boolean, stray: number, narrow = false): number =>
  Math.max(0, strips * (narrow ? 96 : 192) + menus * 96 + (grades ? 76 : 0) + stray * 72 - 8);
