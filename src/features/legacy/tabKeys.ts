// The asset tab keys of files that Refresh can move (`follow.ts` has the rest). A tab keeps its key when its file
// moves to another place in the list, so a file is found by the key its tab would have now. Kept apart and small: the
// store opens tabs at startup.
import type { Tab } from "../../stores/app";

/** The key asset tab `t` would have if its file were opened now, at its place now; a gone tab's matches no file's. */
export const keyNow = (t: Tab): string =>
  // `freeKey`'s ending off; only an asset tab's key starts with `asset:`.
  t.gone ? "" : t.key.replace(/\|\d+$/, "").replace(/^asset:\d+:-?\d+/, `asset:${t.archiveId}:${t.asset?.entry}`);

/** `key`, or `key|n` when a tab whose file moved or is gone has it already: `|` is in no file name. */
export function freeKey(tabs: { key: string }[], key: string): string {
  let free = key;
  for (let n = 2; tabs.some((t) => t.key === free); n++) free = `${key}|${n}`;
  return free;
}
