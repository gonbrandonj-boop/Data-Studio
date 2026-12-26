// The item form. Most item columns have a copy in the 134-byte `fixed_record`, so every field here writes both; an
// original client has the record alone. Offsets: sdata/item.rs EP64_SLOTS. What an item shows needs a proof in official
// files or says "(unconfirmed)". Pure: no React.

import type { OwnNames } from "../table/ownShown.ts";
import { readPlace, type Field, type Get, type Group, type Option, type Place } from "./form.ts";

const rec = (byte: number, size: 1 | 2 | 4 = 1): Place => ({ list: "fixed_record", byte, size });
const both = (key: string, byte: number, size: 1 | 2 | 4 = 1): Place[] => [[key], rec(byte, size)];
/** One number of a column's list, and its copy in the record. */
const nth = (key: string, i: number, byte: number, size: 1 | 2 | 4 = 1): Place[] => [[key, i], rec(byte, size)];

/** The kind a type counts as (ps0032 0x5794EB); a type not listed is its own. */
const CATEGORY: Record<number, number> = Object.fromEntries(
  (
    [
      [1, 45, 181], [2, 46, 182], [3, 47], [4, 48], [5, 49, 50], [6, 51, 52], [7, 53, 54], [8, 55, 56], [9, 57], [10, 58], [11, 59], [12, 60, 61],
      [13, 62, 63, 184], [14, 64, 183], [15, 65, 180], [16, 66, 72, 170], [17, 67, 73, 172], [18, 68, 74, 173], [19, 69, 75, 176], [20, 70, 76, 175],
      [21, 71, 77], [22, 37, 171], [23, 96, 177], [25, 38, 41, 43, 44, 78, 79, 80, 94], [27, 99], [30, 98], [31, 81, 87], [32, 82, 88], [33, 83, 89],
      [34, 84, 90], [35, 85, 91], [36, 86, 92], [40, 97], [100, 101, 102, 103],
    ] as number[][]
  ).flatMap(([category, ...types]) => types.map((t) => [t, category!])),
);
export const itemCategory = (type: number): number => CATEGORY[type] ?? type;
/** Every type that counts as a kind. */
export const typesOf = (category: number): number[] => [category, ...TYPES.filter((t) => t !== category && itemCategory(t) === category)];
const TYPES = Array.from({ length: 256 }, (_, type) => type);

/** What the auction house calls the kinds of item (official sysmsg 7027-7038), and the newer kinds by their slots. */
const KINDS: [string, number[]][] = [
  ["Helmet", [16, 31]], ["Upper armor", [17, 32]], ["Lower armor", [18, 33]], ["Shield", [19, 34]], ["Gloves", [20, 35]], ["Boots", [21, 36]],
  ["Ring", [22]], ["Necklace", [23]], ["Cloak", [24, 39]], ["Bracelet", [40]], ["Lapis", [30]], ["Lapisia", [95]], ["Mount", [42, 125]],
  ["Pet", [120, 123]], ["Wings", [121, 221]], ["Costume", [150, 151]], ["Consumable", [25, 100]], ["Quest item", [27]],
];
/** Kinds of an Episode 8 client's types that have none above: ps0032 (Episode 8) alone counts them so (0x5794E0; wings also
 *  0x4224FD). Episode 6.4's game has no such rule for them (0x4E5630), nor has an older one. */
const EP8_KINDS: Record<number, string> = {
  122: "Wings", 126: "Consumable", 127: "Consumable", 128: "Quest item", 129: "Quest item", 130: "Consumable", 131: "Consumable",
  // The newer Episode 8 client's: a sigil's number is its item's type id (DBSigilData 0x14004A950); a skin of type 200 + n
  // is drawn on weapons of type n, 219 and 234 on shields (its DBWeaponSkinData rows, all 112 of its skin items).
  140: "Sigil",
  ...Object.fromEntries([...Array.from({ length: 15 }, (_, i) => 201 + i), 219, 234].map((t) => [t, "Weapon skin"])),
};
/** Categories 1 to 15. The official sysmsg 7011-7026 have the same kinds in older words ("Dual sword", "Reverse sword", "Knuckle"). */
export const WEAPONS = [
  "One-handed sword", "Two-handed sword", "One-handed axe", "Two-handed axe", "Double sword", "Spear", "One-handed mace", "Two-handed hammer", "Short blade", "Short sword",
  "Javelin", "Staff", "Bow", "Crossbow", "Claw",
];
/** `episode8`: in an Episode 8 client's table. */
export function itemKind(type: number, episode8 = false): string {
  if (episode8 && EP8_KINDS[type]) return EP8_KINDS[type];
  const c = itemCategory(type);
  return c >= 1 && c <= 15 ? "Weapon" : (KINDS.find(([, of]) => of.includes(c))?.[0] ?? "Item");
}
/** What an item of the type is: the user's name for it (`own`), else its kind of weapon or its kind. */
export const typeWords = (type: number, own?: OwnNames): string => own?.types[type]?.name || (WEAPONS[itemCategory(type) - 1] ?? itemKind(type));
/** The item's type. */
export const itemType = (get: Get): number => Number(get(["key"]) ?? 0) >> 8;

