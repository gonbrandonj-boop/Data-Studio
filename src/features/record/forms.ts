// The forms of every table but the items', by the row's schema type (`GridView.typeName`). Names and meanings need a
// proof in official files (addresses below: ps_game_original.exe of 2011, EP4 to EP6, ps0032) or say "(unconfirmed)".
// A number without a known name stays a number. Columns no form names are shown after it, under "Other values", each
// with what is known of it (smallForms.ts `NOTES`). Pure: no React.

import { itemIdOf } from "../../lib/format.ts";
import { MONSTER_COPIES, skillCopies } from "./clientCopies.ts";
import { monsterGroups, rateHint } from "./monsterGroups.ts";
import type { Field, Get, Group, Option } from "./form.ts";
import { CLASSES, CONDITIONS, FACTIONS, itemForm, itemKind, itemType, MODES, WEAPONS } from "./item.ts";
import { forms8, sigilEffectWords } from "./forms8.ts";
import { guildForms, guildServiceWords } from "./guildHouse.ts";
import { smallForms } from "./smallForms.ts";

const f = (label: string, key: string, more?: Partial<Field>): Field => ({ label, at: [[key]], ...more });
const names = (list: string[], from = 0): Option[] => list.map((n, i) => [i + from, n]);
const list = (label: string, key: string, hint?: string): Field => f(label, key, { control: "list", ...(hint && { hint }) });
const flags = (key: string, set: string, labels: string[]): Field[] => labels.map((label, i) => ({ label, at: [[key, i]], control: "flag", set }));
const hinted = (hint: string, fields: Field[]): Field[] => fields.map((x) => ({ ...x, hint }));
const SERVER = "Used by the server from its own table; the game does not read it";

const ELEMENTS = names(["None", "Fire", "Water", "Earth", "Wind"]);
/** ps0032 0x522CC0; EP4 0x430AA6 has 0 to 6. Above 100 the size is n - 100 percent. */
const SIZES = names(["60%", "100%", "130%", "160%", "200%", "500%", "40%", "250%", "300%", "350%", "400%", "450%"]);
const ATTACKS = names(["Attack 1", "Attack 1", "Attack 2", "Attack 3"]);

/** Episode 8's colour of a monster. The client of 2026: 0x14004F2D0 reads `colortype`, `colorhue`, `colorsaturation` and
 *  `colorlight` of DBMonsterData (the record's +46, +48, +50, +51), and 0x1401AC060, setting a monster up, gives one
 *  whose colortype is not 0 that number as its dye mode and hue << 16 | saturation << 8 | light as the dye's value. */
const DYE = "Episode 8 only: the dye the game draws the monster with when Color mode is not 0";
const monster = (): Group[] => [
  { name: "Monster", fields: [f("Name", "display_name"), f("Level", "level"), f("Element", "element", { options: [...ELEMENTS, [5, "Quest marker"]] })] },
  {
    name: "Look",
    fields: [
      f("Model", "model", { control: "model", hint: "A row of Monster.MON; at level 1000, of the wings' Wing.MON" }),
      f("Size", "source_size", { options: SIZES, hint: "Above 100: the number minus 100 is the percentage" }),
      f("Body radius", "movement_speed", { hint: "How wide it is to click, and where hits land. Not a speed, whatever the column is called" }),
      f("Color mode", "colortype", { hint: "Episode 8 only. 0: the monster keeps its own colors. Any other number is the dye mode the game draws it with, from the three numbers after it" }),
      f("Color hue", "colorhue", { hint: DYE }), f("Color saturation", "colorsaturation", { hint: DYE }), f("Color light", "colorlight", { hint: DYE }),
    ],
  },
  {
    name: "Movement",
    fields: [
      f("Walk step", "walk_distance"), f("Walk time", "walk_milliseconds", { unit: "ms" }),
      f("Chase step", "run_distance"), f("Chase time", "run_milliseconds", { unit: "ms" }),
    ],
  },
  {
    name: "Attack motions",
    fields: [
      f("First attack", "attack_kinds", { options: names(["Attack 1", "Attack 1 or 2", "Attack 2", "Attack 3"]) }),
      f("Second attack", "second_attack_kinds", { options: ATTACKS }), f("Third attack", "third_attack_kinds", { options: ATTACKS }),
    ],
  },
  {
    name: "Pet and effect sizes",
    folded: true,
    fields: hinted("FunctionalPetSize.xml wins for a monster it lists", [
      f("Is a pet", "functional_pet"), f("Mall preview size", "point_shop_size"), f("Effect size", "particle_effect_size"),
      f("Effect height", "effect_height_3d"), f("Effect list size", "effect_size_3d"),
    ]),
  },
];

const STATUS = names(["None", ...CONDITIONS]);
/** 1 to 49 as ps_game_original.exe (2011) applies them (switch 0x495585, table 0x4959AC); it has none above 49. From 50 the
 *  texts of Episode 8's skills (DBSkillText); "(unconfirmed)": no skill or text shows it. */
