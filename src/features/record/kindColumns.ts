// The columns of the item list that matter for each kind of item, and their order; what each one means is the form's
// (item.ts), never said here. Pure: no React.

import { itemKind } from "./item.ts";

/** One order for every kind: what the item is, who may use it (what a lapis fits), what it does, its trade, its look. */
const ORDER = (
  "type type_id item_id required_level family jobs mode record16 special record27 word24 attack attack_spread attack_range record2a cast_time defense resistance absorption element restore str dex rec int wis luc " +
  "slots quality record1c weapon_effect record20 random_stats record1e set_id record4c record50 stack_maximum record26 record5c arg10 model description"
).split(" ");
const ALWAYS = "type type_id item_id record26", WHO = "required_level family jobs mode", STATS = "str dex rec int wis luc", PRICE = "record4c record50 stack_maximum";
const FIGHT = "attack attack_spread defense resistance", RANDOM = "random_stats record1e";
const WORN = `${WHO} defense resistance absorption element restore ${STATS} slots quality record20 ${RANDOM} set_id ${PRICE} model`;
const JEWEL = `${WHO} ${FIGHT} absorption restore ${STATS} slots ${RANDOM} set_id ${PRICE}`;
const GEM = `${WHO} record16 special slots attack_range record27 word24 ${PRICE}`;
const COSMETIC = `record5c model ${PRICE}`;
const BY_KIND: Record<string, string> = {
  Weapon: `${WHO} attack attack_spread record2a attack_range element restore ${STATS} slots quality weapon_effect record20 ${RANDOM} set_id ${PRICE} model`,
  ...Object.fromEntries(["Helmet", "Lower armor", "Shield", "Gloves", "Boots"].map((k) => [k, WORN])),
  "Upper armor": `${WORN} word24`,
  ...Object.fromEntries(["Ring", "Necklace", "Bracelet"].map((k) => [k, JEWEL])),
  Cloak: `${WHO} defense resistance restore ${STATS} slots ${RANDOM} set_id ${PRICE} model`,
  Lapis: `${GEM} ${FIGHT} element record2a restore ${STATS} record1c`,
  Lapisia: `${GEM} record2a weapon_effect`,
  Mount: `${WHO} special record27 record2a cast_time weapon_effect record1c record5c model ${PRICE}`,
  Pet: `required_level special restore ${STATS} ${RANDOM} ${COSMETIC}`,
  Wings: `required_level family jobs defense resistance ${STATS} ${RANDOM} ${COSMETIC}`,
  Costume: `required_level family jobs ${STATS} ${RANDOM} ${COSMETIC}`,
  Consumable: `required_level family jobs special restore record27 word24 attack_range record2a cast_time ${PRICE} description`,
  "Quest item": "quality stack_maximum description",
  // What the newer Episode 8 client's 14 sigils and 112 weapon skins hold.
  Sigil: `slots ${PRICE}`,
  "Weapon skin": `${WHO} slots arg10 ${PRICE}`,
};

/** The columns that matter for items of these types, in order. Null: one of the types is of no kind with columns of its
 *  own, so every column matters. */
export function kindColumns(types: readonly number[]): string[] | null {
  // The types Episode 8 alone counts as kinds are of no list of another client's (quick.ts KINDS).
  const kinds = [...new Set(types.map((t) => BY_KIND[itemKind(t, true)]))];
  if (kinds.length === 0 || kinds.includes(undefined)) return null;
  const shown = new Set(`${ALWAYS} ${kinds.join(" ")}`.split(" "));
  return ORDER.filter((k) => shown.has(k));
}
