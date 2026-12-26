// The quest form (NpcQuest.SData's quests): shStudio's "Quest Details" lines, tables and words, with the
// names of what each number points at, and what the client does with each text. The grid keeps forms.ts `quest` for its
// titles. Pure: no React.

import type { ColumnView, GridView, Step } from "../../lib/api";
import { fieldMatches, isId, keyOf, otherFields, plainField, within, words, type Field, type Get, type Group, type Option } from "./form.ts";
import { LATER_QUESTS, ROLES } from "./forms.ts";
import { noted } from "./smallForms.ts";
import { CLASSES, FACTIONS } from "./item.ts";

/** What a number names; `byId`: a quest the backend has no label for, found by its id (FindQuest: id N is row N - 1). */
export interface Named {
  kind: "item" | "monster" | "npc" | "quest";
  at: Step[];
  byId?: true;
}
/** Values shown together (an item's type, id and count), and the name of what they point at. */
export interface Part {
  cells: Field[];
  /** The heading of each cell, in a table. */
  heads?: string[];
  /** Words in front of the cells, where the column says something else (shStudio's "PvP kills" under "Mobs to fight"). */
  title?: string;
  named?: Named;
}
/** A line of the form, or a row of a table (`label` its number, `parts` one per column or null); `at`: the row's place in
 *  its own list. */
export interface Line {
  label: string;
  parts: (Part | null)[];
  hint?: string;
  at?: Step[];
}
/** A text: shStudio's name, what shStudio says it is for, and what the client does otherwise. */
export interface Text {
  label: string;
  for?: string;
  note?: string;
  field: Field;
}
/** How many rows the lists inside a quest have. */
export interface Counts {
  start_items: number;
  required_items: number;
  results: number;
  npc_texts: number;
}
interface Layout {
  lines: Line[];
  items: Line[];
  rewards: Line[];
  footer: Line[];
  texts: Text[];
  /** Values shStudio does not show, first under "Other values". */
  others: Field[];
}

export const QUEST = "Quest";
/** The quest as it is played (questFlow.ts): drawn after the quest's own lines, and a place to jump to. */
export const FLOW = "Flow";
export const ITEMS = "Items and mobs";
export const TEXTS = "Texts";
export const REWARDS = "Rewards";
export const ITEM_COLUMNS = ["Received items", "Items to farm", "Mobs to fight"];
export const REWARD_COLUMNS = ["Mob counter", "Item counter", "Gold", "XP", "Item 1", "Item 2", "Item 3", "Unlock"];
/** What shStudio shows, and what NpcQuest.SData always holds (npc_quest.rs RESULTS, NPC_TEXTS, QUEST_ITEMS). */
export const NOMINAL: Counts = { start_items: 3, required_items: 3, results: 6, npc_texts: 4 };
/** What the reward columns do in this client, where shStudio's words do not say it. */
export const REWARD_SAY: Record<string, string> = {
  // The server: QuestFinish tries results 2, 1, 0 at +0x160 + 32 x index, the EP5 stride, over 40-byte blocks:
  // index 0 lands on reward 1's own
  // counters, 1 and 2 on bytes of rewards 1 and 2 that are not counters. The journal: QuestReadyFlag and QuestObjectives.
  "Mob counter": "Which mob's kills earn this reward (1: mob 1, 2: mob 2) and how many, when Give default reward is No and the choice beside it 0. The server tries rewards 3, 2, then 1 and gives the first whose count is reached, else reward 1; it reads rewards 2 and 3 where an older file layout had them, so only reward 1's counter is read as typed. The journal counts reward 1's",
  "Item counter": "Which item to farm (1 to 3) and how many earn this reward, by the same rule: the server tries rewards 3, 2, then 1, and only reward 1's counter is read as typed. The journal counts reward 1's count of the item that reward 1's first item type (1 to 3) names, not this id",
  // The journal names the next quest among the rewards.
  Unlock: "The quest that comes next",
};
/** QuestDialogBody. */
export const TEXTS_SAY = "In the quest dialogs a text ends at its first <.";
/** A reward's columns in the table and the texts; the rest of its values are its "Other values". */
const REWARD_KEYS = ["need_mob_id", "need_mob_count", "need_item_id", "need_item_count", "gold", "experience", "reward_items", "next_quest_id", "response"];
/** need_og is given, not needed (sysmsg 505); need_time, need_hg, need_vg have no
 *  client reader. */
const REWARD_OTHERS: Record<string, Partial<Field>> = { need_og: { label: "kill points", hint: "Given with the reward, whatever the column is called" } };

