// The left rail, wide or collapsed to icons. Pure: no React, no store.

export type Rail = "wide" | "icons";
/** Where the choice is kept between runs. */
export const RAIL_KEPT = "studio.rail";
/** Anything but the rail's own kept word is the wide rail, as at the first run. */
export const railFromKept = (kept: string | null): Rail => (kept === "icons" ? "icons" : "wide");

export interface ShortcutKey {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  isComposing: boolean;
  repeat: boolean;
  key: string;
  code: string;
}
/** Whether a press is a shortcut's letter. By what the key types, so Ctrl+B is the key marked B on Dvorak and AZERTY
 *  too (and the key in B's place there, which types another letter, keeps its own shortcut). On a layout that types no
 *  Latin letter (Cyrillic, Greek) by the key's place, or the shortcut would be out of reach. */
export function isLetter(e: Pick<ShortcutKey, "key" | "code">, letter: string): boolean {
  const typed = e.key.toLowerCase();
  return /^[a-z]$/.test(typed) ? typed === letter : e.code === `Key${letter.toUpperCase()}`;
}
/** Ctrl+B switches the rail, once a press: a held key does not switch it back and forth. Ctrl+Alt+B is the right
 *  drawer's. */
export const isRailKey = (e: ShortcutKey): boolean => e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && !e.isComposing && !e.repeat && isLetter(e, "b");

/** Ctrl+Alt+D shows or hides the Records list, once a press: the design's key for its record editors. The caller
 *  leaves AltGr out, which is Ctrl+Alt on Windows. */
export const isRecordsKey = (e: ShortcutKey): boolean => e.ctrlKey && e.altKey && !e.shiftKey && !e.metaKey && !e.isComposing && !e.repeat && isLetter(e, "d");

/** A collapsed row's label: the one it names itself (`data-label`), else its first words. `texts`: the text of each of
 *  its children in order, a shortcut's keys among them. */
export function labelOf(row: { label: string | undefined; texts: readonly string[] }): string | null {
  const own = row.label?.trim();
  if (own) return own;
  return row.texts.map((t) => t.trim()).find((t) => t !== "") ?? null;
}

/** The gap between the rail's edge and a label, and the least room a label keeps from the window's edges. */
const TIP_GAP = 8;
const TIP_EDGE = 16;
/** Where a row's label goes: right of the row, level with its middle, and whole inside a window `height` tall.
 *  `top` is the label's middle (it is drawn centred on it). */
export function tipPlace(row: { top: number; bottom: number; right: number }, height: number): { left: number; top: number } {
  const middle = (row.top + row.bottom) / 2;
  return { left: Math.round(row.right + TIP_GAP), top: Math.round(Math.min(Math.max(middle, TIP_EDGE), height - TIP_EDGE)) };
}
