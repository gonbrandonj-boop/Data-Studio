// The forms of Npc\GuildHouse.SData's three lists: its prices, its 36 service levels and its 24 NPCs. The fields and
// what they are called are those of the public Parsec library, which reads this file
// (github.com/matigramirez/Parsec, src/Parsec/Shaiya/GuildHouse); the game's own reader was not read for them, and
// each form says so. What that library does not explain stays under its own name. The two NPC types named are the ones
// the server's GuildHouse.ini lists (npc_ini.rs). Pure: no React.

import type { Field, Get, Group, Option } from "./form.ts";

const f = (label: string, key: string, more?: Partial<Field>): Field => ({ label, at: [[key]], ...more });

const FROM = "The names are those of the public Parsec library, which reads this file. The game's own reader was not read for them.";

/** The NPC types the server's GuildHouse.ini names; a service of another type keeps its number. */
export const GUILD_NPC_TYPES: readonly Option[] = [[1, "Merchant"], [2, "Gate keeper"]];

const prices = (): Group[] => [
  {
    name: "Prices",
    note: FROM,
    fields: [
      f("House price", "house_price"),
      f("Service price", "service_price"),
      f("First number", "unknown", { hint: "The file begins with it; what reads it is not known" }),
    ],
  },
];

const service = (): Group[] => [
  {
    name: "Service",
    note: FROM,
    fields: [
      f("NPC type", "kind", { options: GUILD_NPC_TYPES, hint: "The server's GuildHouse.ini has merchants as type 1 and gate keepers as type 2" }),
      f("Group", "group"),
      f("Level", "level", { hint: "A service has one row for each of its levels" }),
      f("Name", "text", { unit: "text id", hint: "The number of a line of the client's messages" }),
      f("Icon", "icon"),
    ],
  },
  {
    name: "Cost",
    fields: [
      f("Upgrade price", "upgrade_price", { hint: "UpPrice in the library" }),
      f("Service price", "service_price"),
      f("Lowest rank", "min_rank", { hint: "MinRank in the library" }),
    ],
  },
  {
    name: "What the level gives",
    fields: [
      f("Price rate", "price_rate", { hint: "PriceRate in the library" }),
      f("Mix percent rate", "mix_percent", { hint: "RapiceMixPercentRate in the library" }),
      f("Mix decrease rate", "mix_decrease", { hint: "RapiceMixDecreRate in the library" }),
    ],
  },
];

const npc = (): Group[] => [
  { name: "NPC", note: FROM, fields: [f("NPC", "npc", { hint: "An NPC's id. The server's GuildHouse.ini names the same NPCs for each faction" })] },
];

export const guildForms: Record<string, (get: Get) => Group[]> = { GuildHousePrices: prices, GuildHouseService: service, GuildHouseNpc: npc };

/** A service level in one line: its NPC type by name when it has one, its group when it has one, and its level. */
export function guildServiceWords(get: Get): string {
  const at = (key: string) => get([key]) ?? "0";
  const type = GUILD_NPC_TYPES.find(([n]) => String(n) === at("kind"))?.[1] ?? `NPC type ${at("kind")}`;
  return `${type}${at("group") === "0" ? "" : `, group ${at("group")}`}, level ${at("level")}`;
}