const BONUS: readonly Option[] = [
  ...names([
    "None", "Max HP", "Max MP", "Max SP", "STR", "REC", "INT", "WIS", "DEX", "LUC", "HP recovery", "SP recovery", "MP recovery", "SP cost reduction", "MP cost reduction",
    "Range", "Attack speed", "Move speed", "Critical", "Cooldown", "Physical hit", "Ranged hit", "Magic hit", "Physical damage", "Ranged damage", "Magic damage",
    "Physical defense", "Ranged defense", "Magic defense", "Physical evasion", "Ranged evasion", "Magic evasion",
    "Physical attack disabled", "Ranged attack disabled", "Magic attack disabled",
    "EXP rate %", "No equipment wear", "No item drop", "No EXP loss", "Portable warehouse", "Charm: 2 teleport slots", "Charm: 4 teleport slots", "Charm: 4 slots, double warehouse",
    "Double warehouse", "Gold drop", "No equipment drop", "Continuous resurrection", "Battlefield rune: kills count double", "Absorption", "All stats",
    "May enter a map (unconfirmed)", "May not enter a map (unconfirmed)", "Max HP per STR", "Max HP per REC", "Max HP per INT", "Max HP per WIS", "Max HP per DEX", "Max HP per LUC",
  ]),
  ...names(["HP lost over time %", "SP lost over time % (unconfirmed)", "MP lost over time % (unconfirmed)", "Physical defense %", "Ranged defense %"], 70),
  [75, "Less physical defense %"], [78, "Magic defense %"], [81, "Shows the dungeon map"], [87, "Quest EXP rate %"], [88, "Kill EXP rate %"], [89, "Shorter cast time (unconfirmed)"], [116, "May enter The Void (unconfirmed)"], [200, "Opens a merchant or the bank"],
  ...([
    [117, "Chi recovery in battle"], [118, "Chi gain %"], [119, "Restores HP %"], [120, "Gives Chi; skills cost none while it lasts"], [121, "Physical attack %, with a limit"], [122, "Ranged attack %, with a limit"],
    [126, "Magic attack %, with a limit"], [127, "May enter a siege or battle round"], [128, "Resets a skill's cooldown"], [129, "Casts that skill at once"], [130, "Enchant chance %"], [131, "Max HP and damage %"],
    [132, "Kill EXP, 120 = x1.2"], [133, "Drop rate %"], [134, "Revives on the match map"], [135, "Critical rate %"], [137, "Hit rate %"], [138, "Evasion %"], [139, "Element EXP %"],
  ] as const).map(([n, name]): Option => [n, `${name} (Chinese Episode 8)`]),
];
/** Chinese Episode 8 tables: monster skills with 10 hit everyone in a straight line (texts of 660, 680); with 11 a skill puts a
 *  statue (801). No skill has 13: its name is from the Chinese game's code (0x43719B), which is packed, not readable here. */
const TARGETS: readonly Option[] = [
  ...names(["None (passive)", "Where the caster stands (trap)", "The caster", "One target", "Party in range", "Party in range, not the caster", "Area around the caster", "Area around the target", "Whole raid in range", "Whole raid in range, not the caster"]),
  [10, "Everyone in a line to the target (Chinese Episode 8)"], [11, "A place on the ground (unconfirmed)"], [13, "Area around the target (unconfirmed)"],
];
/** What 93 is in a skill that is no passive: two Chinese texts say 130% beside an amount of 130, others differ. */
const ATTACK_SHARE: Option = [93, "Attack power % (unconfirmed)"];
/** Two bonuses that work together, in passive skills only: 90 STR with 114 DEX at 25 is "DEX by 4% of STR". Episode 8's
 *  attack skills hold 93 and 110 too, as something else. No skill has 95 or 112: their place in the two rows names them. */
const SHARES: readonly Option[] = ["STR", "REC", "INT", "WIS", "DEX", "LUC"].flatMap((n, i): Option[] => [[90 + i, `Share of ${n}, with the next bonus`], [110 + i, `Adds that share to ${n}: 100 / amount %`]]);
/** `type_detail`; the kinds of skill do not share numbers. From the texts and names of the skills that have them (Episode 8
 *  DBSkillText, DBNpcSkillText: 1062 is "Curse Of Goddess", 201 "Ice Ball"); ps_game_original.exe has code for each kind.
 *  87 goes by the skill's level (0x494282, 0x458463): 1 SP, 2 MP, 3 SP and then MP. */
