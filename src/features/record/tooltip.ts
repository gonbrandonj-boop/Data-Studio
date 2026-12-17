// An item's tooltip as the game draws it in a shop, for a
// character every item suits (no red warning, enough gold). It reads the 134-byte record, as the game does; a shorter
// record shows the few columns the game falls back to. The texts are the game's sysmsg strings, its
// spelling included. Pure: no React.

import type { Step } from "../../lib/api";
import { readPlace, type Get } from "./form.ts";
import { FITS, itemCategory, itemType, NAME_COLORS } from "./item.ts";

export interface Tooltip {
  name: string;
  color: string;
  lines: { text: string; color: string }[];
  description: string;
  slots: number;
}

const WHITE = "#ffffff", YELLOW = "#ffff00";
const SPEED = ["no attack-speed", ...["extremely slow", "very slow", "slow", "a bit slow", "normal", "a bit fast", "fast", "very fast", "extremely fast"].map((s) => `attacking-speed ${s}`)];
/** ItemMoneyColor :376, by the length of the grouped number. */
const MONEY: Record<number, string> = { 5: "#80ffff", 6: "#0080ff", 7: "#00ff40", 9: "#ffff00", 10: "#ff8000", 11: "#ff00ff", 13: "#8000ff" };
/** The element's number / 4 in Roman digits; the form offers I and II. */
const roman = (n: number): string => (n < 4 ? "I".repeat(n) : String(n));

/** A code in braces, {c5} and {/c}, is not drawn; one left open ends the text. */
const shownText = (text: string): string => text.replace(/\{(?:[^}]*\}|[^}]+$)/g, "");

/** The game takes a pet's critical damage from ItemAddOptionData.xml, not from here. */
export function itemTooltip(get: Get): Tooltip {
  const full = get(["fixed_record", 97]) !== undefined;
  const at = (byte: number, size: 1 | 2 | 4 = 1) => (full ? Number(readPlace({ list: "fixed_record", byte, size }, get)) : 0);
  const or = (byte: number, size: 1 | 2, column: Step[]) => (full ? at(byte, size) : Number(get(column) ?? 0));
  const type = itemType(get), category = itemCategory(type);
  const lapis = type === 30 || type === 98;
  const lines: Tooltip["lines"] = [];
  const add = (text: string, color = WHITE) => void lines.push({ text, color });

  const level = or(4, 2, ["required_level"]);
  if (lapis) {
    add("Item possible to equip");
    const fits = [level, or(6, 1, ["family"]), ...[0, 1, 2, 3, 4, 5].map((i) => or(7 + i, 1, ["jobs", i])), or(13, 1, ["mode"]), at(16, 2)];
    fits.forEach((on, i) => on && add(FITS[i]!));
  } else if (category >= 1 && category <= 15) {
    add(`attack-power ${at(42, 2)} - ${at(42, 2) + at(44, 2)}`);
    add(SPEED[Math.min(at(36), 9)]!);
  } else {
    if (at(46, 2)) add(`defense-power ${at(46, 2)}`);
    if (at(48, 2)) add(`resistence ${at(48, 2)}`);
  }
  const element = at(37);
  if (element && at(38) !== 0x2e) add(`${["Fire", "Water", "Earth", "Wind"][(element - 1) % 4]} ${roman(Math.floor((element - 1) / 4) + 1)}`, YELLOW);
  const stat = (label: string, byte: number) => at(byte, 2) && add(`${label} +${at(byte, 2)}`, YELLOW);
  if (category !== 25 && category !== 100) ["HP", "SP", "MP"].forEach((n, i) => stat(`max.${n}`, 50 + 2 * i));
  ["STR", "DEX", "REC", "INT", "WIS", "LUC"].forEach((n, i) => stat(n, 56 + 2 * i));
  if (at(68)) add("increase movement speed", YELLOW);
  if (at(69)) add(`damage Absorption ${at(69)}`, YELLOW);
  if (level && !lapis && type !== 95) add(`level ${level}`);
  if (at(70, 4)) {
    const price = String(at(70, 4) | 0).replace(/\B(?=(\d{3})+$)/g, ",");
    add(`Purchasing price : ${price}`, MONEY[price.length]);
  }
  const quality = or(40, 2, ["quality"]);
  const plain = lapis || [27, 28, 29, 95, 99].includes(type);
  if (quality && !plain) add(`endurance : ${quality}/${quality}`);
  const slots = plain || [24, 25, 30, 39, 95, 100].includes(category) ? 0 : or(39, 1, ["slots"]);
  return { name: get(["name_text"]) ?? "", color: NAME_COLORS[at(18)] ?? "#000000", lines, description: shownText(get(["description"]) ?? ""), slots };
}
