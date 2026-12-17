// Multi-column sort state: a plain click sorts by one column (ascending, descending, none); Shift+click adds it as the
// next key or cycles it (ascending, descending, removed). Pure; imports types only.

import type { SortKey } from "../../lib/api";

export function nextSort(keys: SortKey[], key: string, additive: boolean): SortKey[] {
  const at = keys.findIndex((k) => k.key === key);
  if (additive) {
    if (at < 0) return [...keys, { key, descending: false }];
    if (!keys[at]?.descending) return keys.map((k, i) => (i === at ? { key, descending: true } : k));
    return keys.filter((_, i) => i !== at);
  }
  if (keys.length === 1 && at === 0) return keys[0]?.descending ? [] : [{ key, descending: true }];
  return [{ key, descending: false }];
}