const DETAILS: readonly Option[] = [
  [0, "None"], [1, "Weapon mastery"], [2, "Bags"], [4, "Stats"], [5, "Understands the enemy's language"], [6, "Starts below 10% HP, for 30 s"], [8, "Attack speed mastery"], [10, "Shield mastery"],
  [21, "One hit"], [22, "Several hits"], [23, "The caster dies"], [25, "One hit with added damage"], [27, "Drains HP, SP or MP to the caster"],
  [41, "Heal"], [42, "Cure"], [43, "Sacrifice: the caster's SP and MP for HP"], [44, "Satellite support (unconfirmed)"],
  [61, "Damage over time"], [62, "Slowed or weakened"], [63, "Dies when it ends"], [64, "Stunned"], [65, "Immobilized"], [66, "Asleep"], [67, "Disarmed or silenced"], [68, "Loses its element"],
  [69, "Taunts those around"], [72, "Taunt"], [74, "Follows the caster"], [75, "Wanders at random"], [76, "Flees from the caster"], [77, "Sees badly"], [78, "Poison aura"], [79, "Hurts others when it ends"],
  [81, "Heal over time"], [82, "Stats"], [83, "Mirror"], [84, "Damage aura"], [85, "Blocks a number of attacks"], [86, "Blocks a percentage of attacks"], [87, "Damage takes SP, MP or both before HP"], [88, "Stealth"],
  [89, "Monsters ignore you"], [90, "Transform"], [91, "Some stats up, the first one down"], [92, "Invincible"], [93, "Reveals the hidden"], [94, "Sets the weapon's element"], [95, "Sets the armor's element"],
  [96, "Skips the combo rule"], [97, "Stealth until moving or acting"], [98, "No status sticks"],
  [101, "Trap"], [102, "Trap"], [121, "Resurrect"], [122, "A dead target revives only in town"], [123, "Scan an enemy"], [124, "No effect"], [125, "Return to the rebirth point"], [126, "The target aims at the caster"],
  [129, "Totem that reveals the hidden"], [130, "Tyros transformation"], [131, "Cannot transform again"], [132, "Episode 8 transformation"], [150, "Shows dungeon maps"], [200, "Grenade (unconfirmed)"], [201, "Ice ball: water damage, slows"],
  [300, "Party casts without interruption"], [1062, "Goddess's curse"], [1099, "Access to an area (unconfirmed)"],
];
/** How the numbers of a skill's damage are read: ps_game_original.exe 0x4594B4 (table 0x45A0EC), 12 kinds. */
export const DAMAGE_KINDS: readonly Option[] = names([
  "The amount, whatever the defense", "Attack + amount", "Attack x amount", "The caster's current HP, SP, MP x amount", "% of the target's maximum", "% of the target's current",
  "Attack + REC x amount", "Attack + REC + amount", "Attack + DEX x amount", "Attack + DEX + amount", "Attack + WIS x amount", "Attack + WIS + amount",
]);
/** ps_game_original.exe 0x495B60 (monsters 0x4B8470): only these have code; 3 takes the HP, SP, MP of who has the
 *  effect (0x495BB5), 12 doubles each time (0x495D48). "Every 3 s": Episode 8 texts. */
export const OVER_TIME_KINDS: readonly Option[] = [[0, "The amount"], [3, "Amount x the target's current"], [4, "% of the target's maximum"], [5, "% of the target's current"], [12, "The amount, doubled each time"]];
export const DAMAGE_HINT = "How the three damage numbers are read. 4 takes that much away once: it does not lower the maximum";
export const OVER_TIME_HINT = "How the three numbers are read, every 3 s. 1 is in the data, but the server's code has no such kind";

export const SKILL_TABS = names(["Not listed", "Passive", "Basic", "Combat", "Special"]);
/** A cost of 1 is all there is: ps_game_original.exe 0x490BF0, 0x490C13. Cast time x 250 ms: 0x45B1AA.
 *  Effect and Sound are the game's own names for the record's bytes 4-5 and 7-8: the client of 2026 reads DBSkillData's
 *  columns `effect` and `sound` into them (0x140050FE0: the record's +20 and +24). By the first it finds the effect a
 *  character plays for the skill (0x1401FD830, in the table 0x1400DE8C0 looks in); no reader of the second was found. */
