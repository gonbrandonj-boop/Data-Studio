// Which channels of a level are shown, and what that means for a picture made of it (v31 TEX-004, TEX-006): the
// page's view and the engine's export follow the same rule (texture_part.rs `planes`), so a PNG exported with a
// channel alone is the grey plane that was on screen. Pure, so Node tests it.

export interface Channels { r: boolean; g: boolean; b: boolean; a: boolean }

/** The channel shown as grey: one colour alone without alpha (0 red, 1 green, 2 blue), alpha alone (3), else -1. */
export function greyOf(ch: Channels): number {
  const colours = [ch.r, ch.g, ch.b].filter(Boolean).length;
  if (colours === 1 && !ch.a) return ch.r ? 0 : ch.g ? 1 : 2;
  return colours === 0 && ch.a ? 3 : -1;
}

/** The channels as the engine takes them (red, green, blue, alpha), or null when all four are shown: the level's
 *  own pixels are then exported untouched. */
export const planesOf = (ch: Channels): [boolean, boolean, boolean, boolean] | null => (ch.r && ch.g && ch.b && ch.a ? null : [ch.r, ch.g, ch.b, ch.a]);

const NAMES = ["red", "green", "blue", "alpha"] as const;

/** What a file exported with these channels adds to its name: nothing for all four, a plane's name for one alone,
 *  else the letters shown ("-rgb" without alpha). */
export function planeSuffix(ch: Channels): string {
  if (!planesOf(ch)) return "";
  const grey = greyOf(ch);
  if (grey >= 0) return `-${NAMES[grey]}`;
  const letters = `${ch.r ? "r" : ""}${ch.g ? "g" : ""}${ch.b ? "b" : ""}${ch.a ? "a" : ""}`;
  return `-${letters || "none"}`;
}

/** The same in words, for the message after an export; empty for all four. */
export function planeWords(ch: Channels): string {
  if (!planesOf(ch)) return "";
  const grey = greyOf(ch);
  if (grey >= 0) return `the ${NAMES[grey]} channel alone, as grey`;
  const shown = NAMES.filter((_, i) => [ch.r, ch.g, ch.b, ch.a][i]);
  return shown.length ? `the channels ${shown.join(", ")}` : "no channel";
}
