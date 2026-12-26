// A quest as it is played, stage by stage: who can take it, where it is offered, what is said while it runs, where it
// is handed in, and what each reward gives and opens. Every text is the form's own field read through the draft, cut
// as the game cuts it (quest.ts TEXTS_SAY); every link is what the table holds now (api `tableQuestLinks`), and a link
// that does not meet is a fault with the way to mend it. Pure: no React, nothing here writes.

import type { QuestLinks, QuestNpc, QuestRef, QuestSide, Step } from "../../lib/api";
import type { Get } from "./form.ts";
import { KINDS, PICKS, STARTS, type Counts, type Text } from "./quest.ts";

export interface Fault {
  level: "error" | "warn";
  text: string;
}
/** A fact, with the quests it names, each once; `more`: how many others there are that are not named. */
export interface Said {
  text: string;
  quests?: QuestRef[];
  more?: number;
}
/** A text of the quest where the game shows it: `label` names the form's field (null: this layout has none), `shown`
 *  is what the player reads, `cut` how many characters after the first < are left out. */
export interface Talk {
  when: string;
  label: string | null;
  shown: string;
  cut: number;
}
export interface Branch {
  reward: number;
  /** What it gives, in words; empty: it gives nothing. */
  gives: string[];
  opens: QuestRef | null;
  /** Its own text; null for reward 1, whose text is the completion text above. */
  talk: Talk | null;
  faults: Fault[];
}
export interface Stage {
  key: "before" | "offer" | "running" | "end" | "after";
  title: string;
  /** The NPC it happens at. */
  at: string | null;
  says: Said[];
  talks: Talk[];
  faults: Fault[];
  branches?: Branch[];
}
export interface Flow {
  /** What the whole row is, when it is no quest a player can take: an empty row (no stages are drawn), or a quest
   *  switched off by a requirement that names no quest. */
  state: { kind: "empty" | "off"; text: string } | null;
  stages: Stage[];
  /** Every fault of every stage and branch. */
  faults: Fault[];
  /** What the player is asked for while it runs: each item, mob and kill count. */
  asked: string[];
  /** The kind of quest, as its Type of quest names it. */
  kind: string;
}

/** One of the three steps a player takes, as the cards over the stages draw them (Direction D v31's quest flow): where
 *  it is accepted, what is asked, where it is handed in. `stage` is the stage it stands for and leads to. */
export interface Card {
  stage: Stage["key"];
  step: string;
  title: string;
  /** Under the title: how it is obtained, the kind of quest, what the first reward gives. */
  note: string;
  faults: number;
  broken: boolean;
}

/** The cards of a flow; none for a row that holds no quest. */
export function cardsOf(flow: Flow): Card[] {
  if (flow.state?.kind === "empty") return [];
  const of = (key: Stage["key"]) => flow.stages.find((s) => s.key === key)!;
  const card = (stage: Stage, step: string, title: string, note: string): Card => {
    const faults = [...stage.faults, ...(stage.branches ?? []).flatMap((b) => b.faults)];
    return { stage: stage.key, step, title, note, faults: faults.length, broken: faults.some((f) => f.level === "error") };
  };
  const offer = of("offer"), end = of("end");
  const first = end.branches?.[0]?.gives ?? [];
  return [
    card(offer, "01 · Accept", offer.at ?? "No NPC gives it", offer.says[0]?.text.replace(/^Obtained: /, "").replace(/\.$/, "") ?? ""),
    card(of("running"), "02 · Objective", flow.asked.length > 0 ? flow.asked.join(", ") : "Nothing but going there", flow.kind),
    card(end, "03 · Return", end.at ?? "No NPC receives it", first.length > 0 ? first.join(", ") : "The first reward gives nothing"),
  ];
}

/** `start_type` 0 to 2: an NPC gives it. */
const BY_NPC = 2;
const error = (text: string): Fault => ({ level: "error", text });
const warn = (text: string): Fault => ({ level: "warn", text });

/** What the game shows of a text, and what it leaves out: a quest dialog's text ends at its first <. */
export function shownText(raw: string): { shown: string; rest: string } {
  const at = raw.indexOf("<");
  return at < 0 ? { shown: raw, rest: "" } : { shown: raw.slice(0, at), rest: raw.slice(at) };
}
/** A stretch of a text as it is drawn: `code` is the number of the colour code it stands in ({c1}…{/c}), null outside
 *  one. A code in braces is not drawn, and one left open ends the text (tooltip.ts `shownText`). The files end a line
 *  with a carriage return, alone or before a line feed: each is one line break here. */