const skill = (get: Get): Group[] => [
  {
    name: "Name and look",
    fields: [
      f("Name", "name"), f("Description", "description", { control: "long" }), f("Icon", "icon", { control: "icon" }),
      f("Tab", "type_show", { options: SKILL_TABS }),
      f("Motion", "animation_selector", { hint: "1: the second cast motion. 100 to 110: that motion, for physical skills" }),
      f("Effect", "unknown04", { hint: "The number the game finds the skill's effect by (read in Episode 8's game, which calls the column effect)" }),
      f("Sound", "unknown07", { hint: "Episode 8's game calls this column sound. No code that reads it was found there, so what a number does is not known" }),
    ],
  },
  {
    name: "Learning",
    fields: [
      f("Level exists", "record_level", { hint: "0: this level does not exist" }), f("Required level", "required_character_level", { hint: "0: cannot be learned" }), f("Skill points", "learn_cost"),
      f("Faction", "race_faction_selector", { options: FACTIONS }), f("Lowest mode", "required_grow_mode", { options: MODES }), ...flags("job_flags", "Classes", CLASSES),
    ],
  },
  {
    name: "Cost and time",
    fields: [
      f("MP cost", "mp_cost", { hint: "1 spends all of it" }), f("SP cost", "sp_cost", { hint: "1 spends all of it" }), f("Cast time", "ready_time", { unit: "x 0.25 s", hint: "0 is instant" }),
      f("Cooldown", "reset_time", { unit: "s" }), f("Duration", "keep_time", { hint: "Seconds, or hours when it counts real hours" }),
      f("Duration ends", "fix_range", { options: names(["At death", "Counts real hours, survives death", "Survives death"]) }),
    ],
  },
  {
    name: "Use",
    fields: [
      f("Kind", "type_effect", { options: names(["Passive", "Attack", "Heal or restore", "Status attack", "Buff", "Trap", "Special", "Shown as a debuff"]) }),
      f("Effect", "type_detail", { options: DETAILS }), f("Attack type", "type_attack", { options: names(["None", "Physical", "Ranged", "Magic"]) }),
      f("Target", "target_type", { options: TARGETS, hint: "With 10 the western Episode 8 game asks for no target" }),
      f("Range", "attack_range", { unit: "m" }), f("Area radius", "apply_range", { unit: "m" }), f("Hits", "multi_attack"),
      f("Combo after", "previous_skill_id", { hint: "The skill that must have just been used; 0 is none" }),
      f("Toggle", "unknown06", { options: names(["Normal", "Toggle", "Shared effect slot"]) }),
    ],
  },
  { name: "Needs in hand", fields: flags("weapon_eligibility", "One of these", [...WEAPONS, "Shield"]) },
  {
    name: "Effect on the target",
    fields: [
      f("Condition", "status_type", { options: STATUS }), f("Element", "attribute", { options: ELEMENTS }),
      f("Hit chance", "success_type", { options: names(["Hit formula", "Percent below", "Percent and luck", "Percent and wisdom"]), hint: SERVER }), f("Hit percent", "success_value", { hint: SERVER }),
    ],
  },
  {
    name: "Bonuses",
    fields: Array.from({ length: 10 }, (_, i): Field[] => [
      { label: `Bonus ${i + 1}`, at: [["ability_types", i]], options: Number(get(["type_effect"])) === 0 ? [...BONUS, ...SHARES] : [...BONUS, ATTACK_SHARE], // ps0032 0x5728B0 adds bonus 1 to 3, 0x5729C0 takes all ten away.
        ...(i > 2 && { hint: `Range and cooldown work only as bonus 1 to 3${get.episode8 ? ". As bonus 4 to 10 Episode 8 adds nothing, but takes them away again when the effect ends: the player ends with less" : ""}` }) },
      { label: `Amount ${i + 1}`, at: [["ability_values", i]] },
    ]).flat(),
  },
  {
    name: "Server values",
    folded: true,
    fields: hinted(SERVER, [
      f("Mastery weapon 1", "weapon1"), f("Mastery weapon 2", "weapon2"), f("Mastery amount", "weapon_value"), f("Bags", "bag"), f("Aggro", "aggro"),
      f("Caster lock", "disable_related", { unit: "s" }), f("Transform kind", "change_type"), f("Transform monster", "change_level"),
    ]),
  },
];

/** The clients name types 1 to 13: EP4 0x4BE1D0, EP5 0x4CC4D0, EP6 0x4E8EC0. */
export const ROLES = names(
  ["Merchant", "Gate keeper", "Blacksmith", "Vet manager", "Gambling house", "Warehouse keeper", "Normal", "Guard", "Animal", "Apprentice task master", "Guild master", "Dead", "Battle instructor", "Consulting"],
  1,
);
const MERCHANT_KINDS = names(["Merchant", "Weapon", "Protection", "Accessory", "Liquid medicine", "Professional trader", "Riding", "Mantle", "Badge", "Bank teller", "Gold bar", "Spellbook"]);
/** ps0032 0x578DD1 (table 0x5791BC): 15 and 16 have one name (sysmsg 5512), 21 to 23 are 5443 to 5445 (German Episode 8:
 *  for "Etaintaler"), 117 is 5419 "Vault Guild". */
