import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { QuestLinks, QuestSide, Step } from "../../src/lib/api.ts";
import { keyOf, type Get } from "../../src/features/record/form.ts";
import { NOMINAL, questLayout } from "../../src/features/record/quest.ts";
import { cardsOf, choicesOf, questFlow, runsOf, shownText, type Flow } from "../../src/features/record/questFlow.ts";

const TEXTS = questLayout(NOMINAL).texts;
const side = (more: Partial<QuestSide> = {}): QuestSide => ({ kind: 1, id: 1, npc: { row: 0, number: "1:1", name: "Ann" }, listed: true, others: [], othersFound: 0, items: [], itemsFound: 0, ...more });
const links = (more: Partial<QuestLinks> = {}): QuestLinks => ({
  id: 2, storedId: 2, quests: 4, start: side(), end: side({ id: 2, npc: { row: 1, number: "1:2", name: "Bea" } }),
  requires: [], unlocks: [], requiredBy: [], requiredByFound: 0, unlockedBy: [], unlockedByFound: 0, ...more,
});
/** A quest's values by path; a path not given reads as nothing typed. */
function flowOf(values: [Step[], string | number][], l: QuestLinks = links(), names: [Step[], string][] = []): Flow {
  const held = new Map(values.map(([path, v]) => [keyOf(path), String(v)]));
  const named = new Map(names.map(([path, v]) => [keyOf(path), v]));
  const get: Get = (path) => held.get(keyOf(path));
  return questFlow({ get, name: (path) => named.get(keyOf(path)), links: l, counts: NOMINAL, texts: TEXTS });
}
const stage = (f: Flow, key: string) => f.stages.find((s) => s.key === key)!;
const words = (f: Flow) => f.faults.map((x) => `${x.level}: ${x.text}`);

test("a text is shown up to its first <, and a completion text names its choices", () => {
  assert.deepEqual(shownText("Bring me ten pelts.<end> never read"), { shown: "Bring me ten pelts.", rest: "<end> never read" });
  assert.deepEqual(shownText("No mark at all"), { shown: "No mark at all", rest: "" });
  assert.deepEqual(choicesOf("Well done. <Sword> <Shield of dawn> < > <>"), ["Sword", "Shield of dawn"]);
  assert.deepEqual(choicesOf("Nothing to choose"), []);
});

test("colour codes are not drawn: the stretch inside one is told apart, and a code left open ends the text", () => {
  assert.deepEqual(runsOf("Hunt {c1}Small Thief Monkeys{/c} now."), [{ text: "Hunt ", code: null }, { text: "Small Thief Monkeys", code: "1" }, { text: " now.", code: null }]);
  assert.deepEqual(runsOf("Plain"), [{ text: "Plain", code: null }]);
  assert.deepEqual(runsOf("{c5}All of it"), [{ text: "All of it", code: "5" }]);
  assert.deepEqual(runsOf("Seen {x}still seen {c2 never"), [{ text: "Seen ", code: null }, { text: "still seen ", code: null }]);
  assert.deepEqual(runsOf(""), []);
  // A line ends with a carriage return, with or without a line feed: one break each.
  assert.deepEqual(runsOf("One\r\rTwo\r\nThree\nFour"), [{ text: "One\n\nTwo\nThree\nFour", code: null }]);
});

