import { test } from "node:test";
import assert from "node:assert/strict";
import type { CellKind, ColumnView, GridView, Step } from "../../src/lib/api.ts";
import { keyOf, otherFields, writeField, type Field, type Get } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import { cellsOf, found, ITEM_COLUMNS, nameFor, NOMINAL, partName, questGroups, questLayout, REWARD_COLUMNS, REWARD_SAY, rewardOthers, type Line } from "../../src/features/record/quest.ts";

// ---- a quest as NpcQuest.SData stores it (sdata/npc_quest.rs QUEST_SLOTS, RESULT_SLOTS, QUEST_ITEMS, REWARDS) ------------

/** Where a value is: the quest's 87 bytes, a result's 33, a text, or the id; `size` bytes, low first. */
type Place = { area: string; byte: number; size: number };
const QUEST_SLOTS: Record<string, [number, number]> = {
  minimum_level: [0, 2], maximum_level: [2, 2], faction: [4, 1], growth: [5, 1], male_allowed: [6, 1], female_allowed: [7, 1], hg: [14, 2], vg: [16, 2], cg: [18, 1], og: [19, 1],
  ig: [20, 1], previous_quest_id: [21, 2], minimum_time: [30, 4], time: [34, 4], start_time: [38, 4], keep_time: [42, 4], receive_time: [46, 4], start_type: [50, 1],
  start_npc_type: [51, 1], start_npc_template_id: [52, 2], start_item_type: [54, 1], start_item_type_id: [55, 1], end_type: [65, 1], end_npc_type: [66, 1],
  end_npc_template_id: [67, 2], pvp_kills: [78, 1], required_mob_id1: [79, 2], required_mob_count1: [81, 1], required_mob_id2: [82, 2], required_mob_count2: [84, 1],
  result_type: [85, 1], result_user_select: [86, 1],
};
const RESULT_SLOTS: Record<string, [number, number]> = {
  need_mob_id: [0, 2], need_mob_count: [2, 1], need_item_id: [3, 1], need_item_count: [4, 1], need_time: [5, 4], need_hg: [9, 2], need_vg: [11, 2], need_og: [13, 1],
  experience: [14, 4], gold: [18, 4], next_quest_id: [31, 2],
};
const LISTS: Record<string, [number, number]> = { job_allowed: [8, 6], party_flags: [23, 7] };
const ITEM = ["type", "type_id", "count"];
const ITEM_AT: Record<string, number> = { start_items: 56, required_items: 69 };

function placeOf(path: Step[]): Place {
  const [a, b, c, d, e] = path as [string, number, string, number, string];
  if (a === "id") return { area: "id", byte: 0, size: 2 };
  if (a === "name" || a === "description") return { area: `text ${a}`, byte: 0, size: 0 };
  if (a === "npc_texts") return { area: `text npc ${b}`, byte: 0, size: 0 };
  if (a === "results" && c === "response") return { area: `text response ${b}`, byte: 0, size: 0 };
  if (a === "results" && c === "reward_items") return { area: `result ${b}`, byte: 22 + 3 * d + ITEM.indexOf(e), size: 1 };
  if (a === "results") return { area: `result ${b}`, byte: RESULT_SLOTS[c]![0], size: RESULT_SLOTS[c]![1] };
  if (a in ITEM_AT) return { area: "fixed", byte: ITEM_AT[a]! + 3 * b + ITEM.indexOf(c), size: 1 };
  if (a in LISTS) return { area: "fixed", byte: LISTS[a]![0] + b, size: 1 };
  const slot = QUEST_SLOTS[a];
  if (!slot) throw new Error(`no place for ${keyOf(path)}`);
  return { area: "fixed", byte: slot[0], size: slot[1] };
}