const MERCHANTS: Option[] = [
  ...MERCHANT_KINDS, [15, "Blacksmith"], [16, "Blacksmith"], [20, "Alchemist"], [21, "Etain coins: weapons"], [22, "Etain coins: armor"], [23, "Etain coins: all goods"], [100, "Etin manager"],
  [117, "Vault Guild: auction (unconfirmed)"],
];
const npc = (): Group[] => [
  {
    name: "NPC",
    fields: [
      f("Name", "name"), f("Greeting", "greeting", { control: "long" }),
      f("Type", "type", { options: ROLES, hint: "Its kind. The Key changes with it. A number that another NPC has is refused" }),
      f("Type ID", "template_id", { hint: "Its number among NPCs of its type (shStudio's UID), without gaps. The Key changes with it" }),
      f("Merchant kind", "merchant_subtype", { options: MERCHANTS }), f("Faction", "country", { options: names(["Both", "Light only", "Fury only"]), hint: "Gate keepers only" }),
      f("Portrait model", "model", { control: "model", hint: "The picture in its windows and its body in the world: an NpcQuest.SData keeps one number for both" }),
    ],
  },
  { name: "Goods", fields: [list("Goods", "shop_items", "A purchase sends the slot's number: empty a slot with 0, 0 and leave the others where they are")] },
  { name: "Destinations", fields: [list("Destinations", "gates", "The game reads the label and the price; the server moves the player")] },
  { name: "Quests", fields: [list("Quests it starts", "start_quests", "The quest must name this NPC too"), list("Quests it ends", "end_quests", "The quest must name this NPC too")] },
];

/** A gate keeper's destination, in shStudio's order; the map's name shows beside its id. */
const gate = (): Group[] => [
  {
    name: "Destination",
    fields: [
      f("Name", "label", { hint: "What the window shows; empty turns the destination off" }), f("Map ID", "map"),
      f("Pos X", "x"), f("Pos Y", "y"), f("Pos Z", "z"), f("Cost", "base_cost", { unit: "gold" }),
    ],
  },
];

const quest = (get: Get): Group[] => [
  { name: "Quest", fields: [f("Name", "name"), f("Journal text", "description", { control: "long" }), f("Time limit", "time", { unit: "min", hint: "0 is none" }), f("Repeatable", "receive_time", { control: "flag" })] },
  {
    name: "Who can take it",
    fields: [
      f("From level", "minimum_level"), f("To level", "maximum_level"), f("Faction", "faction", { options: FACTIONS }), f("Lowest mode", "growth", { options: MODES }),
      f("Previous quest", "previous_quest_id", { hint: "Any one of the three is enough; all 0 is none" }), f("Or previous quest 2", "hg"), f("Or previous quest 3", "vg"),
      f("Men", "male_allowed", { control: "flag", set: "Sex" }), f("Women", "female_allowed", { control: "flag", set: "Sex" }), ...flags("job_allowed", "Classes", CLASSES),
    ],
  },
  {
    name: "Start",
    fields: [
      f("Starts by", "start_type", { options: names(["NPC", "NPC", "NPC and an item", "Using an item", "A timed flag"]) }),
      f("Start NPC role", "start_npc_type", { options: ROLES }), f("Start NPC", "start_npc_template_id"),
      f("Start item type", "start_item_type"), f("Start item id", "start_item_type_id"), list("Given at the start", "start_items"),
    ],
  },
  {
    name: "Objective",
    fields: [
      f("Objective", "end_type", { options: [...names(["Talk", "Deliver items", "Kill monsters", "Kill players"]), ...(get.episode8 ? LATER_QUESTS : [])] }),
      f("End NPC role", "end_npc_type", { options: ROLES }), f("End NPC", "end_npc_template_id"), f("Player kills", "pvp_kills"),
      f("First monster", "required_mob_id1"), f("First monster, how many", "required_mob_count1"), f("Second monster", "required_mob_id2"), f("Second monster, how many", "required_mob_count2"),
      list("Items to deliver", "required_items"),
    ],
  },
  { name: "Rewards", fields: [f("Reward mode", "result_type"), f("The player chooses", "result_user_select", { control: "flag" }), list("Rewards", "results")] },
  { name: "Texts", fields: [list("Texts", "npc_texts", "The first is the offer, the third shows while the quest is in progress")] },
];

/** Kinds of quest after the first four. Episode 8 alone has them: ps0032 marks 7, 8 and 9 done when the items the quest asks for are
 *  used in that window (0x59F99E, 0x4D1AC8, 0x4FB706) and never the others itself (0x575C01); EP4 to EP6.4 know 0 to 3 (EP4
 *  0x4BF4F9, EP5 0x4CF9B9, EP6.4 0x4EA37F). */
export const LATER_QUESTS: readonly Option[] = [4, 5, 6, 7, 8, 9, 10, 11].map((n): Option =>
  [n, n === 7 ? "Enchant an item (Episode 8)" : n === 8 ? "Link a lapis or take one out (Episode 8)" : n === 9 ? "Remodel an item (Episode 8)" : `Unknown kind ${n}`]);

const result = (): Group[] => [
  {
    name: "Reward",
    fields: [
      f("EXP", "experience"), f("Gold", "gold"), f("Kill points", "need_og", { hint: "A reward, whatever the column is called" }), f("Next quest", "next_quest_id"), f("NPC answer", "response", { control: "long" }),
      list("Items", "reward_items"),
    ],
  },
  {
    name: "Journal progress",
    folded: true,
    fields: hinted("Read from the first reward only", [f("Monster counter", "need_mob_id", { options: names(["None", "First monster", "Second monster"]) }), f("Monsters", "need_mob_count"), f("Items needed", "need_item_count")]),
  },
];

