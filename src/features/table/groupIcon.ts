// The icon a group of properties has beside its name (Direction D v31: a tag for General, a checked person for
// Requirements, crossed swords for Combat, rising bars for Stat bonuses, coins for Economy & sockets, a box for
// Appearance). By the group's name, so every type's form has one; a name nothing here knows has the sliders.

import { Binary, Box, ChartNoAxesColumnIncreasing, Coins, Gift, ScrollText, SlidersHorizontal, Sparkles, Swords, Tag, UserRoundCheck, type LucideIcon } from "lucide-react";

const BY_NAME: [RegExp, LucideIcon][] = [
  [/^(general|names?\b)/i, Tag],
  [/require|who can|fits|needs/i, UserRoundCheck],
  [/combat|attack|defen[cs]e|damage|fight/i, Swords],
  [/bonus|stat|restore/i, ChartNoAxesColumnIncreasing],
  [/econom|price|trade|socket|slot|shop|sell/i, Coins],
  [/appearance|look|model|picture/i, Box],
  [/drop|set|reward|loot/i, Gift],
  [/use|effect|cast|skill/i, Sparkles],
  [/text|talk|quest|script/i, ScrollText],
  [/inside|other|identity|raw/i, Binary],
];

export const groupIcon = (name: string): LucideIcon => BY_NAME.find(([re]) => re.test(name))?.[1] ?? SlidersHorizontal;