/** A quest whose every byte and text differs from its neighbours. */
function quest() {
  const bytes = new Map<string, number[]>([["fixed", Array.from({ length: 87 }, (_, i) => (i * 7 + 3) % 251)], ["id", [5, 0]]]);
  for (let r = 0; r < 6; r++) bytes.set(`result ${r}`, Array.from({ length: 33 }, (_, i) => (i * 11 + r * 5 + 1) % 241));
  const texts = new Map<string, string>([["text name", "First Mission in Teos"], ["text description", "This is your first mission"]]);
  for (let i = 0; i < 4; i++) texts.set(`text npc ${i}`, `NPC text ${i}`);
  for (let r = 0; r < 6; r++) texts.set(`text response ${r}`, `Response ${r}`);
  const read = (p: Place) => (p.size === 0 ? texts.get(p.area) : String(bytes.get(p.area)!.slice(p.byte, p.byte + p.size).reduceRight((n, b) => n * 256 + b, 0)));
  const get: Get = (path) => {
    try {
      return read(placeOf(path));
    } catch {
      return undefined;
    }
  };
  const put = (path: Step[], text: string) => {
    const p = placeOf(path);
    if (p.size === 0) return void texts.set(p.area, text);
    const row = bytes.get(p.area)!;
    for (let i = 0, n = Number(text); i < p.size; i++, n = Math.floor(n / 256)) row[p.byte + i] = n % 256;
  };
  const snapshot = () => [...[...bytes].flatMap(([area, row]) => row.map((b, i) => `${area}:${i}=${b}`)), ...[...texts].map(([k, t]) => `${k}=${t}`)];
  return { get, put, snapshot };
}

// ---- the views the record editor loads (sdata/tests.rs) -------------------------------------------------

const col = (key: string, kind: CellKind = "integer", ty = "ubyte"): ColumnView => ({ key, step: key, ty, kind, editable: true, note: "", fixedLen: null });
const grid = (typeName: string, kind: GridView["kind"], columns: ColumnView[], rows = 1) =>
  ({ path: [], kind, typeName, columns, count: rows, matched: rows, search: [], rows: Array.from({ length: rows }, (_, i) => ({ index: i, step: i, label: String(i), cells: [] })), growable: false, identity: null, protectedFields: [] }) as unknown as GridView;
const LIST_KEYS = ["job_allowed", "party_flags", "start_items", "required_items", "results", "npc_texts"];
const QUEST_COLUMNS = [
  "id", "name", "description", "minimum_level", "maximum_level", "faction", "growth", "male_allowed", "female_allowed", "job_allowed", "hg", "vg", "cg", "og", "ig",
  "previous_quest_id", "party_flags", "minimum_time", "time", "start_time", "keep_time", "receive_time", "start_type", "start_npc_type", "start_npc_template_id",
  "start_item_type", "start_item_type_id", "start_items", "end_type", "end_npc_type", "end_npc_template_id", "required_items", "pvp_kills", "required_mob_id1",
  "required_mob_count1", "required_mob_id2", "required_mob_count2", "result_type", "result_user_select", "results", "npc_texts",
].map((k) => col(k, k === "name" || k === "description" ? "utf8" : k === "job_allowed" || k === "party_flags" ? "numbers" : LIST_KEYS.includes(k) ? "list" : "integer"));
const RESULT_COLUMNS = [
  "need_mob_id", "need_mob_count", "need_item_id", "need_item_count", "need_time", "need_hg", "need_vg", "need_og", "experience", "gold", "reward_items", "next_quest_id", "response",
].map((k) => col(k, k === "response" ? "utf8" : k === "reward_items" ? "list" : "integer"));
const head = grid("Quest", "tables", QUEST_COLUMNS);
const views = new Map<string, GridView>([
  [keyOf(["start_items"]), grid("QuestItem", "structs", ITEM.map((k) => col(k)), 3)],
  [keyOf(["required_items"]), grid("QuestItem", "structs", ITEM.map((k) => col(k)), 3)],
  [keyOf(["results"]), grid("QuestResult", "tables", RESULT_COLUMNS, 6)],
  [keyOf(["npc_texts"]), grid("string", "strings", [col("value", "utf8")], 4)],
]);
const layout = questLayout(NOMINAL);