export const MALL_TABS = [...names(["Not listed", "Popular", "Essentials", "Buffs", "Packages", "Costumes", "Pets"]), [99, "Hidden"] as const];
const product = (): Group[] => [
  {
    name: "Product",
    fields: [
      f("Name", "name"), f("Description", "text90", { control: "long" }), f("Icon", "icon", { control: "icon" }), f("Price", "price", { unit: "points", hint: "What the mall shows; the server charges its own price. In Episode 8 a new product's second price is the same" }),
      f("Tab", "category", { options: MALL_TABS }),
      f("Product code", "code", { hint: "Sent to the server; the first match wins" }), f("Goods id", "unknown08", { hint: "Episode 8 shows only the ids 1 to the number of products, each once" }),
    ],
  },
  { name: "Items in it", fields: [list("Items in it", "items", "Item id = type x 1000 + id; 0 is an empty place")] },
];

const parts = (id: Field, hint: string) => (): Group[] => [
  { name: "Parts", fields: [id, ...["Upper", "Hands", "Lower", "Feet", "Face", "Head"].map((label, i): Field => ({ label, at: [["parts", i]], hint }))] },
];

/** sysmsg 5127-5153 for types 1 to 27. */
export const BLESSINGS = [
  "Max HP", "Max MP", "Max SP", "STR", "REC", "INT", "WIS", "DEX", "LUC", "HP recovery at rest", "SP recovery at rest", "MP recovery at rest", "HP recovery in battle", "SP recovery in battle",
  "MP recovery in battle", "Critical rate", "Physical attack success", "Physical defense", "Shooting defense", "Magic defense", "Physical evasion", "Shooting evasion", "Magic evasion",
  "Lapis chance", "Less EXP loss", "Cheaper repair", "Faster consumables",
];

const slot = (type: string, id: string, count?: string): Group[] => [{ name: "Item", fields: [f("Item type", type), f("Item id", id), ...(count ? [f("Count", count)] : [])] }];

/** A weapon's effect: the file, of which it plays the entry of its item type (ps0032 0x4F0FEC, EP4 0x427015, EP5 0x428325, EP6.4
 *  0x42FA30). Any other number draws nothing. */
const WEAPON_EFFECTS = names(["None", "item_L.EFT", "item_F.EFT", "item_E.EFT", "item_W.EFT"], -1);

/** A body's part, or a weapon or shield: the same row (`MLT_`, `ITM_`). Alpha: the client draws a
 *  row that is not 0 with the reflection of data/spheremap.bmp (ps0032 0x44DE78, 0x4F1D14; EP4 0x427A08, EP5 0x428D58, EP6.4
 *  0x43047B). */
const mapping = (get: Get): Group[] => [
  {
    name: "Model",
    fields: [
      f("Mesh", "mesh", { hint: "-1 draws nothing" }),
      f("Texture", "texture", { hint: "-1 draws it white" }),
      f("Transparency", "alpha", { options: names(["Cut out where the texture is clear", "Solid, with a shine", "Solid, with a shine"]),
        hint: "The shine is strongest where the texture's alpha is bright. The 3D view here does not draw it" }),
    ],
  },
  {
    name: "Weapon effect and trail",
    folded: !(get(["has_trail"]) ?? "").startsWith("true") && (Number(get(["effect"]) ?? -1) < 0),
    fields: [
      f("Effect", "effect", { options: WEAPON_EFFECTS }), f("Leaves a trail", "has_trail"), f("Trail color", "trail_color", { control: "rgb" }),
      f("Trail starts at", "trail_base"), f("Trail ends at", "trail_tip"),
    ],
  },
];

const action = (): Group[] => [
  {
    name: "Motion",
    fields: [
      f("Clip", "clip", { hint: "A .ani file. Empty: the body does not have this motion" }),
      f("At the end", "end_mode", { options: names(["Holds the last frame", "Starts again", "Goes to another motion"]) }), f("Next motion", "next", { hint: "Read only when it goes to another motion" }),
    ],
  },
  { name: "Weapon trail", fields: hinted("The trail shows between these frames", [f("From frame", "trail_start"), f("To frame", "trail_end")]) },
];