const f = (label: string, path: Step[], more?: Partial<Field>): Field => ({ label, at: [path], ...more });
const names = (list: string[]): Option[] => list.map((n, i) => [i, n]);
const one = (label: string, key: string, more?: Partial<Field>, hint?: string): Line => ({ label, parts: [{ cells: [f(label, [key], more)] }], ...(hint && { hint }) });

/** `end_type`; shStudio calls 2 "PvE" and 3 "PvP". */
export const KINDS = names(["Talk to an NPC", "Deliver items", "PvE: kill mobs", "PvP: kill players"]);
/** `start_type` (3 and 4 are the server's). */
export const STARTS = names(["Given by an NPC (its type must be set)", "Standard quest given by an NPC", "Given by an NPC to who holds the start item", "Using the start item", "A timed flag"]);
/** `growth > player.growth` refuses. */
const IN_MODE = names(["Easy or higher", "Normal or higher", "Hard or higher", "Ultimate"]);
/** `result_user_select`: not 0, the player picks ("Choice N"); the server
 *  takes a choice below it only, and in every quest it is the number of rewards filled. */
export const PICKS: Option[] = [[0, "Give all rewards or the one matching above criteria"], [1, "The player takes reward 1"], ...[2, 3, 4, 5, 6].map((n): Option => [n, `The player chooses one of rewards 1 to ${n}`])];
/** `receive_time`: the client repeats only 1, the server any number but 0. */
const REPEATS = names(["No", "Yes, repeats", "The server repeats it; this client keeps it done"]);
/** need_mob_id: 1 the first counter, any other the second. */
const COUNTER = names(["None", "Mob 1", "Mob 2"]);

/** An item's type, id and count (a QuestItem); its name is on the id (rules.rs QuestItem). */
const item = (label: string, at: Step[]): Part => ({
  heads: ["Type", "TypeID", "Count"],
  cells: [f(`${label}, type`, [...at, "type"]), f(`${label}, TypeID`, [...at, "type_id"]), f(`${label}, count`, [...at, "count"])],
  named: { kind: "item", at: [...at, "type_id"] },
});

function lines(episode8: boolean): Line[] {
  const npc = (label: string, side: "start" | "end", hint: string): Line => ({
    label,
    parts: [{ heads: ["Type", "Id"], cells: [f(`${label}, NPC type`, [`${side}_npc_type`], { options: ROLES }), f(`${label}, NPC id`, [`${side}_npc_template_id`])], named: { kind: "npc", at: [`${side}_npc_template_id`] } }],
    hint,
  });
  // hg and vg are two more previous quests; vg counts only above 0.
  const requires = (n: number, key: string): Part => ({ cells: [f(`Requires, quest ${n}`, [key])], named: { kind: "quest", at: [key], ...(n > 1 && { byId: true as const }) } });
  return [
    one("Name of quest", "name"),
    one("Quest ID", "id"),
    // EndNpcMatches for every kind, with the type required for 1 to 3.
    one("Type of quest", "end_type", { options: episode8 ? [...KINDS, ...LATER_QUESTS] : KINDS }, "What finishes it, at the NPC it is received by; delivering and killing also refuse NPC type 0"),
    one("Obtained", "start_type", { options: STARTS }),
    one("Quest for", "faction", { options: FACTIONS }),
    one("In mode", "growth", { options: IN_MODE }),
    { label: "Classes", parts: [{ cells: CLASSES.map((label, i): Field => ({ label, at: [["job_allowed", i]], control: "flag", set: "Classes" })) }] },
    { label: "Level", parts: [{ heads: ["From", "To"], cells: [f("Level from", ["minimum_level"]), f("Level to", ["maximum_level"])] }] },
    one("Delay", "time", { unit: "min" }, "0: no limit"),
    npc("Given by", "start", "That NPC's list of quests it starts must hold this one too"),
    npc("Received by", "end", "That NPC's list of quests it ends must hold this one too"),
    { label: "Requires", parts: [requires(1, "previous_quest_id"), requires(2, "hg"), requires(3, "vg")], hint: "Any one of the three done is enough; all 0 is none" },
    one("Repeatable", "receive_time", { options: REPEATS }),
  ];
}