export function runsOf(stored: string): { text: string; code: string | null }[] {
  const text = stored.replace(/\r\n?/g, "\n");
  const out: { text: string; code: string | null }[] = [];
  let code: string | null = null;
  let at = 0;
  const add = (part: string) => part !== "" && out.push({ text: part, code });
  for (const m of text.matchAll(/\{([^}]*)\}/g)) {
    add(text.slice(at, m.index));
    at = m.index + m[0].length;
    const colour = /^c(\d+)$/i.exec(m[1]!);
    if (colour) code = colour[1]!;
    else if (/^\/c$/i.test(m[1]!)) code = null;
  }
  const rest = text.slice(at);
  const open = rest.indexOf("{");
  add(open < 0 ? rest : rest.slice(0, open));
  return out;
}
/** The choices a completion text names: each <name> in it. */
export const choicesOf = (raw: string): string[] => [...raw.matchAll(/<([^<>]+)>/g)].map((m) => m[1]!.trim()).filter((c) => c !== "");

export const npcWords = (n: QuestNpc): string => `${n.name || "An NPC without a name"} (${n.number})`;
export const questWords = (q: QuestRef): string => (q.row === null ? `quest ${q.id}` : `quest ${q.id}${q.name ? ` ${q.name}` : ""}`);
/** An item's key as the item table writes it. */
const itemWords = (key: number): string => `${key >> 8}:${key & 255}`;
const more = (shown: number, found: number): string => (found > shown ? ` and ${found - shown} more` : "");
/** Each quest once: two rewards may open one quest, and two places of Requires name one. */
const once = (quests: QuestRef[]): QuestRef[] => quests.filter((q, i) => quests.findIndex((x) => x.id === q.id) === i);

const isNamed = (side: QuestSide): boolean => side.kind !== 0 || side.id !== 0;

/** What is wrong at one end of the quest. `off`: nobody can take the quest as it is, so a list that does not hold it
 *  breaks nothing yet. */
function sideFaults(side: QuestSide, role: "start" | "end", id: number, off: boolean): Fault[] {
  const [does, list] = role === "start" ? ["offer", "starts"] : ["take", "ends"];
  const out: Fault[] = [];
  const broken = off ? warn : error;
  if (isNamed(side) && !side.npc) out.push(broken(`It names NPC ${side.kind}:${side.id}, and no NPC has that number.`));
  if (side.npc && !side.listed) out.push(broken(`${npcWords(side.npc)} does not hold quest ${id} in the list of quests it ${list}: it will not ${does} it. Add ${id} to that list.`));
  if (side.others.length > 0) {
    const who = side.others.map(npcWords).join(", ") + more(side.others.length, side.othersFound);
    const names = side.npc ? npcWords(side.npc) : isNamed(side) ? `NPC ${side.kind}:${side.id}` : "no NPC";
    out.push(warn(`In the ${role} list of ${who}, though the quest names ${names}: ${role === "start" ? "it is offered there" : "it can be handed in there"}.`));
  }
  return out;
}

export interface FlowInput {
  get: Get;
  /** The name of the item or mob a value points at. */
  name: (path: Step[]) => string | undefined;
  links: QuestLinks;
  counts: Counts;
  texts: readonly Text[];
}