/** The game takes any item with an enchant material's number, but every material of its data is a consumable (Items.csv:
 *  types 25, 38, 41, 44, 78; category 25 in ps0032 0x5794EB), and those are of types 10 to 99, five digits. */
const MATERIALS = { category: 25, words: "Enchant materials: the game's consumables" } as const;
/** What an item search of a column lists when it is not every item: an item's enchant material. */
export const materialSearch = (schemaId: string, column: string): typeof MATERIALS | null => (schemaId === "ITEM" && column === "record20" ? MATERIALS : null);
/** A five-digit enchant material whose type is no consumable; other numbers are no material at all. */
export const notConsumable = (value: string): boolean => /^\d{5}$/.test(value) && itemCategory(Math.floor(Number(value) / 1000)) !== MATERIALS.category;

export const FACTIONS: readonly Option[] = [[0, "Human"], [1, "Elf"], [2, "Light (Human, Elf)"], [3, "Deatheater"], [4, "Vail"], [5, "Fury (Deatheater, Vail)"], [6, "Everyone"]];
export const MODES: readonly Option[] = [[0, "Easy"], [1, "Normal"], [2, "Hard"], [3, "Ultimate"]];
export const CLASSES = ["Fighter / Warrior", "Defender / Guardian", "Ranger / Assassin", "Archer / Hunter", "Mage / Pagan", "Priest / Oracle"];
/** The name's colour by record byte 18: ps0032 0x4E59FC, EP4 0x6E8C34, EP6.4 0x7ABE2C. */
export const NAME_COLORS = ["#ffffff", "#80ffff", "#0080ff", "#00ff40", "#ffff00", "#ff8000", "#c8c8ff", "#ff00ff", "#8000ff", "#ff80ff"];
/** sysmsg 5182-5190 and 5381: what a lapis or lapisia fits. */
export const FITS = ["Weapons", "Helmets", "Upper armor", "Lower armor", "Shields", "Gauntlet", "Shoes", "Rings", "Necklaces", "Bracelets"];
/** Official sysmsg 5192-5201 and 5271-5280; EP4 0x46BFA9 picks them by the item's number. */
export const SPEEDS = ["None", "Extremely slow", "Very slow", "Slow", "A bit slow", "Normal", "A bit fast", "Fast", "Very fast", "Extremely fast"];
const ELEMENTS: readonly Option[] = [[0, "None"], ...["Fire I", "Water I", "Earth I", "Wind I", "Fire II", "Water II", "Earth II", "Wind II"].map((n, i): Option => [i + 1, n])];
/** The stats that are columns of the list but bytes of the record in the form (item_record.rs `STATS`). */
export const STAT_FIELDS: Record<string, Field> = { element: { label: "Element", at: [["element"]], options: ELEMENTS }, set_id: { label: "Item set", at: [["set_id"]] } };
/** Clients EP4 0x4C4DC6, EP5 0x4D6527, EP6 0x4F238E. ps_game_original.exe (0x581D84) has none for 7 to 9; ps0032 (0x570342) 50 min for 7. */
const COOLDOWNS: readonly Option[] = [[0, "None"], ...["15 s", "20 s", "25 s", "30 s", "1 min", "2 min", "3 min", "4 min", "5 min", "10 min", "2 s"].map((n, i): Option => [i + 1, n])];