function items(c: Counts): Line[] {
  const mob = (n: number): Part => ({
    heads: ["Type", "Count"],
    cells: [f(`Mob to fight ${n}, type`, [`required_mob_id${n}`]), f(`Mob to fight ${n}, count`, [`required_mob_count${n}`])],
    named: { kind: "monster", at: [`required_mob_id${n}`] },
  });
  return Array.from({ length: Math.max(c.start_items, c.required_items, 3) }, (_, i): Line => ({
    label: String(i + 1),
    parts: [
      i < c.start_items ? item(`Received item ${i + 1}`, ["start_items", i]) : null,
      i < c.required_items ? item(`Item to farm ${i + 1}`, ["required_items", i]) : null,
      i < 2 ? mob(i + 1) : i === 2 ? { title: "PvP kills", cells: [f("PvP kills", ["pvp_kills"])] } : null,
    ],
  }));
}

function reward(r: number): Line {
  const at = ["results", r];
  const n = `Reward ${r + 1}`;
  const one = (label: string, key: string, more?: Partial<Field>): Part => ({ cells: [f(`${n}, ${label}`, [...at, key], more)] });
  return {
    label: String(r + 1),
    at,
    parts: [
      { heads: ["Mob", "Count"], cells: [f(`${n}, mob counter`, [...at, "need_mob_id"], { options: COUNTER }), f(`${n}, mob count`, [...at, "need_mob_count"])] },
      { heads: ["Id", "Count"], cells: [f(`${n}, item counter`, [...at, "need_item_id"]), f(`${n}, item count`, [...at, "need_item_count"])] },
      one("gold", "gold"),
      one("XP", "experience"),
      ...[0, 1, 2].map((i) => item(`${n}, item ${i + 1}`, [...at, "reward_items", i])),
      { ...one("unlock", "next_quest_id"), named: { kind: "quest", at: [...at, "next_quest_id"] } },
    ],
  };
}

/** The values of reward `r` the table leaves out, as fields of their own. */
export const rewardOthers = (columns: readonly ColumnView[], r: number): Field[] =>
  columns.filter((c) => !REWARD_KEYS.includes(c.key) && !isId(c)).map((c) => {
    const more = REWARD_OTHERS[c.key];
    return within(["results", r], { ...noted("QuestResult", [plainField(c)])[0]!, ...more, label: `Reward ${r + 1}, ${more?.label ?? words(c.key).toLowerCase()}` });
  });

function texts(c: Counts): Text[] {
  const long = { control: "long" } as const;
  const npc = (i: number) => f(["Initial Description", "Welcome Msg", "Reminder instructions", "Alternate Response"][i] ?? `NPC text ${i + 1}`, ["npc_texts", i], long);
  const text = (field: Field, more: Omit<Text, "label" | "field"> = {}): Text => ({ label: field.label, field, ...more });
  const has = (i: number) => i < c.npc_texts;
  return [
    // npcTexts[1]: only a dialog of index 4 would show it; none opens (EndDialog at 525, 544, 560, 574).
    ...(has(1) ? [text(npc(1), { note: "The client does not show it." })] : []),
    // The accept dialog and the journal's detail.
    ...(has(0) ? [text(npc(0), { for: "displayed when quest is given, also 'Quest Info' in quest window" })] : []),
    // The journal's description; the unmet dialog, index 6.
    text(f("Summary", ["description"], long), { for: "'Quest Mission' in quest window", note: "The client also shows it at the NPC it is received by while the requirements are not met." }),
    // Index 5: the NPC that gave it, while it runs.
    ...(has(2) ? [text(npc(2), { for: "displayed by NPC that gave the quest if it is not completed" })] : []),
    // Index 6 would be npcTexts[3]; the client shows the description there.
    ...(has(3) ? [text(npc(3), { for: "displayed when the quest is done or inactive", note: "The client does not show it: where it would, it shows the Summary." })] : []),
    // The end dialog with reward i; result 0 also in the choice dialog.
    ...Array.from({ length: c.results }, (_, i) =>
      i === 0
        ? text(f("Completion Msg", ["results", 0, "response"], long), { for: "displayed when the quest is validated with all requirements fulfilled", note: "Also the window where the player chooses a reward: each <name> in it names a choice." })
        : text(f(`Alternate Completion Msg ${i + 1}`, ["results", i, "response"], long), { note: `Shown instead when the server gives reward ${i + 1}.` }),
    ),
    ...Array.from({ length: Math.max(0, c.npc_texts - 4) }, (_, i) => text(npc(i + 4))),
  ];
}