test("a sound quest reads in five stages, with each text where the game shows it", () => {
  const f = flowOf([
    [["npc_texts", 0], "Wolves took my sheep.<x>hidden"], [["npc_texts", 2], "Still here?"], [["description"], "Kill ten wolves."],
    [["results", 0, "response"], "My thanks."], [["results", 0, "gold"], 500], [["results", 0, "experience"], 1200],
    [["results", 0, "reward_items", 0, "type"], 5], [["results", 0, "reward_items", 0, "type_id"], 7], [["results", 0, "reward_items", 0, "count"], 2],
    [["required_mob_id1"], 31], [["required_mob_count1"], 10], [["end_type"], 2], [["start_type"], 1],
  ], links(), [[["results", 0, "reward_items", 0, "type_id"], "Wolf pelt"], [["required_mob_id1"], "Grey wolf"]]);
  assert.deepEqual(f.stages.map((s) => s.key), ["before", "offer", "running", "end", "after"]);
  assert.deepEqual(words(f), []);
  const offer = stage(f, "offer");
  assert.equal(offer.at, "Ann (1:1)");
  assert.deepEqual(offer.talks.map((t) => [t.label, t.shown, t.cut]), [["Initial Description", "Wolves took my sheep.", 9]]);
  assert.ok(offer.says[0]!.text.includes("Standard quest given by an NPC"));
  const running = stage(f, "running");
  assert.deepEqual(running.says.map((s) => s.text), ["Type of quest: PvE: kill mobs.", "Asked for: 10 × Grey wolf."]);
  assert.deepEqual(running.talks.map((t) => [t.label, t.shown]), [["Reminder instructions", "Still here?"], ["Summary", "Kill ten wolves."]]);
  assert.ok(running.talks[0]!.when.includes("Ann (1:1)") && running.talks[1]!.when.includes("Bea (1:2)"));
  const end = stage(f, "end");
  assert.equal(end.at, "Bea (1:2)");
  // Only the reward that gives something is drawn.
  assert.deepEqual(end.branches!.map((b) => [b.reward, b.gives, b.talk]), [[0, ["500 gold", "1200 XP", "2 × Wolf pelt"], null]]);
  assert.equal(end.talks[0]!.shown, "My thanks.");
  assert.deepEqual(stage(f, "after").says.map((s) => s.text), ["No reward opens a quest, and no quest requires this one."]);
});

test("an NPC that is not there or does not list the quest is said, with the way to mend it", () => {
  const f = flowOf([], links({
    start: side({ kind: 1, id: 9, npc: null, listed: false }),
    end: side({ id: 4, npc: { row: 3, number: "1:4", name: "Dora" }, listed: false, others: [{ row: 2, number: "1:3", name: "Cleo" }], othersFound: 3 }),
  }));
  assert.deepEqual(words(f), [
    "error: It names NPC 1:9, and no NPC has that number.",
    "error: Dora (1:4) does not hold quest 2 in the list of quests it ends: it will not take it. Add 2 to that list.",
    "warn: In the end list of Cleo (1:3) and 2 more, though the quest names Dora (1:4): it can be handed in there.",
  ]);
  assert.equal(stage(f, "offer").at, null);
});

test("a quest started with an item is not told to have an NPC, and its items are named", () => {
  const item = side({ kind: 0, id: 0, npc: null, listed: false, items: [5 * 256 + 7], itemsFound: 1 });
  const f = flowOf([[["start_type"], 3]], links({ start: item }));
  assert.deepEqual(stage(f, "offer").faults, []);
  assert.deepEqual(stage(f, "offer").says.map((s) => s.text), ["Obtained: Using the start item.", "In the start list of item 5:7."]);
  // Given by an NPC, the empty number is said and is no fault: official files leave it empty on quests a reward opens.
  const byNpc = flowOf([[["start_type"], 0], [["name"], "Chained"]], links({ start: { ...item, items: [], itemsFound: 0 }, end: side({ kind: 0, id: 0, npc: null, listed: false }) }));
  assert.deepEqual(words(byNpc), []);
  assert.ok(stage(byNpc, "offer").says.some((s) => s.text === "It names no NPC that gives it (type and id 0)."));
  assert.equal(stage(byNpc, "end").says[0]!.text, "It names no NPC that receives it (type and id 0).");
});