/** The abnormal conditions 1 to 15, as the game calls them (official sysmsg 419-433). */
export const CONDITIONS = ["Sleep", "Unconsciousness", "Silence", "Darkness", "Pause", "Slow", "Dying", "Death", "Poison", "Illness", "Delusion", "Doom", "Fear", "Dull", "Bad luck"];
/** A lapis's number is the monsters' skill it casts on a hit: 1 to 15 the conditions (its Anti- lapis blocks the same
 *  one), from 205 the stronger ones of levels 6 and 7. */
const LAPIS_SPECIALS: readonly Option[] = [
  [0, "None"], ...CONDITIONS.map((n, i): Option => [i + 1, `Causes or blocks ${n}`]),
  ...["Pain: stuns", "Freezing: cannot move", "Blindside: no physical attacks", "Silent: no magic attacks", "Crawl: slower movement", "Panic: less defense", "Curse: less attack",
    "Slowmo: slower attacks", "Toxin: loses HP", "Disease: loses SP", "Confusion: loses MP", "Jinx: fewer critical hits", "Slumber: sleeps",
  ].flatMap((n, i): Option[] => [6, 7].map((level) => [205 + 3 * i + level - 6, `${n} (level ${level})`])),
];
/** Numbers of Episode 8's newer items that are a lapis's too, by the kind of item. */
const PET_SPECIALS: readonly Option[] = [[0, "None"], [212, "Collects gold"], [213, "Collects items"], [214, "Collects items and gold"], [216, "Prevents EXP gain"]];
const MOUNT_SPECIALS: readonly Option[] = [[0, "None"], [219, "Carriage: cannot jump"]];

/** What an item does when used. The game has no such list: these come from its code, the server's, or the items that
 *  carry the number. "(unconfirmed)": a modder's word only. Any other number can be typed. */
const SPECIALS: readonly Option[] = [
  [0x00, "None, or restores an amount"],
  ...CONDITIONS.map((n, i): Option => [i + 1, n === "Dying" || n === "Death" ? `Blocks one ${n} attack` : `Cures ${n}`]),
  [0x10, "Gear: HP, SP, MP are recovery"], [0x11, "Restores a percentage"], [0x12, "Cures Poison, Illness, Delusion"], [0x13, "Cures Sleep, Unconsciousness, Pause, Slow"], [0x14, "Cures Silence, Darkness"],
  [0x15, "Cures Dull, Bad luck"], [0x16, "Cures Doom, Fear"], [0x17, "Cures and blocks Dying, Death"], [0x19, "Weapon endurance"], [0x1a, "Removes all debuffs"], [0x1e, "Goddess blessing"],
  [0x1f, "Party summon"], [0x20, "Move to a party member"], [0x21, "Skill reset"], [0x22, "Stat reset"], [0x23, "Portable warehouse"], [0x24, "Linking hammer"],
  [0x25, "Resurrection"], [0x26, "Message to server"], [0x27, "Teleportation stone"], [0x28, "Repairs all equipment"], [0x29, "Resurrects a target"], [0x2a, "Random box"],
  [0x2b, "Honor"], [0x2c, "Appearance change"], [0x2d, "Appearance and sex change"], [0x2e, "Firecracker"], [0x2f, "Capital recall rune"], [0x30, "Bootleggery recall rune"],
  [0x31, "Arena recall rune"], [0x32, "EXP removal pill"], [0x33, "Name change"], [0x34, "1 Etin"], [0x35, "10 Etin"], [0x36, "100 Etin"], [0x37, "1000 Etin"],
  [0x38, "Guild house teleport"], [0x39, "Linking protection"], [0x3a, "Extraction hammer"], [0x3b, "Battlefield waiting hall rune (map 200)"], [0x3e, "Recreation rune"], [0x3f, "Not marketable"],
  [0x40, "Men only"], [0x41, "Women only"], [0x42, "Auction house call rune"], [0x44, "Guild house reset"], [0x45, "Perfect linking hammer"], [0x46, "Counted stat reset"],
  [0x49, "Summons monsters"], [0x4a, "Town recall rune, as 47 to 49"], [0x4c, "Lapisia: failure resets the enchant level"], [0x4d, "Lapisia: failure lowers the level by 3"], [0x4e, "Lapisia: failure lowers the level by 1"],
  [0x55, "Lapis combination material"], ...["STR", "DEX", "INT", "WIS", "REC", "LUC"].map((n, i): Option => [0x56 + i, `Recreation rune ${n}`]), [0x5c, "Lapisian combination material"],
  ...["Craft (STR)", "Shrewd (DEX)", "Mystic (INT)", "Wise (WIS)", "Safe (REC)", "Fortune (LUC)"].map((n, i): Option => [0x5d + i, `Vial: ${n}`]), [0x63, "Chaotic square"], [0x64, "Dungeon scroll"],
  [0x65, "Lapisia up to +10"], [0x66, "Crafting hammer: chaotic square success"], [0x67, "Enchant protection"], [0x68, "Town teleport scroll"], [0x69, "Ability-move cube"],
  [0x6a, "Ability-move catalyst"], [0x6b, "Enchant enhancer (unconfirmed); Chinese Episode 8: element badge"], [0x6e, "Dye"], [0x6f, "Halo reactor"], [0x70, "Spellbook"], [0x71, "Resurrection"],
  [0x72, "Prevents item drop"], [0x73, "Prevents EXP loss"], [0x74, "Tyros stone"], [0x75, "Absolute recreation rune"],
  [118, "Might crystal, STR (unconfirmed)"], [119, "Fortitude crystal, REC (unconfirmed); Chinese Episode 8: forging stone"], [120, "Insight crystal, WIS (unconfirmed)"], [122, "Finesse crystal, DEX (unconfirmed)"],
  [123, "Fortune crystal, LUC (unconfirmed)"], [0xc8, "Vendor, bank or warehouse rune"], [216, "Prevents EXP gain"], [220, "Teleport to Boltagate Keep"], [243, "Raid summon (unconfirmed); Chinese Episode 8: firecracker against a festival monster"],
  [244, "Teleport rune for some maps (unconfirmed)"], [245, "Teleport rune for goddess maps (unconfirmed); Chinese Episode 8: reputation"],
];