export function questFlow({ get, name, links, counts, texts }: FlowInput): Flow {
  const n = (path: Step[]): number => Number(get(path) ?? 0) || 0;
  const optionOf = (options: readonly (readonly [number, string])[], value: number) => options.find(([v]) => v === value)?.[1] ?? String(value);
  const talk = (label: string, when: string): Talk => {
    const text = texts.find((t) => t.label === label);
    const { shown, rest } = shownText(text ? (get(text.field.at[0] as Step[]) ?? "") : "");
    return { when, label: text ? label : null, shown, cut: rest.length };
  };
  const id = links.id;
  // A row of the table with nothing in it: official files keep hundreds between their quests.
  const listed = links.start.othersFound + links.start.itemsFound + links.end.othersFound + links.end.itemsFound;
  const namedBy = listed + links.requiredByFound + links.unlockedByFound;
  if ((get(["name"]) ?? "").trim() === "" && !isNamed(links.start) && !isNamed(links.end) && links.requires.length === 0 && links.unlocks.length === 0 && namedBy === 0)
    return { state: { kind: "empty", text: `Row ${id} holds no quest: no name, no NPC, and nothing names it. A quest typed here is quest ${id}.` }, stages: [], faults: [], asked: [], kind: "" };
  // Every quest it requires is a number past the table: official files switch a quest off this way (9999).
  const absent = links.requires.filter((r) => r.quest.row === null);
  const off = links.requires.length > 0 && absent.length === links.requires.length;
  const state: Flow["state"] = off
    ? { kind: "off", text: `Switched off: it requires quest ${absent.map((r) => r.quest.id).join(" or ")}, and the table has ${links.quests} quests, so nobody can take it. Set Requires to 0 or to a quest that is there to switch it on.` }
    : null;
  const giver = links.start.npc ? npcWords(links.start.npc) : null;
  const taker = links.end.npc ? npcWords(links.end.npc) : null;
  const startType = n(["start_type"]);
  const byNpc = startType <= BY_NPC;

  // ---- who can take it ---------------------------------------------------------------------------------------------
  const before: Stage = { key: "before", title: "Who can take it", at: null, says: [], talks: [], faults: [] };
  if (links.storedId !== id) before.faults.push(warn(`It stores id ${links.storedId}, and the client finds a quest by its place: this one is quest ${id}. Lists and other quests name it as ${id}.`));
  const required = once(links.requires.map((r) => r.quest));
  before.says.push(required.length === 0 ? { text: "No earlier quest is required." } : { text: required.length === 1 ? "Required first:" : "One of these done is enough:", quests: required });
  // One of them done is enough: a number that names none, or this quest itself, only never counts.
  for (const r of links.requires) {
    if (r.quest.id === id) before.faults.push(warn(`Requires, quest ${r.slot + 1} names this quest itself: that one can never be done first.`));
    else if (r.quest.row === null && !off) before.faults.push(warn(`Requires, quest ${r.slot + 1} names quest ${r.quest.id}, and the table has ${links.quests} quests: that one can never be done.`));
  }
  // Unless none is left that can be done.
  if (links.requires.length > 0 && !off && !links.requires.some((r) => r.quest.row !== null && r.quest.id !== id))
    before.faults.push(error("None of the quests it requires can be done before it: nobody can take it."));
  if (links.unlockedBy.length > 0) before.says.push({ text: `A reward of ${links.unlockedBy.length === 1 ? "this quest" : "these quests"} opens it:`, quests: links.unlockedBy, more: links.unlockedByFound - links.unlockedBy.length });

  // ---- where it is offered -----------------------------------------------------------------------------------------
  const offer: Stage = {
    key: "offer", title: "It is offered", at: giver,
    says: [{ text: `Obtained: ${optionOf(STARTS, startType)}.` }],
    talks: [talk("Initial Description", "The window where the player accepts it; also 'Quest Info' in the journal")],
    faults: sideFaults(links.start, "start", id, off),
  };
  // Official files leave the giver empty on quests that a reward of another quest opens.
  if (!isNamed(links.start) && byNpc) offer.says.push({ text: "It names no NPC that gives it (type and id 0)." });
  if (links.start.items.length > 0) offer.says.push({ text: `In the start list of item ${links.start.items.map(itemWords).join(", ")}${more(links.start.items.length, links.start.itemsFound)}.` });

  // ---- while it runs -----------------------------------------------------------------------------------------------
  const asked: string[] = [];
  for (let i = 0; i < counts.required_items; i++) {
    const at = ["required_items", i];
    if (n([...at, "count"]) > 0 || n([...at, "type_id"]) > 0) asked.push(`${n([...at, "count"])} × ${name([...at, "type_id"]) ?? `item ${n([...at, "type"])}:${n([...at, "type_id"])}`}`);
  }
  for (const k of [1, 2]) if (n([`required_mob_id${k}`]) > 0) asked.push(`${n([`required_mob_count${k}`])} × ${name([`required_mob_id${k}`]) ?? `mob ${n([`required_mob_id${k}`])}`}`);
  if (n(["pvp_kills"]) > 0) asked.push(`${n(["pvp_kills"])} PvP kills`);
  const running: Stage = {
    key: "running", title: "While it runs", at: null,
    says: [{ text: `Type of quest: ${optionOf(KINDS, n(["end_type"]))}.` }, { text: asked.length > 0 ? `Asked for: ${asked.join(", ")}.` : "Nothing is asked for but going there." }],
    talks: [
      talk("Reminder instructions", giver ? `Back at ${giver}, while it is not done` : "At the NPC that gave it, while it is not done (the quest names none)"),
      talk("Summary", `${taker ? `At ${taker}` : "At the NPC it is received by (the quest names none)"}, while the requirements are not met; also 'Quest Mission' in the journal`),
    ],
    faults: [],
  };

  // ---- where it is handed in, and what each reward gives -----------------------------------------------------------
  const pick = n(["result_user_select"]);
  const completion = texts.find((t) => t.label === "Completion Msg");
  const choices = choicesOf(completion ? (get(completion.field.at[0] as Step[]) ?? "") : "");
  const end: Stage = {
    key: "end", title: "It is handed in", at: taker,
    says: [{ text: `Give default reward: ${n(["result_type"]) === 0 ? "No" : "Yes"}. Reward choice: ${optionOf(PICKS, pick)}.` }],
    talks: [talk("Completion Msg", "When every requirement is met")],
    faults: sideFaults(links.end, "end", id, off),
    branches: [],
  };
  if (!isNamed(links.end)) end.says.unshift({ text: "It names no NPC that receives it (type and id 0)." });
  if (pick >= 2) {
    end.says.push({ text: choices.length > 0 ? `The choices its text names: ${choices.join(", ")}.` : "Its text names no choice: each <name> in the Completion Msg names one." });
    if (choices.length !== pick) end.faults.push(warn(`The player chooses among ${pick} rewards, and the Completion Msg names ${choices.length} ${choices.length === 1 ? "choice" : "choices"} (each <name> is one).`));
  }
  for (let r = 0; r < counts.results; r++) {
    const at = ["results", r];
    const gives: string[] = [];
    if (n([...at, "gold"]) > 0) gives.push(`${n([...at, "gold"])} gold`);
    if (n([...at, "experience"]) > 0) gives.push(`${n([...at, "experience"])} XP`);
    for (let i = 0; i < 3; i++) {
      const item = [...at, "reward_items", i];
      if (n([...item, "type_id"]) > 0 || n([...item, "count"]) > 0) gives.push(`${n([...item, "count"])} × ${name([...item, "type_id"]) ?? `item ${n([...item, "type"])}:${n([...item, "type_id"])}`}`);
    }
    const opens = links.unlocks.find((u) => u.reward === r)?.quest ?? null;
    const said = r === 0 ? null : talk(`Alternate Completion Msg ${r + 1}`, `Shown instead of the completion text when the server gives reward ${r + 1}`);
    const faults: Fault[] = [];
    if (opens && opens.row === null) faults.push(error(`Reward ${r + 1} opens quest ${opens.id}, and the table has ${links.quests} quests: none has that number.`));
    const holds = gives.length > 0 || opens !== null;
    if (pick >= 2 && r < pick && !holds) faults.push(warn(`The player can choose reward ${r + 1}, and it gives nothing.`));
    if (pick >= 2 && r >= pick && holds) faults.push(warn(`Reward ${r + 1} gives something, and the player chooses among rewards 1 to ${pick} only.`));
    // An empty reward is drawn only where the player could get it.
    if (holds || r === 0 || (pick >= 2 && r < pick) || (said !== null && said.shown.trim() !== "") || faults.length > 0) end.branches!.push({ reward: r, gives, opens, talk: said, faults });
  }

  // ---- what comes after --------------------------------------------------------------------------------------------
  const after: Stage = { key: "after", title: "What comes after", at: null, says: [], talks: [], faults: [] };
  const opened = once(links.unlocks.filter((u) => u.quest.row !== null).map((u) => u.quest));
  if (opened.length > 0) after.says.push({ text: "Its rewards open:", quests: opened });
  if (links.requiredBy.length > 0) after.says.push({ text: "Required by:", quests: links.requiredBy, more: links.requiredByFound - links.requiredBy.length });
  if (after.says.length === 0) after.says.push({ text: "No reward opens a quest, and no quest requires this one." });

  const stages = [before, offer, running, end, after];
  return { state, stages, faults: stages.flatMap((s) => [...s.faults, ...(s.branches ?? []).flatMap((b) => b.faults)]), asked, kind: optionOf(KINDS, n(["end_type"])) };
}