test("quests before and after are named, and a number that names none is broken", () => {
  const one = { id: 1, row: 0, name: "First steps" };
  const f = flowOf([[["results", 1, "gold"], 5]], links({
    requires: [{ slot: 0, quest: one }, { slot: 2, quest: { id: 40, row: null, name: null } }, { slot: 1, quest: { id: 2, row: 1, name: "Itself" } }],
    unlocks: [{ reward: 0, quest: { id: 3, row: 2, name: "Next" } }, { reward: 1, quest: { id: 77, row: null, name: null } }],
    requiredBy: [{ id: 3, row: 2, name: "Next" }], requiredByFound: 30, unlockedBy: [one], unlockedByFound: 1, storedId: 9,
  }));
  assert.deepEqual(words(f), [
    "warn: It stores id 9, and the client finds a quest by its place: this one is quest 2. Lists and other quests name it as 2.",
    "warn: Requires, quest 3 names quest 40, and the table has 4 quests: that one can never be done.",
    "warn: Requires, quest 2 names this quest itself: that one can never be done first.",
    "error: Reward 2 opens quest 77, and the table has 4 quests: none has that number.",
  ]);
  const before = stage(f, "before");
  assert.deepEqual(before.says.map((s) => [s.text, s.quests?.map((q) => q.id)]), [["One of these done is enough:", [1, 40, 2]], ["A reward of this quest opens it:", [1]]]);
  // What it opens: only quests that are there; who requires it, with how many more there are.
  assert.deepEqual(stage(f, "after").says.map((s) => [s.text, s.quests?.map((q) => q.id), s.more]), [["Its rewards open:", [3], undefined], ["Required by:", [3], 29]]);
  assert.deepEqual(stage(f, "end").branches!.map((b) => [b.reward, b.opens?.id]), [[0, 3], [1, 77]]);
});

test("a reward the player chooses is checked against the choices the text names", () => {
  const values: [Step[], string | number][] = [
    [["result_user_select"], 3], [["results", 0, "response"], "Choose well. <Gold> <Blade>"],
    [["results", 0, "gold"], 100], [["results", 1, "gold"], 0], [["results", 3, "experience"], 50], [["results", 2, "gold"], 7],
  ];
  const f = flowOf(values);
  const end = stage(f, "end");
  assert.ok(end.says.some((s) => s.text === "The choices its text names: Gold, Blade."));
  assert.equal(end.talks[0]!.shown, "Choose well. ");
  assert.deepEqual(words(f), [
    "warn: The player chooses among 3 rewards, and the Completion Msg names 2 choices (each <name> is one).",
    "warn: The player can choose reward 2, and it gives nothing.",
    "warn: Reward 4 gives something, and the player chooses among rewards 1 to 3 only.",
  ]);
  assert.deepEqual(end.branches!.map((b) => [b.reward, b.talk?.label ?? null]), [[0, null], [1, "Alternate Completion Msg 2"], [2, "Alternate Completion Msg 3"], [3, "Alternate Completion Msg 4"]]);
  // With no choice to make, rewards are not held against a count.
  assert.deepEqual(words(flowOf(values.map(([p, v]): [Step[], string | number] => (p[0] === "result_user_select" ? [p, 0] : [p, v])))), []);
});

test("a layout without a text says so and offers no box to edit", () => {
  const held = new Map<string, string>();
  const f = questFlow({ get: (path) => held.get(keyOf(path)), name: () => undefined, links: links(), counts: { ...NOMINAL, npc_texts: 0 }, texts: questLayout({ ...NOMINAL, npc_texts: 0 }).texts });
  assert.deepEqual(stage(f, "offer").talks.map((t) => t.label), [null]);
  assert.deepEqual(stage(f, "running").talks.map((t) => t.label), [null, "Summary"]);
});

