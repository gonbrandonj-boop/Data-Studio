// Which buttons and badge a picture or a sound gets for its own form, and the words said. Pure, so a UI test loads it.

import type { SoundInfo, TextureInfo } from "../../lib/api";
import { formatBytes } from "../../lib/format.ts";

/** The kinds a picture is saved as. */
export const PICTURE_KINDS = ["dds", "tga", "bmp", "png", "jpg"];

/** The header's Read-only badge: only on a file nothing here writes back. The backend says why in `readOnlyReason`
 *  (a cube map, a DDS of another kind, an older release's copy), and null when it writes it. */
export const readOnly = (info: { readOnlyReason: string | null }): boolean => info.readOnlyReason !== null;

/** Replace: a sound written back here, once it is PCM (no ADPCM is written). */
export const replacesOwn = (info: Pick<SoundInfo, "readOnlyReason" | "adpcm">): boolean => !readOnly(info) && !info.adpcm;

/** Listen here: a bare sound the game's reader refuses (IMA ADPCM, an odd chunk with no pad byte), decoded to 16-bit PCM. */
export const listensHere = (info: Pick<SoundInfo, "current">): boolean => info.current.container === "refused";

/** The Listen buttons, each naming what it plays: the sound, and once a replacement is built, it too. */
export function listenChoices(info: Pick<SoundInfo, "current" | "replacement">): { label: string; replacement: boolean }[] {
  if (!listensHere(info)) return [];
  if (!info.replacement) return [{ label: "Listen", replacement: false }];
  return [
    { label: "Listen (original)", replacement: false },
    { label: "Listen (replacement)", replacement: true },
  ];
}

/** A file name's last part without its extension, and the extension (lower case; empty when it has none). */
export function splitName(title: string): [string, string] {
  const last = title.split(/[\\/]/).pop() ?? title;
  const dot = last.lastIndexOf(".");
  return dot > 0 ? [last.slice(0, dot), last.slice(dot + 1).toLowerCase()] : [last || "picture", ""];
}

/** The texture editor's kind of a cursor starts with CUR (`legacy::cursor::words`). */
export const isCursor = (info: Pick<TextureInfo, "container">): boolean => info.container.startsWith("CUR");

/**
 * The hotspot boxes. While a replacement waits they show the hotspot it was built with and
 * are locked, with why: Save uses that one, so a hotspot typed after Replace is never dropped unseen. Else what was
 * typed, for the next Replace.
 */
export function hotspotBoxes(info: Pick<TextureInfo, "replacement" | "hotspot">, typed: [string, string]): { values: [string, string]; locked: string | null } {
  if (!info.replacement) return { values: typed, locked: null };
  const built = info.hotspot ? `${info.hotspot[0]}, ${info.hotspot[1]}` : "the cursor's own";
  return {
    values: info.hotspot ? [String(info.hotspot[0]), String(info.hotspot[1])] : ["", ""],
    locked: `The replacement waiting was built with hotspot ${built}, and Save writes that one. To change it, Replace again (or discard the replacement).`,
  };
}

/** The hotspot typed for a cursor's next Replace: null (both empty) keeps the cursor's; else two whole numbers. */
export function hotspotOf(x: string, y: string): [number, number] | null {
  if (!x.trim() && !y.trim()) return null;
  const whole = (t: string) => (/^\s*\d{1,5}\s*$/.test(t) ? Number(t) : NaN);
  const at: [number, number] = [whole(x), whole(y)];
  if (!at.every((v) => v <= 65535)) throw new Error("The hotspot is two whole numbers, x and y, from 0. Leave both empty to keep the cursor's.");
  return at;
}

/** The words said once a replacement was built: its kind kept, and what changed on the way. */
export function builtText(r: { kind: string; chosen?: string | null; notes: string[] }): string {
  return [r.chosen ? `Built as ${r.chosen}, the format you chose.` : `Built as a ${r.kind.toUpperCase()} like the file it replaces.`, ...r.notes].join(" ");
}

/** The words said once a texture was built in another format. What it loses stays in the side panel. */
export const formatBuilt = (label: string, now: number, then: number): string =>
  `Built as ${label}: ${formatBytes(then)}, now ${formatBytes(now)}. Compare it, then save it.`;

/** The name of the file a replacement was made from, or `itself` when it was made from the entry itself. */
export const fileOf = (file: string, itself: string): string => file.split(/[\\/]/).pop() || itself;

/** The files that open in the texture editor from disk. */
export const PICTURE_FILES = ["dds", "tga", "bmp", "png", "jpg", "jpeg", "gif", "cur", "ktx2"];

/** The pictures among dropped paths, and the rest. */
export function picturesOf(paths: string[]): { pictures: string[]; others: string[] } {
  const is = (p: string) => PICTURE_FILES.some((e) => p.toLowerCase().endsWith(`.${e}`));
  return { pictures: paths.filter(is), others: paths.filter((p) => !is(p)) };
}

/** One tab for a file, however its path is spelled. */
export const pictureKey = (path: string): string => `picture:${path.replace(/\//g, "\\").toLowerCase()}`;
