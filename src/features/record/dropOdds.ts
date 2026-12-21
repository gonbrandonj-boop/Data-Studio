// What a drop place's rate comes to, where its scale is known: the share of kills as an exact percentage, and how many
// kills one drop takes on average. Counted with whole numbers only, never with floating point. Pure: no React.
//
// The scale is the 2011 server's (monsterGroups.ts `rateHint`: ps_game_original.exe 0x4BAAA5 and 0x4BABB4): places 1 to
// 6 are times in 100, places 7 to 9 times in 1,000,000. A place past the ninth, and any place of a source that may count
// on another scale (an Episode 8 file, a list's own columns), has no known scale and gets no odds.
//
// These are the odds that the place drops an item of its grade. Which item of the grade it is, is the server's choice:
// how it chooses is not known here, so no odds are given for one item.

/** The scale of a place's rate, or null where it is not known. */
export function rateScale(place: number, known: boolean): bigint | null {
  if (!known || !Number.isInteger(place) || place < 1 || place > 9) return null;
  return place < 7 ? 100n : 1_000_000n;
}

export type Odds =
  /** The rate is no whole number of 0 or more: nothing can be said. */
  | { kind: "unread" }
  | { kind: "never" }
  /** `percent`: exact, without trailing zeros. `kills`: one drop in this many kills on average (1 / p), exact when
   *  `about` is false. `over`: the rate is above its scale, which is every kill. */
  | { kind: "some"; percent: string; kills: string; about: boolean; over: boolean };

/** `whole / part` as a decimal with at most `places` digits after the point, cut (not rounded), and whether it is exact. */
function divided(whole: bigint, part: bigint, places: number): { text: string; exact: boolean } {
  const scaled = (whole * 10n ** BigInt(places)) / part;
  const exact = (whole * 10n ** BigInt(places)) % part === 0n;
  const digits = scaled.toString().padStart(places + 1, "0");
  const text = `${digits.slice(0, digits.length - places)}.${digits.slice(digits.length - places)}`.replace(/\.?0+$/, "");
  return { text: withCommas(text), exact };
}

const withCommas = (number: string): string => {
  const [whole, rest] = number.split(".") as [string, string | undefined];
  return whole.replace(/\B(?=(\d{3})+$)/g, ",") + (rest === undefined ? "" : `.${rest}`);
};

/** The odds of a rate on its scale. For a constant chance p on every kill, each kill alone, one drop takes 1 / p kills
 *  on average; a rate of 0 never drops, and that is said, not divided by. */
export function oddsOf(rate: string, scale: bigint): Odds {
  if (!/^\d{1,18}$/.test(rate.trim())) return { kind: "unread" };
  const times = BigInt(rate.trim());
  if (times === 0n) return { kind: "never" };
  if (times >= scale) return { kind: "some", percent: "100", kills: "1", about: false, over: times > scale };
  // A percentage of a scale of 100 or 1,000,000 has at most four digits after the point.
  const percent = divided(times * 100n, scale, String(scale).length);
  const kills = divided(scale, times, 1);
  return { kind: "some", percent: percent.text, kills: kills.text, about: !kills.exact, over: false };
}

/** The odds in words, for the Drops table. */
export function oddsWords(o: Odds): string {
  if (o.kind === "unread") return "";
  if (o.kind === "never") return "Never: the rate is 0";
  if (o.percent === "100") return o.over ? "Every kill (the rate is above its scale)" : "Every kill (100%)";
  // Cut to one digit, 1 / p of a rate just under its scale reads as 1: that is not every kill.
  if (o.kills === "1") return `${o.percent}% · nearly every kill`;
  return `${o.percent}% · ${o.about ? "about " : ""}1 kill in ${o.kills}`;
}
