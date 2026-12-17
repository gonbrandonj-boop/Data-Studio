// Refresh lists an extracted folder again, and a file another program added or removed moves the files after it
// to other places in the list. A tab names its file by its place, so after Refresh it follows its file by name to its
// new place (and its editor reads it anew, keeping what was typed), or it says the file is gone and takes no edits. It
// never shows or edits the file now at its old place. Pure: no React, no Tauri.
import type { MapOp } from "../../lib/legacy/mapEditApi";
import type { Tab } from "../../stores/app";
import { parseLegacyFileKey } from "./text.ts";

import { keyNow as assetKeyNow } from "./tabKeys.ts";
/** The key tab `t` would have if its file were opened now, at its place now: a text tab Refresh moved too. */
export const keyNow = (t: Tab): string =>
  t.gone || t.entry === undefined ? assetKeyNow(t) : t.key.replace(/\|\d+$/, "").replace(/:e\d+$/, `:e${t.entry}`);

/** The place of the file of folder `id` that tab `t` shows; null for another folder or no file of a place. */
function placeOf(t: Tab, id: number): number | null {
  if (t.archiveId !== id || t.gone) return null;
  if (t.kind === "asset") return t.asset?.entry ?? null;
  if (t.kind !== "legacyfile") return null;
  const at = parseLegacyFileKey(t.key)?.at;
  return t.entry ?? (at && "entry" in at ? at.entry : null);
}

/** The places of the files of folder `id` its tabs show, each once: what Refresh is asked to follow. */
export const shownPlaces = (tabs: Tab[], id: number): number[] =>
  [...new Set(tabs.map((t) => placeOf(t, id)).filter((p): p is number => p !== null))];

/** `tabs` once Refresh listed folder `id` again: the file at `asked[i]` is at `now[i]`, or gone (null). A tab that moved
 *  shows its file anew (`opened`) at its new place; a tab whose file is gone, or that Refresh was not asked about, is
 *  marked gone and shown as a file tab saying so. */
export function followTabs(tabs: Tab[], id: number, asked: number[], now: (number | null)[]): Tab[] {
  const to = new Map(asked.map((p, i) => [p, now[i] ?? null]));
  return tabs.map((t) => {
    const at = placeOf(t, id);
    if (at === null) return t;
    const next = to.has(at) ? to.get(at)! : null;
    if (next === at) return t;
    // A gone tab shows in LegacyFile's lazy chunk, whatever it showed: the startup chunk carries no gone view.
    if (next === null) return { ...t, kind: "legacyfile", gone: true };
    const opened = (t.opened ?? 0) + 1;
    return t.kind === "asset" ? { ...t, opened, asset: { ...t.asset!, entry: next } } : { ...t, opened, entry: next };
  });
}

/** What a gone tab keeps typed, to type again: a map's edits in `words` (also those kept but not applied), a text's typed
 *  text, else the kept form as it is; "" when nothing is kept. */
export function keptText(draft: unknown, words: (op: MapOp) => string): string {
  if (draft === undefined || draft === null) return "";
  const d = draft as { ops?: MapOp[]; refused?: { op: MapOp }[]; typed?: unknown };
  if (Array.isArray(d.ops)) return [...d.ops, ...(d.refused ?? []).map((r) => r.op)].map(words).join("\n");
  return typeof d.typed === "string" ? d.typed : JSON.stringify(draft, null, 2);
}