const CLIPS = ["Walk", "Run", "Attack 1", "Attack 2", "Attack 3", "Death", "Idle", "Hit", "Idle fidget"];
const inList = (key: string, labels: string[], from = 0): Field[] => labels.map((label, i) => ({ label, at: [[key, i + from, "bytes"]] }));
const catalogModel = (): Group[] => [
  { name: "Parts", fields: [list("Parts", "parts", "A mesh and its texture each, at most 10")] },
  {
    name: "Look",
    fields: [
      f("Name height", "raw_parameter", { range: [0, 10000], hint: "How high over the model its name shows" }),
      f("Opacity", "raw_render_byte", { hint: "255 and 0 are solid, less is see-through. A wing needs 255" }),
    ],
  },
  { name: "Motions", fields: inList("animations", CLIPS) },
  { name: "Sounds", fields: inList("sounds", ["Sound 1", "Sound 2", "Sound 3", "Sound 4"]) },
  {
    name: "Effects",
    fields: [
      ...inList("sounds", ["Effect file 1", "Effect file 2", "Effect file 3", "Effect file 4"], 4),
      f("Has effect file 5", "has_extended_reference"), f("Effect file 5", "extended_reference"), list("On its bones", "events", "Effects that stay on a bone"),
    ],
  },
];

/** When a monster uses an attack: ps_game_original.exe 0x4B6590 (jump table 0x4B6B10); 6 picks by least HP at 0x4B4D20. */
const WHEN = names(["Never", "Always", "Always", "At 20% to 40% HP", "At 5% HP or less", "Below 20% HP", "Always, on who hurt it and has the least HP"]);
/** ps_game_original.exe 0x4DA51C; above 15 counts as 0. */
const RESPAWN = names(["5 s", "30 s", "1 min", "3 min", "5 min", "10 min", "15 min", "30 min", "1 hour", "4 hours", "12 hours", "1 day", "3 days", "2 hours", "At once", "7 days"]);
const mobAttack = (n: 1 | 2): Group => ({
  name: `Attack ${n}`,
  fields: [
    f("Used", `attackok${n}`, { options: WHEN }), f("Skill", `attacktype${n}`, { hint: "A monster skill's number; 0 is a plain hit" }),
    f("Power", `attack${n}`), f("Random extra", `attackplus${n}`, { hint: "Each hit adds a random amount below this" }),
    f("Range", `attackrange${n}`, { unit: "m" }), f("Time between hits", `attacktime${n}`, { unit: "ms" }),
    f("Element", `attackattrib${n}`, { options: ELEMENTS }), f("Special", `attackspecial${n}`, { hint: "The server does not use it" }),
  ],
});
/** The server's monster (Mobs.csv), as ps_game_original.exe loads it (0x4D9DA0). Gold: 0x4BACDA; Special unread by 0x4B6590 and 0x4B7360.
 *  The time of attack 3 goes to the ranged defense at 0x4A0EDD, which 0x459CEE reads for a ranged hit. */
const serverMob = (): Group[] => [
  {
    name: "Monster",
    fields: [
      f("Mob ID", "mobid"), f("Name", "mobname"), f("Level", "level"), f("HP", "hp"), f("SP", "sp"), f("MP", "mp"), f("Defense", "defense"), f("Magic resistance", "magic"),
      f("DEX", "dex"), f("WIS", "wis"), f("LUC", "luc"), f("Element", "attrib", { options: ELEMENTS }),
    ],
  },
  {
    name: "Rewards",
    fields: [
      f("XP", "exp"), f("Gold", "money1", { hint: "Dropped 30 times in 100" }), f("Random extra gold", "money2", { hint: "A random amount below this is added" }),
      f("Quest item", "questitemid", { hint: "1 to 1000: id of type 27. 1001 to 2000: type 28. 2001 to 3000: type 29. Above: type 99. 0: none" }),
    ],
  },
  {
    name: "Behavior",
    fields: [
      MONSTER_COPIES.ai!, f("Chase range", "chaserange", { hint: "Also how far it calls for help" }),
      f("Respawns after", "attackspecial3", { options: RESPAWN }),
      f("Side", "attackattrib3", { options: [[0, "Nobody's"], [1, "Light"], [2, "Fury"]], hint: "A side's monster fights the other side" }), f("Obelisk", "attackplus3", { hint: "Any number but 0: it stands still like an obelisk" }),
      f("Walk step", "normalstep"), f("Walk time", "normaltime", { unit: "ms" }), f("Chase step", "chasestep"), f("Chase time", "chasetime", { unit: "ms" }),
    ],
  },
  mobAttack(1),
  mobAttack(2),
  {
    name: "Attack 3",
    fields: [
      f("Used", "attackok3", { options: WHEN }), f("Skill", "attacktype3", { hint: "A monster skill's number; 0 is a plain hit" }), f("Power", "attack3"), f("Range", "attackrange3", { unit: "m" }),
      f("Time between hits", "attacktime3", { unit: "ms", hint: "Also added to its defense against ranged attacks" }),
    ],
  },
  { name: "Immune to", fields: hinted("1: skills with this condition never hit it", STATUS.slice(1).map(([n, label]) => f(label, `resiststate${n}`))) },
  { name: "Skills that never hit it", folded: true, fields: [1, 2, 3, 4, 5, 6].map((n) => f(`Skill ${n}`, `resistskill${n}`, { hint: "A skill's number; 0 is none" })) },
];