test("the flow reads the draft and types nowhere: its texts are edited in their own boxes", () => {
  const view = readFileSync("src/features/record/QuestFlowView.tsx", "utf8");
  assert.ok(!/form\.(type|fill|settle|reset|same)\(/.test(view), "nothing in the flow writes to the draft");
  assert.ok(view.includes("api.tableQuestLinks(form.tableId, form.row)"), "the links are the table's own, by the row");
  assert.ok(view.includes("}, [form.tableId, form.row, form.head]);"), "and read again when the row is");
  assert.ok(view.includes("links?.row === form.row && unread.length === 0"), "links of another row are not drawn on this one, and nothing is said of lists not read yet");
  assert.ok(view.includes('path.at(-1) === "type_id" && form.get(type) !== form.stored(type) ? undefined : form.nameOf(path)'), "an item whose type is changed is not given the stored item's name");
  assert.ok(/<h3[^>]*>\s*<button type="button" aria-expanded=\{open\}/.test(view), "the fold button is inside the heading");
  assert.ok(view.includes("form.get(path) !== form.stored(path)"), "a changed number not applied yet is said");
  const form = readFileSync("src/features/record/QuestForm.tsx", "utf8");
  assert.ok(form.includes("<div data-text={t.label} tabIndex={-1}"), "Edit finds a text's own box by its name, and a text without a box can be focused itself");
  assert.ok(form.includes('form.query === "" && <QuestFlow key="flow" form={form} texts={layout.texts} />'), "the flow is drawn from the form's own texts, and steps aside for a search");
  const editor = readFileSync("src/features/record/RecordEditor.tsx", "utf8");
  assert.ok(editor.includes("showRow: (row) => void show(row),"), "opening another quest asks about changes not applied, as Next does");
  assert.ok(editor.includes('g.name === QUEST && form?.query === "" ? [g.name, FLOW] : [g.name]'), "Jump to group reaches the flow while it is drawn");
});

test("a quest that requires a number past the table is switched off, not broken", () => {
  // As 112 quests of an official Episode 6 file are: quest 9999 is required, and no NPC lists them.
  const f = flowOf([[["name"], "Winter event"]], links({
    quests: 3051, requires: [{ slot: 0, quest: { id: 9999, row: null, name: null } }],
    start: side({ listed: false }), end: side({ id: 2, npc: { row: 1, number: "1:2", name: "Bea" }, listed: false }),
  }));
  assert.deepEqual(f.state, { kind: "off", text: "Switched off: it requires quest 9999, and the table has 3051 quests, so nobody can take it. Set Requires to 0 or to a quest that is there to switch it on." });
  // The lists that do not hold it break nothing yet: they are what is to do when it is switched on.
  assert.deepEqual(words(f), [
    "warn: Ann (1:1) does not hold quest 2 in the list of quests it starts: it will not offer it. Add 2 to that list.",
    "warn: Bea (1:2) does not hold quest 2 in the list of quests it ends: it will not take it. Add 2 to that list.",
  ]);
  assert.equal(f.stages.length, 5);
  // A quest that requires only itself can never be taken either, and that is broken.
  const self = flowOf([[["name"], "Loop"]], links({ requires: [{ slot: 0, quest: { id: 2, row: 1, name: "Loop" } }] }));
  const never = ["warn: Requires, quest 1 names this quest itself: that one can never be done first.", "error: None of the quests it requires can be done before it: nobody can take it."];
  assert.deepEqual([self.state, words(self)], [null, never]);
  // So is one that requires itself or a number past the table: it is not switched off the official way.
  const mixed = flowOf([[["name"], "Loop"]], links({ requires: [{ slot: 0, quest: { id: 2, row: 1, name: "Loop" } }, { slot: 1, quest: { id: 9999, row: null, name: null } }] }));
  assert.deepEqual([mixed.state, words(mixed).at(-1)], [null, never[1]]);
});

test("a quest named twice is listed once, and a list of another NPC is said whoever the quest names", () => {
  const next = { id: 3, row: 2, name: "Next" };
  const f = flowOf([[["name"], "Twice"], [["results", 1, "gold"], 1]], links({
    requires: [{ slot: 0, quest: { id: 1, row: 0, name: "First" } }, { slot: 1, quest: { id: 1, row: 0, name: "First" } }],
    unlocks: [{ reward: 0, quest: next }, { reward: 1, quest: next }],
    start: side({ kind: 0, id: 0, npc: null, listed: false, others: [{ row: 2, number: "1:3", name: "Cleo" }], othersFound: 1 }),
  }));
  assert.deepEqual(stage(f, "before").says[0]!.quests!.map((q) => q.id), [1]);
  assert.deepEqual(stage(f, "after").says[0]!.quests!.map((q) => q.id), [3]);
  // Each reward still says what it opens.
  assert.deepEqual(stage(f, "end").branches!.map((b) => b.opens?.id), [3, 3]);
  assert.deepEqual(words(f), ["warn: In the start list of Cleo (1:3), though the quest names no NPC: it is offered there."]);
});

test("a row with nothing in it is an empty row, with no stage and no fault", () => {
  const none = side({ kind: 0, id: 0, npc: null, listed: false });
  const f = flowOf([], links({ id: 170, storedId: 0, start: none, end: none }));
  assert.deepEqual(f, { state: { kind: "empty", text: "Row 170 holds no quest: no name, no NPC, and nothing names it. A quest typed here is quest 170." }, stages: [], faults: [], asked: [], kind: "" });
  // A quest that requires it, or a reward that opens it, names it: that link is drawn, not hidden.
  const opened = flowOf([], links({ start: none, end: none, unlockedBy: [{ id: 1, row: 0, name: "First" }], unlockedByFound: 1 }));
  assert.deepEqual([opened.state, opened.stages.length], [null, 5]);
  assert.equal(flowOf([], links({ start: none, end: none, requiredBy: [{ id: 1, row: 0, name: "First" }], requiredByFound: 1 })).state, null);
  // A name, or a list that holds it, makes it a quest again.
  assert.equal(flowOf([[["name"], "x"]], links({ start: none, end: none })).state, null);
  assert.equal(flowOf([], links({ start: { ...none, othersFound: 1, others: [{ row: 0, number: "1:1", name: "Ann" }] }, end: none })).state, null);
});

test("the three steps a player takes stand over the stages: where it is accepted, what is asked, where it is handed in", () => {
  const f = flowOf([
    [["results", 0, "gold"], 500], [["results", 0, "experience"], 1200],
    [["required_mob_id1"], 31], [["required_mob_count1"], 10], [["end_type"], 2], [["start_type"], 1],
  ], links(), [[["required_mob_id1"], "Grey wolf"]]);
  const cards = cardsOf(f);
  assert.deepEqual(cards.map((c) => [c.stage, c.step]), [["offer", "01 · Accept"], ["running", "02 · Objective"], ["end", "03 · Return"]]);
  assert.equal(cards[0]!.title, stage(f, "offer").at ?? "No NPC gives it");
  assert.equal(cards[1]!.title, "10 × Grey wolf");
  assert.equal(cards[1]!.note, f.kind);
  assert.equal(cards[2]!.note, "500 gold, 1200 XP");
  assert.deepEqual(f.asked, ["10 × Grey wolf"]);
  // Nothing asked, nothing given, no NPC: each card says so.
  const bare = cardsOf(flowOf([[["name"], "A walk"]], links({ start: { ...links().start, npc: null }, end: { ...links().end, npc: null } })));
  assert.deepEqual(bare.map((c) => c.title), ["No NPC gives it", "Nothing but going there", "No NPC receives it"]);
  assert.equal(bare[2]!.note, "The first reward gives nothing");
  // A card counts the faults of its own stage, the rewards' among the last one's.
  for (const c of cards) {
    const s = stage(f, c.stage);
    assert.equal(c.faults, s.faults.length + (s.branches ?? []).reduce((n, b) => n + b.faults.length, 0));
  }
  assert.deepEqual(cardsOf({ state: { kind: "empty", text: "" }, stages: [], faults: [], asked: [], kind: "" }), [], "a row that holds no quest has no steps");
  const view = readFileSync("src/features/record/QuestFlowView.tsx", "utf8");
  assert.match(view, /<Cards flow=\{flow\} \/>\n\s+<ol className="flex flex-col" aria-label="The quest's stages">/);
  assert.match(view, /<li data-stage=\{stage\.key\} tabIndex=\{-1\}/, "a card has a stage to go to");
});
