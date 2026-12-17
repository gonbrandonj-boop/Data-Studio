// The skill list's tabs and the chips a quick choice sets. Apart from quick.ts, which needs the record
// forms, so the views (in the startup chunk) can open the skill list on Character skills. Pure: types only imported.

import type { Chip } from "./filters.ts";
import type { Choice, Quick } from "./quick.ts";

export const NONZERO = "1..4294967295";

/** The chips choice `c` of quick filter `q` sets: one per condition, each marked `filter:choice`. */
export const chipsOf = (q: Quick, c: Choice): Chip[] =>
  [c, ...(c.and ?? [])].map((x) => ({ key: x.key, op: x.op ?? "in", value: x.value, label: `${q.name}: ${c.name}`, quick: `${q.id}:${c.id}` }));

/** shStudio's skill lists: PersoSkillList ("Toon Skills": the game's skill window lists it),
 *  NoosSkillList and RawSkillList, by level 1's tab and effect. An effect of 0 is under Raw only. */
const EFFECT = { key: "levels[0].type_detail", value: NONZERO };
const CHARACTER: Choice = { id: "character", name: "Character skills", key: "levels[0].type_show", value: "1..4", and: [EFFECT], title: "Character: skills the game's skill window shows (level 1's Tab is 1 to 4 and its Effect is not None)" };
export const SKILL_GROUPS: Quick = {
  id: "group", name: "Kind", as: "tabs",
  choices: [
    CHARACTER,
    { id: "noss", name: "Noss skills", key: "levels[0].type_show", value: "0", and: [EFFECT], title: "Noss: skills the game's skill window never shows (level 1's Tab is 0 and its Effect is not None)" },
  ],
  all: { name: "Raw skills", title: "Raw: every skill, also those whose Effect is None" },
};

/** What the skill list opens on (views.ts `builtinViews`). */
export const skillsDefault = (): Chip[] => chipsOf(SKILL_GROUPS, CHARACTER);