const COLOURS = ["hue", "saturation", "light"].map((x) => f(`Color ${x}`, `color${x}`));
/** An old server's monster (monsterEx.SData): its row of Mobs under the same names, the client's values in it, its nine places of MobItems. */
const monsterEx = (): Group[] => [
  ...serverMob().slice(0, 1),
  {
    name: "Look",
    fields: [
      f("Model", "image", { hint: "A row of the client's Monster.MON, as in Monster.SData" }), f("Size", "day", { options: SIZES, hint: "Above 100: the number minus 100 is the percentage" }),
      f("Body radius", "size", { hint: "How wide it is to click. Not a size, whatever the column is called" }), f("Color type", "colortype", { hint: "The color is in Episode 8's form only" }), ...COLOURS,
    ],
  },
  { name: "Drops", fields: [1, 2, 3, 4, 5, 6, 7, 8, 9].flatMap((n) => [f(`Grade ${n}`, `grade${n}`, { control: "grade", hint: "The items of this grade; 0 is none" }), f(`Rate ${n}`, `rate${n}`, { hint: rateHint(n) })]) },
  ...serverMob().slice(1),
];

export const FORMS: Record<string, (get: Get) => Group[]> = {
  MonsterEx: monsterEx,
  Item: itemForm,
  Monster: () => [...monster(), ...monsterGroups(monsterEx())],
  MappingEntry: mapping,
  ActionEntry: action,
  ModelRecord: catalogModel,
  SkillGroup: () => [{ name: "Levels", fields: [list("Levels", "levels")] }],
  Skill: (get) => [...skill(get), ...skillCopies({ options: DAMAGE_KINDS, hint: DAMAGE_HINT }, { options: OVER_TIME_KINDS, hint: OVER_TIME_HINT })],
  Npc: npc,
  Gate: gate,
  Quest: quest,
  QuestResult: result,
  CashProduct: product,
  SetItem: () => [
    { name: "Set", fields: [f("Name", "name")] },
    { name: "Pieces", fields: [list("Pieces", "members", "The list ends at the first 0, 0")] },
    { name: "Bonuses", fields: [list("Bonuses", "bonuses", "The texts only describe: the server gives the bonus")] },
  ],
  KillStatusLevel: () => [
    { name: "Blessing", fields: [f("Blessing needed", "bless_value", { hint: "At least as much as the level before" })] },
    { name: "Bonuses", fields: BLESSINGS.map((label, i): Field => ({ label, at: [["bonuses", i + 1]] })) },
  ],
  Pair16: () => slot("first", "second"), // a set's pieces, the only list of this struct
  ShopItem: () => slot("type", "type_id"),
  QuestItem: () => slot("type", "type_id", "count"),
  DualLayerClothes: parts(f("Costume model", "index", { hint: "The model number of the costume item" }), "A row of the MLT list; 0 is row 0, a real part"),
  // The client of 2026: 0x140074CC0 (0 is no part, for each of the six), 0x1400750E0 (the transformed character's own lists).
  TransformModel: parts(f("Id", "id"), "A row of that list of whoever is transformed; 0 draws no part"),
  ...forms8(BONUS, WEAPONS),
  ...guildForms,
  ...smallForms,
};

/** The form of a row; empty for a type without one (every column is then under its own name). */
export const formOf = (typeName: string, get: Get): Group[] => FORMS[typeName]?.(get) ?? [];

/** What the header says beside the name. */
export function subtitleOf(typeName: string, get: Get): string {
  const at = (key: string) => get([key]) ?? "";
  switch (typeName) {
    case "Item": {
      const key = Number(at("key")), kind = itemKind(itemType(get), get.episode8), own = get.own?.types[key >> 8]?.name;
      const level = kind !== "Lapis" && kind !== "Lapisia" && at("required_level") !== "0" ? `, level ${at("required_level")}` : "";
      return `${own || kind}${level} (type ${key >> 8}, id ${key & 255}, item ID ${itemIdOf(key)})`;
    }
    case "Monster": return `Monster, level ${at("level")} (Mob ID ${at("mob_id")})`;
    case "MonsterEx": return `Monster on the server, level ${at("level")} (Mob ID ${at("mobid")})`;
    case "SkillGroup": return `Skill ${at("id")}`;
    case "Npc": return ROLES.find(([n]) => String(n) === at("type"))?.[1] ?? "NPC";
    case "Quest": return `Quest ${at("id")}, level ${at("minimum_level")} to ${at("maximum_level")}`;
    case "CashProduct": return `Item mall product, ${at("price")} points`;
    case "SigilEffect": return sigilEffectWords(get, BONUS);
    case "GuildHouseService": return guildServiceWords(get);
    default: return "";
  }
}

/** A row "copy to all" leaves alone, shown dim: a skill level that does not exist. */
export const isUnused = (typeName: string, get: Get): boolean => typeName === "Skill" && get(["record_level"]) === "0";