test("the kinds of quest only Episode 8's game has are offered for its quests alone", () => {
  const kinds = (l: typeof layout) => cellsOf(l.lines).find((f) => pathOf(f)[0] === "end_type")!.options!.map(([n]) => n);
  assert.deepEqual(kinds(layout), [0, 1, 2, 3]);
  assert.deepEqual(kinds(questLayout(NOMINAL, true)), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
});
const pathOf = (f: Field) => f.at[0] as Step[];
const allLines = (): Line[] => [...layout.lines, ...layout.items, ...layout.rewards, ...layout.footer];

// ---- where shStudio's lines, rows and columns put their values -----------------------------------------------------------

const fixed = (byte: number, size = 1): Place => ({ area: "fixed", byte, size });
const LINE_PLACES: Record<string, Place[]> = {
  "Name of quest": [{ area: "text name", byte: 0, size: 0 }], "Quest ID": [{ area: "id", byte: 0, size: 2 }], "Type of quest": [fixed(65)], Obtained: [fixed(50)],
  "Quest for": [fixed(4)], "In mode": [fixed(5)], Classes: [8, 9, 10, 11, 12, 13].map((b) => fixed(b)), Level: [fixed(0, 2), fixed(2, 2)],
  Delay: [fixed(34, 4)], "Given by": [fixed(51), fixed(52, 2)], "Received by": [fixed(66), fixed(67, 2)], Requires: [fixed(21, 2), fixed(14, 2), fixed(16, 2)],
  Repeatable: [fixed(46, 4)], "Give default reward": [fixed(85)], or: [fixed(86)],
};
const ITEM_PLACES = (column: number, row: number): Place[] =>
  column === 0 ? [0, 1, 2].map((i) => fixed(56 + 3 * row + i))
  : column === 1 ? [0, 1, 2].map((i) => fixed(69 + 3 * row + i))
  : row === 0 ? [fixed(79, 2), fixed(81)] : row === 1 ? [fixed(82, 2), fixed(84)] : [fixed(78)];
const REWARD_PLACES = (column: string, r: number): Place[] => {
  const at = (byte: number, size = 1): Place => ({ area: `result ${r}`, byte, size });
  const items = /^Item (\d)$/.exec(column);
  if (items) return [0, 1, 2].map((i) => at(22 + 3 * (Number(items[1]) - 1) + i));
  return { "Mob counter": [at(0, 2), at(2)], "Item counter": [at(3), at(4)], Gold: [at(18, 4)], XP: [at(14, 4)], Unlock: [at(31, 2)] }[column]!;
};
const TEXT_PLACES: Record<string, string> = {
  "Welcome Msg": "text npc 1", "Initial Description": "text npc 0", Summary: "text description", "Reminder instructions": "text npc 2", "Alternate Response": "text npc 3",
  "Completion Msg": "text response 0", ...Object.fromEntries([2, 3, 4, 5, 6].map((n) => [`Alternate Completion Msg ${n}`, `text response ${n - 1}`])),
};

/** Every field the form shows, with the place shStudio's coordinates say it writes. */
function shownWithPlaces(): [Field, Place][] {
  const out: [Field, Place][] = [];
  for (const l of [...layout.lines, ...layout.footer]) l.parts.flatMap((p) => p?.cells ?? []).forEach((f, i) => out.push([f, LINE_PLACES[l.label]![i]!]));
  layout.items.forEach((row, r) => row.parts.forEach((p, c) => p?.cells.forEach((f, i) => out.push([f, ITEM_PLACES(c, r)[i]!]))));
  layout.rewards.forEach((row, r) => row.parts.forEach((p, c) => p?.cells.forEach((f, i) => out.push([f, REWARD_PLACES(REWARD_COLUMNS[c]!, r)[i]!]))));
  layout.texts.forEach((t) => out.push([t.field, { area: TEXT_PLACES[t.label]!, byte: 0, size: 0 }]));
  // What shStudio does not show is where its path says: the test's own places, from npc_quest.rs.
  for (const f of [...layout.others, ...[0, 1, 2, 3, 4, 5].flatMap((r) => rewardOthers(RESULT_COLUMNS, r))]) out.push([f, placeOf(pathOf(f))]);
  return out;
}

test("every text has shStudio's label and says what it is for", () => {
  assert.deepEqual(layout.texts.map((t) => t.label), [
    "Welcome Msg", "Initial Description", "Summary", "Reminder instructions", "Alternate Response", "Completion Msg",
    "Alternate Completion Msg 2", "Alternate Completion Msg 3", "Alternate Completion Msg 4", "Alternate Completion Msg 5", "Alternate Completion Msg 6",
  ]);
  const said = Object.fromEntries(layout.texts.map((t) => [t.label, t.for]));
  assert.equal(said["Initial Description"], "displayed when quest is given, also 'Quest Info' in quest window");
  assert.equal(said.Summary, "'Quest Mission' in quest window");
  assert.equal(said["Reminder instructions"], "displayed by NPC that gave the quest if it is not completed");
  assert.equal(said["Alternate Response"], "displayed when the quest is done or inactive");
  assert.equal(said["Completion Msg"], "displayed when the quest is validated with all requirements fulfilled");
  // Every text of the quest is one of them, or the name in the first line; the field's own label is the same words.
  const texts: Step[][] = [["description"], ...[0, 1, 2, 3].map((i) => ["npc_texts", i]), ...[0, 1, 2, 3, 4, 5].map((r) => ["results", r, "response"])];
  const labelled = new Set(layout.texts.map((t) => keyOf(pathOf(t.field))));
  for (const text of texts) assert.ok(labelled.has(keyOf(text)), `${keyOf(text)} has no label`);
  assert.equal(labelled.size, layout.texts.length);
  for (const t of layout.texts) assert.equal(t.field.label, t.label);
  assert.deepEqual(layout.lines[0]!.parts[0]!.cells.map(pathOf), [["name"]]);
  assert.equal(layout.lines[0]!.label, "Name of quest");
});

test("every reward row shows shStudio's columns and every value of its reward", () => {
  assert.equal(layout.rewards.length, 6);
  for (const [r, row] of layout.rewards.entries()) {
    assert.equal(row.label, String(r + 1));
    assert.deepEqual(row.at, ["results", r]);
    assert.equal(row.parts.length, REWARD_COLUMNS.length);
    assert.deepEqual(row.parts.map((p) => p?.cells.length), [2, 2, 1, 1, 3, 3, 3, 1], `reward ${r + 1}`);
    assert.deepEqual(row.parts.slice(4, 7).map((p) => p?.heads), [0, 1, 2].map(() => ["Type", "TypeID", "Count"]));
    // Each value of the reward: in the row, its text, or its other values; each item of it, with type, id and count.
    const shown = new Set([...row.parts.flatMap((p) => p!.cells.map((f) => keyOf(pathOf(f)))), ...layout.texts.map((t) => keyOf(pathOf(t.field))), ...rewardOthers(RESULT_COLUMNS, r).map((f) => keyOf(pathOf(f)))]);
    for (const c of RESULT_COLUMNS)
      if (c.key === "reward_items") for (let i = 0; i < 3; i++) for (const k of ITEM) assert.ok(shown.has(keyOf(["results", r, "reward_items", i, k])), `reward ${r + 1} item ${i + 1} ${k}`);
      else assert.ok(shown.has(keyOf(["results", r, c.key])), `reward ${r + 1} ${c.key}`);
  }
  // Values shStudio does not show stay, under "Other values"; need_og is a reward of kill points.
  assert.deepEqual(rewardOthers(RESULT_COLUMNS, 2).map((f) => f.label), ["Reward 3, need time", "Reward 3, need hg", "Reward 3, need vg", "Reward 3, kill points"]);
  assert.deepEqual(layout.footer.map((l) => l.label), ["Give default reward", "or"]);
});

test("every reference shows the name of what it points at", () => {
  // The backend labels the last field of a reference (labels.rs `rule.fields.last()`); rules.rs lists these for quests.
  const LABELLED = [
    "start_npc_template_id", "end_npc_template_id", "start_item_type_id", "previous_quest_id", "required_mob_id1", "required_mob_id2",
    ...["start_items", "required_items"].flatMap((l) => [0, 1, 2].map((i) => `${l}.${i}.type_id`)),
    ...[0, 1, 2, 3, 4, 5].flatMap((r) => [`results.${r}.next_quest_id`, ...[0, 1, 2].map((i) => `results.${r}.reward_items.${i}.type_id`)]),
  ];
  const label = (path: Step[]) => (LABELLED.includes(path.join(".")) ? `name of ${path.join(".")}` : undefined);
  const { get } = quest();
  const quests = (id: number) => `quest ${id}`;
  const refers = new Set([...LABELLED, "start_npc_type", "end_npc_type", "start_item_type", "hg", "vg", ...LABELLED.filter((k) => k.endsWith("type_id")).map((k) => k.replace(/type_id$/, "type"))]);
  let named = 0;
  for (const l of allLines())
    for (const p of l.parts) {
      if (!p) continue;
      const keys = p.cells.map((f) => pathOf(f).join("."));
      if (!keys.some((k) => refers.has(k))) continue;
      assert.ok(p.named, `${l.label}: ${keys.join(", ")} shows no name`);
      assert.ok(nameFor(p.named, get, label, quests), `${l.label}: ${keys.join(", ")} finds no name`);
      named++;
    }
  // Given by, Received by, 3 Requires; 3 received items, 3 to farm, 2 mobs; 6 rewards x (3 items, Unlock).
  assert.equal(named, 5 + 8 + 6 * 4);
  // The start item, under "Other values": a field with no choices of its own shows the backend's name of its id.
  const start = layout.others.find((f) => pathOf(f)[0] === "start_item_type_id")!;
  assert.ok(start && !start.options && !start.control && label(pathOf(start)));
  // hg and vg have no label: their quest is found by id, and none below 1.
  const hg = layout.lines.find((l) => l.label === "Requires")!.parts[1]!.named!;
  assert.equal(nameFor(hg, () => "12", label, quests), "quest 12");
  assert.equal(nameFor(hg, () => "0", label, quests), undefined);
  assert.equal(nameFor(hg, () => "-1", label, quests), undefined);
});

test("a typed value goes to its own field and row: every other byte and text of the quest stays", () => {
  const seen = new Set<string>();
  for (const [f, want] of shownWithPlaces()) {
    const q = quest();
    const before = q.snapshot();
    const was = q.get(pathOf(f))!;
    const text = want.size === 0 ? `${was}!` : String((Number(was) + 1) % 256 ** want.size);
    for (const w of writeField(f, q.get, text)) q.put(w.path, w.text);
    const changed = q.snapshot().filter((x, i) => x !== before[i]).map((x) => x.split("=")[0]);
    const expected = want.size === 0 ? [want.area] : Array.from({ length: want.size }, (_, i) => `${want.area}:${want.byte + i}`);
    assert.ok(changed.length > 0 && changed.every((x) => expected.includes(x)), `${f.label}: changed ${changed.join(" ")}, wanted ${expected.join(" ")}`);
    const at = `${want.area}:${want.byte}`;
    assert.ok(!seen.has(at), `${f.label}: a second field writes ${at}`);
    seen.add(at);
  }
  // 23 values in the lines and 2 in the footer, 3 x 3 + 3 x 3 + 2 x 2 + 1 items and mobs, 6 rewards x 16, 11 texts;
  // under "Other values" 4 of the quest and 6 x 4 of the rewards.
  assert.equal(seen.size, 25 + 23 + 6 * 16 + 11 + 4 + 24);
});

test("nothing the quest form showed before is gone", () => {
  const { get } = quest();
  const nowFields = questGroups(head, views).flatMap((g) => g.fields);
  const now = new Set(nowFields.map((f) => keyOf(pathOf(f))));
  // The form before: its groups, and the columns they left out; lists showed every value of every row.
  const old = formOf("Quest", get);
  const before = [...old.flatMap((g) => g.fields), ...otherFields(old, QUEST_COLUMNS)].flatMap((f): Step[][] => {
    const p = pathOf(f);
    if (f.control !== "list") return [p];
    if (p[0] === "npc_texts") return [0, 1, 2, 3].map((i) => [...p, i]);
    if (p[0] === "results") {
      const fields = [...formOf("QuestResult", get).flatMap((g) => g.fields), ...otherFields(formOf("QuestResult", get), RESULT_COLUMNS)];
      return [0, 1, 2, 3, 4, 5].flatMap((r) => fields.flatMap((x): Step[][] => (pathOf(x)[0] === "reward_items" ? [0, 1, 2].flatMap((i) => ITEM.map((k) => ["results", r, "reward_items", i, k])) : [["results", r, ...pathOf(x)]])));
    }
    return [0, 1, 2].flatMap((i) => ITEM.map((k) => [...p, i, k]));
  });
  assert.ok(before.length > 150);
  for (const p of before) assert.ok(now.has(keyOf(p)), `${keyOf(p)} is gone`);
  // Values no line shows stay under "Other values", as before.
  assert.deepEqual(questGroups(head, views).at(-1)!.fields.map((f) => pathOf(f)[0]), [
    "male_allowed", "female_allowed", "start_item_type", "start_item_type_id", "cg", "og", "ig", "party_flags", "minimum_time", "start_time", "keep_time",
  ]);
  assert.deepEqual(ITEM_COLUMNS, ["Received items", "Items to farm", "Mobs to fight"]);
});


const line = (label: string) => [...layout.lines, ...layout.footer].find((l) => l.label === label)!;
const only = (label: string) => line(label).parts[0]!.cells[0]!;

test("the field search finds the rewards' other values", () => {
  for (const q of ["kill points", "need time", "need hg", "need vg"]) assert.ok(found(q, layout, RESULT_COLUMNS).rewards, q);
  assert.equal(found("no such words", layout, RESULT_COLUMNS).rewards, false);
  assert.deepEqual(found("quest info", layout, RESULT_COLUMNS).texts.map((t) => t.label), ["Initial Description"]);
});

test("the counter tooltips say what the journal reads and what the server reads", () => {
  for (const column of ["Mob counter", "Item counter"]) {
    const say = REWARD_SAY[column]!;
    assert.doesNotMatch(say, /reward 1 only/i, column);
    assert.match(say, /server tries rewards 3, 2, then 1/, column);
    assert.match(say, /journal/, column);
  }
});

test("the choice beside Give default reward has a label of its own", () => {
  assert.equal(line("or").label, "or");
  assert.equal(only("or").label, "Reward choice");
});

test("each number of the reward choice says how many rewards the player chooses from", () => {
  const options = new Map(only("or").options);
  assert.equal(options.get(0), "Give all rewards or the one matching above criteria");
  assert.equal(options.get(1), "The player takes reward 1");
  for (const n of [2, 3, 4, 5, 6]) assert.equal(options.get(n), `The player chooses one of rewards 1 to ${n}`);
});

test("the Type of quest hint says every kind finishes at the NPC it is received by", () => {
  assert.equal(line("Type of quest").hint, "What finishes it, at the NPC it is received by; delivering and killing also refuse NPC type 0");
});

test("Repeatable shows its number, and only 1 as Yes", () => {
  const f = only("Repeatable");
  assert.notEqual(f.control, "flag");
  assert.deepEqual(f.options, [[0, "No"], [1, "Yes, repeats"], [2, "The server repeats it; this client keeps it done"]]);
});

test("an item's name goes away when only its type changes, until it is applied or picked", () => {
  const item = layout.items[0]!.parts[0]!;
  const [type, id] = item.cells as [Field, Field];
  const stored = (path: Step[]) => (path.join(".") === "start_items.0.type_id" ? "Old item" : undefined);
  const picked = () => "Picked item";
  const five = () => "5";
  assert.equal(partName(item, five, () => false, stored, () => undefined), "Old item");
  assert.equal(partName(item, five, (f) => f === type, stored, () => undefined), null);
  assert.equal(partName(item, five, (f) => f === id || f === type, picked, () => undefined), "Picked item");
  assert.equal(partName(item, five, (f) => f === id, () => undefined, () => undefined), null);
  // A line's NPC: the backend names it again with the draft in it, so a changed type keeps the name it gives.
  const npc = line("Given by").parts[0]!;
  assert.equal(partName(npc, five, (f) => f === npc.cells[0], () => "New NPC", () => undefined), "New NPC");
});
