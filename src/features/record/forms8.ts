// The forms of Episode 8's small tables and of the priests' texts, by the row's schema type, as forms.ts has the others.
// Every name is from the rules of the client's own loader (tables/ep8_sigils.rs: the client of 2026, loader 0x14005A250,
// effect rows 0x140049A90, weapon skins 0x140059640; tables/rules.rs for the transformed weapons), which say what a
// number is for and which numbers the game takes. A number those rules do not name stays a number. A sigil effect's five
// values mean another thing for each kind: the form names the ones its kind reads and keeps the rest reachable under
// "Not read for this kind". Pure: no React.

import type { Field, Get, Group, Option } from "./form.ts";

const f = (label: string, key: string, more?: Partial<Field>): Field => ({ label, at: [[key]], ...more });
const names = (list: string[], from = 0): Option[] => list.map((n, i) => [i + from, n]);

const HOSTS: Option[] = [[1, "An earring"], [2, "A weapon skin"]];
const sigil = (): Group[] => [
  {
    name: "Sigil",
    fields: [
      f("Sigil", "sigil", { range: [1, 255], hint: "The type id of its item of type 140; each sigil once" }),
      f("Goes into", "host", { options: HOSTS, hint: "A weapon skin is an item of type 201 to 215" }),
      f("Unique", "unique", { control: "flag", hint: "Marked unique in its tooltip" }),
    ],
  },
  {
    name: "Family",
    fields: [
      f("Family", "family", { hint: "The family whose set bonus the sigil effects give (owner: a family); 0 for none" }),
      f("Family's name", "familyname", { unit: "text id", hint: "0 shows \"family\" and its number in the tooltip" }),
    ],
  },
];

export const SIGIL_OWNERS: readonly Option[] = [[1, "One sigil"], [2, "A family (set bonus)"]];
export const SIGIL_WHEN: readonly Option[] = [
  [0, "Always"], [1, "By the wearer's HP"], [2, "For a time after a kill"], [5, "By the target's HP"], [6, "By the target's HP"],
];
export const SIGIL_KINDS: readonly Option[] = names(["Ability", "Property", "Proc", "Empowered hit", "Poison", "Streak"], 1);
const PROPERTIES: Option[] = [[4, "Lifesteal"], [5, "Reflect"]];
const TRIGGERS: Option[] = [[1, "On a hit"], [3, "On a kill"]];
const CHANCE: Partial<Field> = { unit: "of 10000", range: [1, 10000] };
const COOLDOWN: Partial<Field> = { unit: "ms" };
const P = ["p1", "p2", "p3", "p4", "p5"] as const;

/** The values a kind reads, by their column; the others are not read for it. */
function kindFields(kind: string, abilities: readonly Option[]): Partial<Record<(typeof P)[number], Field>> {
  switch (kind) {
    case "1": return { p1: f("Stat", "p1", { options: abilities, hint: "The numbers a skill's ability has; the game takes 1-31, 35-39, 43, 45-49, 73-78, 87 and 88" }), p2: f("Value", "p2", { hint: "Not 0" }) };
    case "2": return { p1: f("Property", "p1", { options: PROPERTIES, range: [1, 10] }), p2: f("Value", "p2", { hint: "Not 0" }) };
    case "3": return {
      p1: f("Trigger", "p1", { options: TRIGGERS, range: [1, 3] }), p2: f("Skill", "p2"), p3: f("Skill level", "p3", { hint: "1 to 15, or 100" }),
      p4: f("Chance", "p4", CHANCE), p5: f("Cooldown", "p5", COOLDOWN),
    };
    case "4": return { p1: f("Mode", "p1", { hint: "1" }), p2: f("Percent", "p2", { unit: "%", hint: "Above 0" }), p4: f("Chance", "p4", CHANCE), p5: f("Cooldown", "p5", COOLDOWN) };
    case "5": return {
      p1: f("Monster skill", "p1", { hint: "Cast at level 100" }), p2: f("Percent", "p2", { unit: "%", range: [1, 1000] }), p3: f("Third value", "p3", { hint: "0" }),
      p4: f("Chance", "p4", CHANCE), p5: f("Cooldown", "p5", COOLDOWN),
    };
    case "6": return { p1: f("Hits", "p1", { range: [2, 50] }), p2: f("Percent", "p2", { unit: "%", hint: "Above 0" }), p3: f("Lasts", "p3", { unit: "s", range: [1, 3600] }) };
    default: return {};
  }
}

