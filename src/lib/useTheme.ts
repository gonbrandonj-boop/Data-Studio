import { useSyncExternalStore } from "react";
import { applyTheme, type Theme } from "./theme.ts";

const listeners = new Set<() => void>();
const current = (): Theme => (document.documentElement.classList.contains("light") ? "light" : "dark");
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => void listeners.delete(fn);
};
const set = (t: Theme) => {
  applyTheme(t);
  listeners.forEach((fn) => fn());
};

/** The theme on `<html>` and a setter that applies and saves it; every user of the hook follows a change. */
export function useTheme(): [Theme, (t: Theme) => void] {
  return [useSyncExternalStore(subscribe, current), set];
}
