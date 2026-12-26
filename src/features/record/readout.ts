// The numbers beside an item's tooltip in "Game preview" (Direction D v31's readout: Attack, Speed, Strength, Required
// level, Durability, Lapis slots, each a way to its field). Here each is one of the row's own fields as its form
// holds it (item.ts), under the form's own name, and only where the row has it: an armor says its defense where the
// reference's sword says its attack, and each bonus the row gives is said, not Strength alone. Pure: no React.

import type { Field } from "./form.ts";

export interface Tile {
  label: string;
  value: string;
  /** The field a press goes to, by its label in the form. */
  part: string;
  /** What it was when the table was last saved, when that is another value; null: as saved. */
  was: string | null;
  /** How far a whole number moved from its saved value ("+2", "-5"); null where there is no such number. */
  moved: string | null;
}

type Read = (f: Field) => string | undefined;
const whole = (text: string | undefined): number | null => (text !== undefined && /^\d+$/.test(text) ? Number(text) : null);
const signed = (n: number): string => (n > 0 ? `+${n}` : String(n));
const BONUSES = ["STR", "DEX", "REC", "INT", "WIS", "LUC"];

/** `now`, `saved`: a field's value as the row holds it, and as it was last saved (the same where it was not edited). */
export function tilesOf(fields: readonly Field[], now: Read, saved: Read): Tile[] {
  const of = (label: string) => fields.find((f) => f.label === label && f.control !== "flag");
  const named = (f: Field, text: string | undefined): string | undefined => (text === undefined ? undefined : (f.options?.find(([value]) => String(value) === text)?.[1] ?? text));
  const out: Tile[] = [];
  /** One field as a tile, when `shown` says its value is worth one. */
  const one = (label: string, shown: (n: number | null, text: string) => boolean, as: (text: string) => string = (t) => t, name = label) => {
    const f = of(label);
    const text = f && now(f);
    if (!f || text === undefined) return;
    const before = saved(f);
    const a = whole(before), b = whole(text);
    const changed = before !== undefined && before !== text;
    // A number edited down to nothing keeps its tile: it says what it was.
    if (!shown(b, text) && !(changed && shown(a, before))) return;
    out.push({ label: name, value: as(named(f, text)!), part: label, was: changed ? as(named(f, before)!) : null, moved: changed && a !== null && b !== null && !f.options ? signed(b - a) : null });
  };
  const some = (n: number | null) => n !== null && n > 0;
  // The lowest and the highest attack as the tooltip says them, in one tile.
  const low = of("Min attack"), high = of("Max attack");
  if (low && high) {
    const [a, b] = [whole(now(low)), whole(now(high))];
    const [wasA, wasB] = [whole(saved(low)), whole(saved(high))];
    const changed = wasA !== null && wasB !== null && (wasA !== a || wasB !== b);
    if (a !== null && b !== null && (b > 0 || (changed && wasB! > 0))) {
      out.push({ label: "Attack", value: `${a} – ${b}`, part: "Min attack", was: changed ? `${wasA} – ${wasB}` : null, moved: null });
    }
  }
  one("Defense", some);
  one("Resistance", some);
  one("Attack speed", some);
  for (const stat of BONUSES) one(stat, some, (t) => (/^\d+$/.test(t) ? `+${t}` : t));
  one("Required level", (n) => n !== null);
  one("Endurance", some);
  one("Lapis slots", (n) => n !== null);
  return out;
}