/** The types the server counts as consumables (ps_game_original.exe table 0x581DB8, category 26): one with a skill number and
 *  a level casts that skill (0x472F7E). */
const CASTS = [25, 38, 41, 44, 100, 101, 102, 103];

const UNREAD = "Nothing in the game reads it on this kind of item";
const SERVER = "Read by the server from its own table; the game does not use it";

/** What a column is called on a kind of item that gives it no meaning: a list of several kinds is named by the others. */
const PLAIN = { word24: "Extra value (ReqVg)", range: "Range value", record2a: "Speed value", effect: "Extra value (ReqRec)", record1c: "Extra value (ReqInt)" };
export const isPlain = (label: string): boolean => Object.values(PLAIN).includes(label);

/** The field stored in a column whose meaning depends on the item. */
function byKind(get: Get) {
  const type = itemType(get);
  const kind = itemKind(type, get.episode8);
  const special = Number(get(["special"]) ?? 0);
  const lapis = kind === "Lapis", lapisia = kind === "Lapisia", mount = kind === "Mount", weapon = kind === "Weapon", casts = CASTS.includes(type);
  // ps_game_original.exe (2011): its item-use switch (0x473163) has no case above 0x4A, and its enchant (0x46CBA0) reads only
  // ReqVg. Later clients prove the meaning: 0x66 ps0032 0x43A4E4; 0x68 ps0032 0x5FED60; a lapisia's values: Chinese Episode 8 texts.
  const addOn = ({ label, hint, ...f }: Partial<Field>): Partial<Field> => ({ label, hint: `${hint}. The 2011 server does not read it`, ...f });
  const word24: Partial<Field> =
    lapis || lapisia ? { label: "A failure can break the item", control: "flag" }
    : special === 0x24 ? { label: "Linking success", unit: "%", hint: "Of the usual chance: 110 is 1.1 times it" }
    : special === 0x45 ? { label: "Linking success", unit: "%", hint: "The server does not read it: a perfect hammer always succeeds" }
    : special === 0x3a ? { label: "Extraction success", unit: "%" }
    : special === 0x25 || special === 0x71 ? { label: "Resurrection kind", hint: "0 is the first kind, any other number the second" }
    : special === 0x66 || special === 0x6a ? addOn({ label: "Adds to the success", unit: "%", hint: "Added to the chance: 5 makes 30% into 35%" })
    : special === 0x68 ? addOn({ label: "Gatekeeper", hint: "Type ID of the gatekeeper (NPC type 2) whose places it offers" })
    : special === 0x2a ? { label: "Box contents", hint: "Below 1000: a list that gives one item. From 1000: a list where each item has its own chance. Both are the server's" }
    : special === 0x2b ? { label: "Honor", hint: SERVER }
    : special === 0x49 ? { label: "Monster group", hint: SERVER }
    : kind === "Upper armor" ? { label: "Cape cloth", hint: "1 to 8: how a cape moves over this armor" }
    : { label: PLAIN.word24, hint: UNREAD };
  const record27: Partial<Field> =
    mount ? { label: "Wait after dismounting", unit: "s" }
    : lapisia ? { label: "Enchant cost grade", hint: "30 to 40 and 96 to 100 set the price" }
    : lapis ? { label: "Lapis grade" }
    : { label: "Cooldown", options: COOLDOWNS, hint: "7 to 9: 3, 4, 5 min in Episodes 4 to 6; late Episode 8 makes 7 50 min. The 2011 server has none" };
  const range: Partial<Field> =
    weapon ? { label: "Reach" }
    : lapisia ? addOn({ label: "From enchant level", hint: "0: no lower limit" })
    : casts ? { label: "Skill it casts", hint: "A skill's number; 0 is none. 199 means it works while busy" }
    : { label: PLAIN.range, hint: "On a consumable 199 means it works while busy" };
  const record2a: Partial<Field> =
    weapon ? { label: "Attack speed", options: SPEEDS.map((n, i): Option => [i, n]) }
    : lapisia ? addOn({ label: "Below enchant level", hint: "0: no upper limit" })
    : mount ? { label: "Summon time", unit: "s", hint: "0: the usual 5 s (3 s from Ultimate mode)" }
    : lapis ? { label: "Adds attack speed" }
    : casts ? { label: "Skill level", hint: "0: it casts no skill" }
    : { label: PLAIN.record2a, hint: UNREAD };
  const field = (at: Place[], f: Partial<Field>): Field => ({ label: "", at, ...f });
  const specials = lapis ? LAPIS_SPECIALS : kind === "Pet" ? PET_SPECIALS : mount ? MOUNT_SPECIALS : SPECIALS;
  return {
    specials, type, kind, lapis, lapisia, mount, weapon,
    word24: field(both("word24", 30, 2), word24),
    record27: field(both("record27", 33), record27),
    range: field(both("attack_range", 34, 2), range),
    record2a: field(both("record2a", 36), record2a),
    effect: field(both("weapon_effect", 20, 2), weapon ? { label: "Glow effect", hint: "A group of Weapon.Seff; 0 is none" } : type === 42 ? { label: "Rider bone" }
      : lapisia ? addOn({ label: "Enchant success", hint: "10,000 is 100%; 0 is the usual chance" }) : { label: PLAIN.effect, hint: UNREAD }),
    record1c: field(both("record1c", 22, 2), lapis ? { label: "Lowest item level" } : type === 42 ? { label: "Passenger bone" } : { label: PLAIN.record1c, hint: UNREAD }),
    // ps_game_original.exe rolls 0 to this number for each stat (0x4D2BD7) and adds HP, SP and MP times 100 (0x461B2B).
    record1e: field(both("record1e", 24, 2), lapisia ? { label: "Levels in the failure text" } : { label: "Highest random stat", hint: "HP, SP and MP get 100 times the number. Read by the server from its own table" }),
  };
}