/** `episode8`: the quest is an Episode 8 client's, whose game has more kinds. */
export function questLayout(c: Counts, episode8 = false): Layout {
  return {
    lines: lines(episode8),
    items: items(c),
    rewards: Array.from({ length: c.results }, (_, r) => reward(r)),
    footer: [
      one("Give default reward", "result_type", { options: names(["No", "Yes"]) }, "No here and 0 beside it: the journal counts from reward 1's counters"),
      one("or", "result_user_select", { label: "Reward choice", options: PICKS }, "Not 0: the player chooses a reward"),
    ],
    texts: texts(c),
    // The start item is named by the form's own field (its id is a reference); a flag set is drawn as one row.
    others: [
      f("Men", ["male_allowed"], { control: "flag", set: "Sex" }), f("Women", ["female_allowed"], { control: "flag", set: "Sex" }),
      f("Start item, type", ["start_item_type"], { hint: "For a quest obtained with an item" }), f("Start item, TypeID", ["start_item_type_id"], { hint: "For a quest obtained with an item" }),
    ],
  };
}

/** The lists' row counts once loaded, else what shStudio shows. */
export function countsOf(views: ReadonlyMap<string, GridView>): Counts {
  const n = (list: keyof Counts) => views.get(keyOf([list]))?.rows.length ?? NOMINAL[list];
  return { start_items: n("start_items"), required_items: n("required_items"), results: n("results"), npc_texts: n("npc_texts") };
}

export const cellsOf = (lines: Line[]): Field[] => lines.flatMap((l) => l.parts.flatMap((p) => p?.cells ?? []));

/** The name beside a reference: the backend's label of the value, or the name of the quest its id finds (0 and less: none). */
export function nameFor(named: Named, get: Get, label: (path: Step[]) => string | undefined, quest: (id: number) => string | undefined): string | undefined {
  if (!named.byId) return label(named.at);
  const id = Number(get(named.at));
  return id > 0 ? quest(id) : undefined;
}

/** What shows under a part: the name of what it points at, undefined for "no name found", or null for nothing (0 points at
 *  nothing, and so does a vg below 1). */
export function partName(part: Part, get: Get, changed: (f: Field) => boolean, label: (path: Step[]) => string | undefined, quest: (id: number) => string | undefined): string | undefined | null {
  const named = part.named;
  if (!named || !(Number(get(named.at)) > 0)) return null;
  const own = part.cells.find((f) => keyOf(f.at[0] as Step[]) === keyOf(named.at));
  const mine = !!own && changed(own);
  // A list's value is named as stored (RecordEditor `nameOf`): another value of the part changed makes that name wrong.
  // A changed id has a name only when it was picked.
  if (!named.byId && named.at.length > 1 && !mine && part.cells.some(changed)) return null;
  return nameFor(named, get, label, quest) ?? (mine ? null : undefined);
}

/** The lines and texts that answer the search `q`, and whether the tables do: every word of it in a value's label, hint,
 *  choices or column, or in the words of the line, column or text. */
export function found(q: string, l: Layout, results: readonly ColumnView[]): { lines: Line[]; texts: Text[]; items: boolean; rewards: boolean } {
  const all = (fields: Field[], words: (string | undefined)[]) =>
    !q || fields.some((f) => fieldMatches(f, q)) || q.toLowerCase().split(/\s+/).every((w) => words.join(" ").toLowerCase().includes(w));
  return {
    lines: l.lines.filter((x) => all(cellsOf([x]), [x.label, x.hint])),
    texts: l.texts.filter((t) => all([t.field], [t.label, t.for, t.note])),
    items: all(cellsOf(l.items), ITEM_COLUMNS),
    rewards: all([...cellsOf(l.rewards), ...cellsOf(l.footer), ...l.rewards.flatMap((_, r) => rewardOthers(results, r))], [...REWARD_COLUMNS, ...l.footer.map((x) => x.label)]),
  };
}

/** The record editor's groups for a quest (its nav, search and picks), then the columns no line shows. */
export function questGroups(head: GridView, views: ReadonlyMap<string, GridView>, episode8 = false): Group[] {
  const l = questLayout(countsOf(views), episode8);
  const results = views.get(keyOf(["results"]))?.columns ?? [];
  const groups: Group[] = [
    { name: QUEST, fields: cellsOf(l.lines) },
    { name: ITEMS, fields: cellsOf(l.items) },
    { name: TEXTS, fields: l.texts.map((t) => t.field) },
    { name: REWARDS, fields: [...cellsOf(l.rewards), ...l.rewards.flatMap((_, r) => rewardOthers(results, r)), ...cellsOf(l.footer)] },
  ];
  const rest = [...l.others, ...otherFields([...groups, { name: "", fields: l.others }], head.columns)];
  return [...groups, { name: "Other values", fields: noted("Quest", rest), folded: true }];
}
