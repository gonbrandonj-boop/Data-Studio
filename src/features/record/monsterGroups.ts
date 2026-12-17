// The server's side of an old client's monster: its stats, rewards, drops, attacks and resistances, always shown. What
// the client's own file holds too is that file's, to edit: an older list's few copies (clientCopies.ts), and all of it in
// Episode 8's. The rest is read from a database or a monsterEx.SData (useMonsterSource.ts) under the path `SERVER`, which
// no table has. Pure: no React.
import type { ColumnView } from "../../lib/api";
import { LOW, MONSTER_COPIES } from "./clientCopies.ts";
import type { Field, Group } from "./form.ts";

/** The first step of a value that is not in the client's file. */
export const SERVER = "the server's";
export const DROPS = "Drops";
const PLACES = [1, 2, 3, 4, 5, 6, 7, 8, 9] as const;
const OTHERS = "Only in DBMonsterData.SData";

const STATS = ["hp", "sp", "mp", "defense", "magic", "dex", "wis", "luc", "ai", "chaserange", "attackspecial3", "attackattrib3", "attackplus3"];
const REWARDS = ["exp", "money1", "money2", "questitemid"];
const ATTACK = ["attackok", "attacktype", "attack", "attackplus", "attackrange", "attacktime", "attackattrib", "attackspecial"];

/** `ex`: the form of a monsterEx.SData's monster (forms.ts), whose labels, choices and hints these are. Each is at the
 *  list's own column; `placed` says which of them a list has. */
export function monsterGroups(ex: Group[]): Group[] {
  const all = new Map(ex.flatMap((g) => g.fields.map((f) => [(f.at[0] as string[])[0]!, f] as const)));
  const pick = (keys: string[]): Field[] => keys.flatMap((key) => {
    const f = MONSTER_COPIES[key] ?? all.get(key);
    return f ? [f] : [];
  });
  const named = (label: string, fields: Field[]) => fields.map((f, i) => ({ ...f, label: `${label} ${i + 1}` }));
  // Three columns of attack 3 hold the respawn time, the side and the obelisk mark: they are among the stats.
  const third = ["attackok", "attacktype", "attack", "attackrange", "attacktime"].map((key) => `${key}3`);
  return [
    { name: "Stats", fields: pick(STATS) },
    { name: "Rewards", fields: pick(REWARDS) },
    { name: DROPS, fields: pick(PLACES.flatMap((n) => [`grade${n}`, `rate${n}`])) },
    { name: "Attack 1", fields: pick(ATTACK.map((key) => `${key}1`)) },
    { name: "Attack 2", fields: pick(ATTACK.map((key) => `${key}2`)) },
    { name: "Attack 3", fields: pick(third) },
    {
      name: "Resistances",
      note: "1: skills with this condition never hit it. The last six are skills by number that never do; 0 is none.",
      fields: [...pick(Array.from({ length: 15 }, (_, i) => `resiststate${i + 1}`)), ...named("Skill", pick([1, 2, 3, 4, 5, 6].map((n) => `resistskill${n}`)))].map(({ hint: _, ...f }) => f),
    },
  ];
}

/** The columns of an Episode 8 file no server's table is known to have (`FromServer.others`). */
export const otherColumns = (others: string[]): Group[] =>
  others.length === 0 ? [] : [{
    name: OTHERS,
    note: "These columns are in the file and in no server's table the studio knows. They have the file's own names, as what they do is not known.",
    fields: others.map((key) => ({ label: key.replace(/^questitem(?=\d$)/, "Quest item "), at: [[key]] })),
  }];

/** ps_game_original.exe 0x4BAAA5 and 0x4BABB4, by the place. It has nine: a place past them has no known scale. */
export const rateHint = (n: number): string | undefined => (n > PLACES.length ? undefined : n < 7 ? "Times in 100" : "Times in 1,000,000");

const DROP = /^(grade|rate)(\d+)$/;
type Columns = Pick<ColumnView, "key" | "ty">[];

/** Whether a field is the source's, not the list's own. */
export const ofSource = (f: Field): boolean => (f.at[0] as string[])[0] === SERVER;

/** A monster's groups for a list with `columns`: a value the list has is its own, to edit, and any other is the
 *  source's, under `SERVER`. The groups of the server's side take their columns out of the form's "Other values". */
export function placed(groups: Group[], columns: Columns, others: string[] = []): Group[] {
  const types = new Map(columns.map((c) => [c.key, c.ty]));
  const ofServer = new Map(Object.entries(MONSTER_COPIES).map(([key, f]) => [f, key]));
  const place = (f: Field): Field => {
    const key = String((f.at[0] as string[])[0]), type = types.get(key);
    if (type === undefined) return { ...f, ...(ofServer.has(f) && { hint: undefined }), at: [[SERVER, ofServer.get(f) ?? key]] };
    return f.hint === LOW && type !== "ubyte" ? { ...f, hint: "A monster skill's number; 0 is a plain hit" } : f;
  };
  const more = otherColumns(others);
  const taken = (f: Field) => others.includes(String((f.at[0] as string[])[0])) || DROP.test(String((f.at[0] as string[])[0]));
  return [
    ...groups.map((g) => ({ ...g, fields: SERVER_GROUPS.has(g.name) ? g.fields.map(place) : g.fields.filter((f) => !taken(f)) })).filter((g) => g.fields.length > 0),
    ...more.map((g) => ({ ...g, fields: g.fields.map(place) })),
  ];
}

/** One drop place's two fields, in the list or the source as `group`, the first nine, is. */
export function dropFields(group: Group, n: number): [Field, Field] {
  const [grade, rate] = group.fields as [Field, Field];
  const at = (f: Field, key: string): Field => ({ ...f, at: [[...(f.at[0] as string[]).slice(0, -1), key]] });
  return [{ ...at(grade, `grade${n}`), label: `Grade ${n}`, control: undefined }, { ...at(rate, `rate${n}`), label: `Rate ${n}`, hint: rateHint(n) }];
}

/** The drop places to list: a server's nine, and those past them that hold something, or all when `all`. `keys`: the
 *  columns there are, `text` what each holds, with and without what is typed. `last`: the last place there is. */
export function dropPlaces(keys: string[], text: (key: string) => (string | null | undefined)[], all = false): { places: number[]; last: number } {
  const numbers = [...new Set(keys.flatMap((key) => DROP.exec(key)?.[2] ?? []).map(Number))].sort((a, b) => a - b);
  const filled = (n: number) => [...text(`grade${n}`), ...text(`rate${n}`)].some((v) => v && v !== "0");
  return { places: [...PLACES, ...numbers.filter((n) => n > PLACES.length && (all || filled(n)))], last: Math.max(PLACES.length, ...numbers) };
}

export const SERVER_GROUPS: ReadonlySet<string> = new Set([...monsterGroups([]).map((g) => g.name), OTHERS]);