export function itemForm(get: Get): Group[] {
  const k = byKind(get);
  const gem = k.lapis || k.lapisia;
  const wing = [121, 221].includes(itemCategory(itemType(get)));
  const req: Place[][] = [both("required_level", 4, 2), both("family", 6), ...CLASSES.map((_, i) => nth("jobs", i, 7 + i)), both("mode", 13), both("record16", 16, 2)];
  const stat = (label: string, byte: number): Field => ({ label, at: [rec(byte, 2)] });
  const vital = (label: string, i: number): Field => ({ label, at: nth("restore", i, 50 + 2 * i, 2) });
  // A class's button says the name the item's faction has for it; an item of both says the Alliance's (asked, it says both).
  const fury = ["3", "4", "5"].includes(readPlace(req[1]![0]!, get) ?? readPlace(req[1]![1]!, get) ?? "");
  const quest = k.kind === "Quest item";
  const endurance: Field = { label: quest ? "Drop chance" : "Endurance", at: both("quality", 40, 2), ...(quest && { unit: "%", hint: "How often a monster that has it drops it" }) };
  // The groups and their order are Direction D v31's (General, Requirements, Combat, Stat bonuses, Economy & sockets,
  // Appearance); what the game's items hold beyond the reference's sample has its place in them, or a group after them.
  const groups: Group[] = [
    {
      name: "General",
      fields: [
        { label: "Name", at: [["name"], ["name_text"]] },
        { label: "Description", at: [["description"]], control: "long", material: ["record20"] },
      ],
    },
    gem
      ? {
          name: "Fits",
          fields: [
            ...req.map((at, i): Field => ({ label: FITS[i]!, at, control: "flag", set: "Fits" })),
            // Off, the game refuses wings: ps0032 0x4D17E0 and 0x59F510; EP6.4 0x46D99A, 0x4A7F22, 0x500D87. Episode 4's and 5's items
            // have no such byte, and an index does not tell those clients from Episode 6's: shown for Episode 8 alone.
            ...(!get.episode8 ? [] : [{ label: "Wings", at: [rec(96)], control: "flag", set: "Fits" } satisfies Field]),
          ],
        }
      : {
          name: "Requirements",
          fields: [
            { label: "Required level", at: req[0]!, hint: "0: no requirement" },
            { label: "Faction", at: req[1]!, options: FACTIONS },
            { label: "Lowest mode", at: req[8]!, options: MODES },
            ...CLASSES.map((label, i): Field => ({ label, short: label.split(" / ")[fury ? 1 : 0], at: req[2 + i]!, control: "flag", set: "Classes" })),
          ],
        },
    {
      name: "Combat",
      fields: [
        // The game stores the lowest attack and how far the highest is above it (the spread, record bytes 44-45): the
        // two are shown as the tooltip says them, and a change of the lowest leaves the highest where it is.
        { label: "Min attack", at: [rec(42, 2)], holds: { at: [rec(44, 2)], name: "Max attack" }, asStored: { label: "Min attack", hint: "The lowest attack" }, hint: "The lowest attack. The highest stays where it is: the item stores how far it is above this one" },
        { label: "Max attack", at: [rec(44, 2)], over: { at: [rec(42, 2)], name: "Min attack" }, asStored: { label: "Attack spread", hint: "Highest attack = lowest attack + spread" }, hint: "The highest attack. The item stores it as its spread: how far it is above the lowest" },
        ...(k.weapon ? [k.record2a, k.range] : []),
        ...(quest ? [] : [endurance]),
        stat("Defense", 46),
        stat("Resistance", 48),
        { label: "Absorption", at: [rec(69)] },
        { label: "Moves faster", at: [rec(68)], hint: "The tooltip shows no number" },
        { label: "Element", at: [rec(37)], options: ELEMENTS },
        ...(k.kind === "Pet" ? [{ label: "Critical damage", at: [rec(96)], unit: "%",
          // ps0032 0x497680, 0x4E1A00; EP6.4 0x55E7C6-0x55E830, 0x4BB1CB.
          hint: "The game does not read it: a pet's critical damage comes from ItemAddOptionData.xml" }] : []),
      ],
    },
    {
      name: k.kind === "Consumable" ? "Restores and bonuses" : "Stat bonuses",
      fields: [
        vital("HP", 0), vital("SP", 1), vital("MP", 2),
        ...["STR", "DEX", "REC", "INT", "WIS", "LUC"].map((n, i) => stat(n, 56 + 2 * i)),
      ],
    },
    {
      name: "Economy & sockets",
      fields: [
        { label: gem ? "Slots it takes" : "Lapis slots", at: both("slots", 39), hint: gem ? undefined : "Six at most are shown" },
        { label: "Purchasing price", at: both("record4c", 70, 4), unit: "gold" },
        { label: "Selling price", at: both("record50", 74, 4), unit: "gold" },
        { label: "Stack", at: both("stack_maximum", 83) },
        { label: "Trade", at: both("record26", 32), options: [[0, "Tradeable"], [1, "Account bound"], [2, "Character bound"]], hint: "The games and the old server treat 1 and 2 alike: no trade, guild warehouse or auction" },
        { label: "Enchant material", at: both("record20", 26, 4), hint: "Item type x 1000 + id, five digits (types 10 to 99); 0 is none", zero: "none", warn: notConsumable },
        { label: "Random stats", at: [rec(82)], hint: SERVER },
        k.record1e,
        ...(k.lapisia ? [k.effect] : []), ...(gem ? [k.record1c, k.word24, k.record27, k.range, k.record2a] : []),
      ],
    },
    {
      name: "Appearance",
      fields: [
        { label: "Icon", at: both("icon", 3), control: "icon" },
        // A wing draws the monster template of record bytes 114-115 (looks.rs `item_look`), so its Model picker is those bytes.
        wing
          ? { label: "Model", at: [rec(114, 2)], control: "model", hint: "A monster template: a wing of level 1000, or any monster" }
          : { label: "Model", at: both("model", 2), control: "model" },
        { label: "Name color", at: [["record18"], ["stroke"], rec(18, 2)], control: "color" },
        ...(k.weapon ? [k.effect] : []),
      ],
    },
    {
      name: "Use",
      fields: [
        { label: "Effect", at: both("special", 38), options: k.specials }, ...(gem ? [] : [k.record27, k.word24, ...(k.weapon ? [] : [k.range, k.record2a])]),
        { label: "Lasts", at: both("record5c", 84, 4), unit: "s", hint: "0: not timed. 86,400 is one day" },
        { label: "Duration text", at: [rec(88)], options: [[0, "None"], [1, "Unexpandable"], [2, "Expandable"]], hint: "A timed item needs one" },
        { label: "Use limit", at: both("record69", 97), options: [[0, "None"], [1, "Character level"], [2, "Kill points"]], hint: "Any limit also stops trading" },
      ],
    },
    {
      name: "Sets and drops",
      fields: [
        // The wait: ps_game_original.exe 0x4D5ED4 and 0x4D65C0. The set: Chinese Episode 8's items and its DBSetItemText (33 to 46).
        { label: "Item set", at: [rec(80, 2)], hint: "A set's number in late Episode 8; 0 is none. The 2011 server reads 1 to 6 as the wait between two drops of it: about 24 min, 4, 8, 12, 24 or 72 hours" },
        { label: "Drop group", at: both("record54", 78, 2), hint: k.lapis ? "From 36 on, combining needs a material" : SERVER },
        ...(quest ? [endurance] : []),
      ],
    },
  ];
  if (k.mount || k.kind === "Wings")
    groups.push({
      name: k.kind,
      fields: k.mount
        ? [
            { label: "Vehicle kind", at: [rec(118, 4)], options: [[0, "0"], [1, "1"], [2, "2"], [3, "3"]] },
            { label: "Riding", at: [rec(126, 4)], options: [[1, "One rider"], [2, "Second seat"]] },
            // EP6 0x41D75E, ps0032 0x43EE83: 7 to 17 for 0 to 10.
            { label: "Speed", at: [rec(130, 4)], hint: "The rider moves 7 + this many units a second; above 10 it counts as 0" },
            { label: "Seat row", at: [rec(89)] },
            { label: "Size", at: [rec(92)], options: ["100%", "20%", "40%", "60%", "80%", "50%", "120%", "140%", "160%", "180%", "150%"].map((n, i): Option => [i, n]) },
            ...(k.type === 42 ? [k.effect, k.record1c] : []),
          ]
        : [{ label: "Model number", at: both("model", 2), hint: "Not read by the game for a wing: its look is the Model above" }],
    });
  if (k.kind === "Weapon skin")
    groups.push({
      name: k.kind,
      fields: [{ label: "Skin", at: [rec(114, 4)], hint: "Its rows of DBWeaponSkinData give the model drawn on each kind of weapon; 0 is none" }],
    });
  const shown = new Set(groups.flatMap((g) => g.fields.flatMap((f) => f.at.map((p) => JSON.stringify(p)))));
  const inside: Field[] = [
    { label: "Required STR", at: req[9]!, hint: "The game does not test it when the item is put on" },
    k.effect, k.record1c,
    { label: "Type byte", at: both("record08", 15), hint: "Keep it equal to the item's type" },
    { label: "Id byte", at: both("record09", 1), hint: "Keep it equal to the item's id" },
  ];
  groups.push({ name: "Inside values", folded: true, fields: inside.filter((f) => !shown.has(JSON.stringify(f.at[0]))) });
  return groups;
}