/** `abilities`: the names of a skill's abilities (forms.ts `BONUS`), which an effect of the kind Ability takes its stat from. */
export const sigilEffect = (abilities: readonly Option[]) => (get: Get): Group[] => {
  const family = get(["owner"]) === "2";
  const when = get(["cond"]) ?? "0";
  const read = kindFields(get(["kind"]) ?? "", abilities);
  const rest = P.filter((p) => !read[p]).map((p) => f(`Value ${p.slice(1)}`, p));
  return [
    {
      name: "Belongs to",
      fields: [
        f("Effect", "id", { hint: "Above 0, each once" }),
        f("Owner", "owner", { options: SIGIL_OWNERS }),
        f(family ? "Family" : "Sigil", "ownerid", { hint: family ? "The family of the sigils (DBSigilData)" : "1 to 255, with a row of its own in DBSigilData" }),
        f("Sigils worn", "count", { range: [0, 18], hint: "A family's bonus: how many of its sigils must be worn, 1 to 18. One sigil's effect: 0" }),
      ],
    },
    {
      name: "When",
      fields: [
        f("When", "cond", { options: SIGIL_WHEN, range: [0, 6], hint: "3 and 4 take no value" }),
        f(when === "2" ? "Seconds after the kill" : "HP percent", "condvalue", { hint: "By HP: 1 to 99. After a kill: 1 to 3600 seconds" }),
        f("After-kill text", "condvalue2", { range: [0, 2], hint: "After a kill: which of the three texts" }),
      ],
    },
    { name: "What it gives", fields: [f("Kind", "kind", { options: SIGIL_KINDS, range: [1, 6] }), ...P.flatMap((p) => (read[p] ? [read[p]] : []))] },
    ...(rest.length ? [{ name: "Not read for this kind", folded: true, fields: rest }] : []),
  ];
};

const named = (options: readonly Option[], text: string): string => options.find(([n]) => String(n) === text)?.[1] ?? text;

/** A sigil effect in one line: whose it is, when, and what it gives. */
export function sigilEffectWords(get: Get, abilities: readonly Option[]): string {
  const at = (key: string) => get([key]) ?? "0";
  const whose = at("owner") === "2" ? `Family ${at("ownerid")}, with ${at("count")} worn` : `Sigil ${at("ownerid")}`;
  const when = { "0": "always", "1": `by the wearer's HP (${at("condvalue")}%)`, "2": `for ${at("condvalue")} s after a kill`, "5": `by the target's HP (${at("condvalue")}%)`, "6": `by the target's HP (${at("condvalue")}%)` }[at("cond")] ?? `when ${at("cond")}`;
  const chance = `${Number(at("p4")) / 100}% chance, ${at("p5")} ms apart`;
  const gives = {
    "1": `${named(abilities, at("p1"))} ${Number(at("p2")) < 0 ? "" : "+"}${at("p2")}`,
    "2": `${named(PROPERTIES, at("p1"))} ${at("p2")}`,
    "3": `casts skill ${at("p2")} level ${at("p3")} ${named(TRIGGERS, at("p1")).toLowerCase()}, ${chance}`,
    "4": `a hit of ${at("p2")}%, ${chance}`,
    "5": `poison by monster skill ${at("p1")}, ${at("p2")}%, ${chance}`,
    "6": `${at("p2")}% after ${at("p1")} hits, for ${at("p3")} s`,
  }[at("kind")] ?? `kind ${at("kind")}`;
  return `${whose}; ${when}; ${gives}`;
}

/** The item types a weapon skin is drawn on: the weapons 1 to 15, and the shields 19 and 34. */
const drawnOn = (weapons: readonly string[]): Option[] => [...weapons.slice(0, 15).map((n, i): Option => [i + 1, n]), [19, "Shield"], [34, "Shield"]];
const MODELS = (hint?: string): Field[] => [f("Model the Alliance of Light sees", "weapon", hint ? { hint } : {}), f("Model the Union of Fury sees", "weapon1", hint ? { hint } : {})];

/** `weapons`: the names of the weapon item types 1 to 15, in order (item.ts `WEAPONS`). */
export const weaponSkin = (weapons: readonly string[]) => (): Group[] => [
  {
    name: "Skin",
    fields: [
      f("Skin", "skin", { hint: "The skin number its item holds (item types 201 to 215, 219, 234); above 0" }),
      f("Drawn on", "type", { options: drawnOn(weapons), hint: "The weapon's item type. One row for each skin and type" }),
    ],
  },
  { name: "Models", fields: MODELS("0 keeps the weapon's own") },
];

// The game asks this table for a shield's type (19, 34) like a weapon's (the client of 2026, 0x140074E50).
export const transformWeapon = (weapons: readonly string[]) => (): Group[] => [
  { name: "Weapon", fields: [f("Weapon's item type", "type", { options: drawnOn(weapons), hint: "Of a transformed character's weapon or shield, by its base type. The last row of a type counts" })] },
  { name: "Models", fields: MODELS() },
];

/** The priests' texts: the studio's own reading of a file no client is known to read (sdata/priest_talk.rs). */
const priestTalk = (): Group[] => [
  { name: "Entry", note: "No reader of this file is known: the game client has none. The names here are the studio's.", fields: [f("Section", "section"), f("Value", "value")] },
  { name: "Texts", fields: [f("Alliance of Light", "light_text", { control: "long" }), f("Union of Fury", "fury_text", { control: "long" })] },
];

export const forms8 = (abilities: readonly Option[], weapons: readonly string[]): Record<string, (get: Get) => Group[]> => ({
  Sigil: sigil,
  SigilEffect: sigilEffect(abilities),
  WeaponSkin: weaponSkin(weapons),
  TransformWeaponModel: transformWeapon(weapons),
  PriestTalk: priestTalk,
});
