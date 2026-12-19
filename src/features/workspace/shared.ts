// State a tool panel keeps (is it open, which of its windows) that the workspace's menus set too. Kept by a key the page
// gives, until the studio closes; a panel with no key keeps its own, as before.

import { useState, useSyncExternalStore } from "react";

const values = new Map<string, unknown>(), heard = new Set<() => void>();
let version = 0;
const listen = (f: () => void) => (heard.add(f), () => void heard.delete(f));

export const sharedValue = <T,>(key: string, first: T): T => (values.has(key) ? (values.get(key) as T) : first);
export function setShared(key: string, value: unknown) {
  if (values.get(key) === value && values.has(key)) return;
  values.set(key, value);
  version++;
  heard.forEach((f) => f());
}

/** `useState`; with `key`, a value the page's menus read and set too (`sharedValue`, `setShared`). `first` is a
 *  primitive or a constant: it is what an unset key reads as. */
export function useShared<T>(key: string | undefined, first: T): [T, (value: T) => void] {
  const own = useState(first);
  const kept = useSyncExternalStore(listen, () => (key === undefined ? first : sharedValue(key, first)));
  return key === undefined ? own : [kept, (value) => setShared(key, value)];
}

/** Draws the caller again when any shared value changes: the menus' check marks. */
export const useSharedVersion = () => useSyncExternalStore(listen, () => version);
