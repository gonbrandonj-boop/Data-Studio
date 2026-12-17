// The old server's numbers in an old client's own files: the columns only its tables have (sdata/monster.rs and
// sdata/skill.rs `SERVER_SLOTS`), under the names of the server's forms (forms.ts `serverMob`, `serverSkill`). Pure: no React.
import type { Field, Group, Option } from "./form.ts";

const f = (label: string, key: string, hint?: string): Field => ({ label, at: [[key]], ...(hint && { hint }) });
const three = (label: string, key: string): Field[] => ["HP", "SP", "MP"].map((x) => f(`${label}, ${x}`, `${key}_${x.toLowerCase()}`));

/** Who reads these values: ps_game_original.exe loads its monsters from the database (LoadConstMob 0x4D9DA0). The HP
 *  shown: EP4 puts this copy into the monster it draws (0x546F54), and its target window reads it there (0x4EF0A6, 0x4EF1A7). */
const COPY = "The old server takes these values from its database: a change here changes nothing there. The client's file carries a copy, and what the game does with it is not known for every value.";

export const LOW = "A monster skill's number; 0 is a plain hit. The list holds its low byte: 255 at most";

/** ps_game_original.exe (2011): 1 and 3 seek a target (0x4B4309); in a fight 2, 3 and 5 call others (0x4B423C: same id 0x4B4550,
 *  AI 1 or 3 0x4B4A00, all 0x4B47C0); 4 never chases (0x4B66CC). No code tests 6 to 9. Scripts: 0x4A0CE3, Lua 0x4A0D2B. */
const AI = [
  "Waits until attacked", "Attacks who comes near", "Waits; calls the same monster for help", "Attacks who comes near; calls monsters of AI 1 and 3", "Stands still until attacked",
  "Waits; calls every monster near",
].map((n, i): Option => [i, n]);

/** A monster's, by the server's name for each: monsterGroups.ts puts them between the server's other values. Episode 8's
 *  list has all of those too, each as its own column. */
export const MONSTER_COPIES: Record<string, Field> = {
  hp: f("HP", "hp", "The game shows a monster's full HP from this copy"),
  ai: { ...f("AI", "ai", "6 to 9 act as 0. 10 to 99 run an .ai script of that number, 100 and up a Lua script"), options: AI },
  questitemid: f("Quest item", "questitem", "1 to 1000: id of type 27. 1001 to 2000: type 28. 2001 to 3000: type 29. Above: type 99. 0: none"),
  attacktype1: f("Skill of attack 1", "attacktype1", LOW),
  attacktype2: f("Skill of attack 2", "attacktype2", LOW),
  attacktype3: f("Skill of attack 3", "attacktype3", LOW),
  attackplus3: f("Obelisk", "attackplus3", "Any number but 0: it stands still like an obelisk"),
};

/** `damage` and `overTime`: the named kinds the server's form has (forms.ts). */
export const skillCopies = (damage: Partial<Field>, overTime: Partial<Field>): Group[] => [
  { name: "Damage", note: COPY, fields: [{ ...f("Damage kind", "damage_type"), ...damage }, ...three("Damage", "damage"), ...three("Added damage", "added_damage")] },
  { name: "Damage over time", note: COPY, fields: [{ ...f("Kind over time", "time_damage_type"), ...overTime }, ...three("Over time", "time_damage")] },
  { name: "Healing", note: COPY, fields: [...three("Heals", "heal"), ...three("Heals over time", "periodic_heal")] },
  { name: "Defense and limits", note: COPY, fields: [f("Defense kind", "defense_type"), f("Defense amount", "defense_value"), f("HP limit", "limit_hp")] },
];
